//! Sharing categories (S3–S5, S7): the members of a category, adding and removing them, leaving,
//! and handing ownership over.

use cot::auth::Auth;
use cot::auth::db::DatabaseUser;
use cot::db::{Auto, Database, DatabaseBackend, ForeignKey, Model, query};
use cot::json::Json;
use cot::request::extractors::{Path, State};
use eventually_api as api;
use jiff::Timestamp;

use super::responses::{Created, NoContent};
use super::{ClockState, user_id};
use crate::access::{self, Role, Sharing, foreign_key_id};
use crate::accounts;
use crate::api::error::ApiError;
use crate::api::tasks::load_view;
use crate::assignment;
use crate::events::{self, Change};
use crate::models::{Category, Membership, Task};
use crate::tree;

/// Lists the members of a category: its owner first, then everyone it is shared with, through
/// itself or a category it is in, the longest-standing first (S4, S5).
pub(super) async fn list(
    auth: Auth,
    db: Database,
    Path(category_id): Path<i64>,
) -> cot::Result<Json<Vec<api::Member>>> {
    let user_id = user_id(&auth)?;
    let category = access::category(&db, user_id, category_id).await?;
    let sharing = Sharing::around(&db, &category).await?;
    Ok(Json(members(&db, &sharing, category_id).await?))
}

/// Lists the user and everyone they share a category with, as owner or member, for showing who
/// tasks are assigned to (S6).
pub(super) async fn people(auth: Auth, db: Database) -> cot::Result<Json<Vec<api::Person>>> {
    let user_id = user_id(&auth)?;
    let sharing = Sharing::of_user(&db, user_id).await?;
    let mut ids = vec![user_id];
    for category in sharing.visible(user_id) {
        let id = category.id.expect("stored categories have an ID");
        ids.extend(sharing.owner(id));
        ids.extend(
            sharing
                .members(id)
                .iter()
                .map(|membership| foreign_key_id(&membership.user)),
        );
    }
    ids.sort_unstable();
    ids.dedup();
    let mut people = Vec::with_capacity(ids.len());
    for id in ids {
        let (user, profile) = accounts::get(&db, id).await?;
        people.push(api::Person {
            id,
            username: user.username().to_owned(),
            display_name: accounts::display_name(&user, &profile),
        });
    }
    Ok(Json(people))
}

async fn members<DB: DatabaseBackend>(
    mut db: DB,
    sharing: &Sharing,
    category_id: i64,
) -> cot::Result<Vec<api::Member>> {
    let top = top_of(sharing, category_id);
    let owner = sharing
        .owner(category_id)
        .expect("the category is in its tree");
    let mut members = vec![
        member(
            &mut db,
            owner,
            Role::Owner,
            top,
            sharing.category(top).expect("in the tree").created,
        )
        .await?,
    ];
    for membership in sharing.members(category_id) {
        members.push(
            member(
                &mut db,
                foreign_key_id(&membership.user),
                Role::Editor,
                foreign_key_id(&membership.category),
                membership.joined,
            )
            .await?,
        );
    }
    Ok(members)
}

/// The top-level category of the tree `category_id` is in.
fn top_of(sharing: &Sharing, category_id: i64) -> i64 {
    let mut id = category_id;
    while let Some(parent) = sharing
        .category(id)
        .and_then(|category| category.parent.as_ref())
    {
        id = foreign_key_id(parent);
    }
    id
}

async fn member<DB: DatabaseBackend>(
    db: DB,
    user_id: i64,
    role: Role,
    shared_on: i64,
    joined: Timestamp,
) -> cot::Result<api::Member> {
    let (user, profile) = accounts::get(db, user_id).await?;
    Ok(api::Member {
        user_id,
        username: user.username().to_owned(),
        display_name: accounts::display_name(&user, &profile),
        role: role.view(),
        shared_on,
        joined,
    })
}

/// Shares a category, with its whole subtree, with another user (S4); only its owner can. When
/// this makes the category shared, the owner says what happens to the open tasks already in it.
pub(super) async fn add(
    auth: Auth,
    db: Database,
    State(clock): ClockState,
    Path(category_id): Path<i64>,
    Json(request): Json<api::NewMember>,
) -> cot::Result<Created<api::Member>> {
    let owner_id = user_id(&auth)?;
    let now = clock.now();
    let mut transaction = db.begin().await?;
    let category = access::owned_category(&mut transaction, owner_id, category_id).await?;
    if category.is_inbox {
        return Err(ApiError::conflict("the Inbox can't be shared").into());
    }
    let user = DatabaseUser::get_by_username(&mut transaction, request.username.trim())
        .await?
        .ok_or(ApiError::NotFound("user"))?;
    let (_, profile) = accounts::get(&mut transaction, user.id()).await?;
    if !profile.active {
        return Err(ApiError::conflict("the account is deactivated").into());
    }
    let sharing = Sharing::around(&mut transaction, &category).await?;
    if sharing.role(user.id(), category_id).is_some() {
        return Err(ApiError::conflict(format!(
            "{} is already a member of {}",
            user.username(),
            category.name
        ))
        .into());
    }
    let becoming_shared: Vec<i64> = sharing
        .subtree(category_id)
        .into_iter()
        .filter(|&id| !sharing.is_shared(id))
        .collect();
    let existing = open_tasks(&mut transaction, &becoming_shared).await?;
    if !existing.is_empty() {
        let Some(choice) = request.existing_tasks else {
            return Err(ApiError::conflict(format!(
                "{} has {} open tasks: keep them yours with `existing_tasks: \"owner\"`, or put \
                 them up for grabs with `existing_tasks: \"unassigned\"`",
                category.name,
                existing.len()
            ))
            .into());
        };
        let assignee = match choice {
            api::ExistingTasks::Owner => Some(owner_id),
            api::ExistingTasks::Unassigned => None,
        };
        reassign(&mut transaction, owner_id, now, existing, assignee).await?;
    }

    let mut membership = Membership {
        id: Auto::auto(),
        category: ForeignKey::from(&category),
        user: ForeignKey::from(&user),
        joined: now,
    };
    membership.insert(&mut transaction).await?;
    let view = member(&mut transaction, user.id(), Role::Editor, category_id, now).await?;
    events::record(
        &mut transaction,
        Some(owner_id),
        now,
        Change::created("category.member_added", "category", category_id, &view),
    )
    .await?;
    transaction.commit().await?;
    Ok(Created(view))
}

/// The open tasks of these categories.
async fn open_tasks<DB: DatabaseBackend>(
    mut db: DB,
    category_ids: &[i64],
) -> cot::Result<Vec<Task>> {
    let mut open = Vec::new();
    for &id in category_ids {
        let key = ForeignKey::<Category>::PrimaryKey(Auto::fixed(id));
        let tasks = query!(Task, $category == key).all(&mut db).await?;
        open.extend(tasks.into_iter().filter(tree::is_open));
    }
    Ok(open)
}

/// Assigns these tasks to `assignee`, recording each change.
async fn reassign<DB: DatabaseBackend>(
    mut db: DB,
    actor: i64,
    now: Timestamp,
    tasks: Vec<Task>,
    assignee: Option<i64>,
) -> cot::Result<()> {
    for mut task in tasks {
        if assignment::of(&task) == assignee {
            continue;
        }
        let before = load_view(&mut db, &task).await?;
        task.assignee = assignment::user_key(assignee);
        task.update(&mut db).await?;
        let after = load_view(&mut db, &task).await?;
        let action = if assignee.is_some() {
            "task.assigned"
        } else {
            "task.unassigned"
        };
        events::record(
            &mut db,
            Some(actor),
            now,
            Change::updated(action, "task", before.id, &before, &after),
        )
        .await?;
    }
    Ok(())
}

/// Removes a member from a category they were added to, or lets a member leave it (S7). Their
/// open tasks in it become unassigned. When the owner leaves, ownership passes to the
/// longest-standing member.
pub(super) async fn remove(
    auth: Auth,
    db: Database,
    State(clock): ClockState,
    Path((category_id, member_id)): Path<(i64, i64)>,
) -> cot::Result<NoContent> {
    let user_id = user_id(&auth)?;
    let now = clock.now();
    let mut transaction = db.begin().await?;
    let (category, role) =
        access::category_with_role(&mut transaction, user_id, category_id).await?;
    let sharing = Sharing::around(&mut transaction, &category).await?;

    if member_id == user_id && role == Role::Owner {
        leave(&mut transaction, &sharing, user_id, category_id, now).await?;
        transaction.commit().await?;
        return Ok(NoContent);
    }
    if member_id != user_id && role != Role::Owner {
        return Err(ApiError::OwnerOnly.into());
    }
    let Some(membership) = sharing
        .own_members(category_id)
        .iter()
        .find(|membership| foreign_key_id(&membership.user) == member_id)
    else {
        if let Some(through) = sharing
            .members(category_id)
            .iter()
            .find(|membership| foreign_key_id(&membership.user) == member_id)
        {
            let through = sharing
                .category(foreign_key_id(&through.category))
                .expect("in the tree");
            return Err(ApiError::conflict(format!(
                "the category is shared as part of {}; remove them from that one",
                through.name
            ))
            .into());
        }
        return Err(ApiError::NotFound("member").into());
    };

    let view = member(
        &mut transaction,
        member_id,
        Role::Editor,
        category_id,
        membership.joined,
    )
    .await?;
    let membership_id = membership.id;
    query!(Membership, $id == membership_id)
        .delete(&mut transaction)
        .await?;
    events::record(
        &mut transaction,
        Some(user_id),
        now,
        Change::deleted("category.member_removed", "category", category_id, &view),
    )
    .await?;
    assignment::settle(
        &mut transaction,
        user_id,
        now,
        &sharing.subtree(category_id),
    )
    .await?;
    transaction.commit().await?;
    Ok(NoContent)
}

/// The owner leaves a category they share: it passes, with its subtree, to the longest-standing
/// member it was shared with, and the owner's open tasks in it become unassigned (S7).
pub(super) async fn leave<DB: DatabaseBackend>(
    db: DB,
    sharing: &Sharing,
    owner_id: i64,
    category_id: i64,
    now: Timestamp,
) -> cot::Result<()> {
    let heir = sharing
        .own_members(category_id)
        .first()
        .map(|membership| foreign_key_id(&membership.user))
        .ok_or_else(|| {
            ApiError::conflict("the category isn't shared, so there's no one to leave it to")
        })?;
    hand_over(db, sharing, owner_id, category_id, heir, false, now).await
}

/// Hands a shared category, with its subtree, over to one of its members, who becomes its owner;
/// the owner stays as an editor (S5).
pub(super) async fn hand_over_to(
    auth: Auth,
    db: Database,
    State(clock): ClockState,
    Path(category_id): Path<i64>,
    Json(request): Json<api::Handover>,
) -> cot::Result<Json<Vec<api::Member>>> {
    let owner_id = user_id(&auth)?;
    let now = clock.now();
    let mut transaction = db.begin().await?;
    let category = access::owned_category(&mut transaction, owner_id, category_id).await?;
    let sharing = Sharing::around(&mut transaction, &category).await?;
    if !sharing
        .own_members(category_id)
        .iter()
        .any(|membership| foreign_key_id(&membership.user) == request.user_id)
    {
        return Err(ApiError::invalid(
            "the category can be handed over only to someone it is shared with",
        )
        .into());
    }
    let (_, profile) = accounts::get(&mut transaction, request.user_id).await?;
    if !profile.active {
        return Err(ApiError::conflict("the account is deactivated").into());
    }
    hand_over(
        &mut transaction,
        &sharing,
        owner_id,
        category_id,
        request.user_id,
        true,
        now,
    )
    .await?;
    let category = access::category(&mut transaction, owner_id, category_id).await?;
    let sharing = Sharing::around(&mut transaction, &category).await?;
    let members = members(&mut transaction, &sharing, category_id).await?;
    transaction.commit().await?;
    Ok(Json(members))
}

/// Makes `heir` the owner of the category and everything nested in it. The category becomes
/// top-level, since the category it was in stays its owner's. `stays` keeps the old owner as an
/// editor; otherwise they leave, and their open tasks in it become unassigned (S7).
async fn hand_over<DB: DatabaseBackend>(
    mut db: DB,
    sharing: &Sharing,
    owner_id: i64,
    category_id: i64,
    heir: i64,
    stays: bool,
    now: Timestamp,
) -> cot::Result<()> {
    let category = sharing.category(category_id).expect("in the tree");
    if let Some(shared) = shared_parent(sharing, category_id) {
        return Err(ApiError::conflict(format!(
            "{} is shared as part of {}; hand that one over instead",
            category.name, shared.name
        ))
        .into());
    }
    let before = sharing.view(owner_id, category);
    let subtree = sharing.subtree(category_id);
    let heir_key = ForeignKey::<DatabaseUser>::PrimaryKey(Auto::fixed(heir));
    for &id in &subtree {
        let mut moved = sharing.category(id).expect("in the tree").clone();
        moved.owner = heir_key.clone();
        if id == category_id {
            moved.parent = None;
        }
        moved.update(&mut db).await?;
    }
    // the heir owns these now, so they aren't a member of them any more
    for membership in query!(Membership, $user == heir_key).all(&mut db).await? {
        if subtree.contains(&foreign_key_id(&membership.category)) {
            let id = membership.id;
            query!(Membership, $id == id).delete(&mut db).await?;
        }
    }
    if stays {
        let mut membership = Membership {
            id: Auto::auto(),
            category: ForeignKey::PrimaryKey(Auto::fixed(category_id)),
            user: ForeignKey::PrimaryKey(Auto::fixed(owner_id)),
            // they have been in it the longest
            joined: category.created,
        };
        membership.insert(&mut db).await?;
    }
    let updated = query!(Category, $id == category_id)
        .get(&mut db)
        .await?
        .expect("just updated");
    let after = Sharing::around(&mut db, &updated)
        .await?
        .view(heir, &updated);
    events::record(
        &mut db,
        Some(owner_id),
        now,
        Change::updated(
            "category.owner_changed",
            "category",
            category_id,
            &before,
            &after,
        ),
    )
    .await?;
    assignment::settle(&mut db, owner_id, now, &subtree).await
}

/// The nearest category the category is in that is shared, if any.
fn shared_parent(sharing: &Sharing, category_id: i64) -> Option<&Category> {
    let mut parent = sharing
        .category(category_id)
        .and_then(|category| category.parent.as_ref())
        .map(foreign_key_id);
    while let Some(id) = parent {
        let category = sharing.category(id)?;
        if !sharing.own_members(id).is_empty() {
            return Some(category);
        }
        parent = category.parent.as_ref().map(foreign_key_id);
    }
    None
}
