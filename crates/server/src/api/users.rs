//! Accounts, as the admin manages them (S2): creating, listing, making admins, deactivating and
//! deleting them. There is always at least one active admin.

use cot::auth::Auth;
use cot::auth::db::DatabaseUser;
use cot::db::{Auto, Database, DatabaseBackend, ForeignKey, Model, query};
use cot::json::Json;
use cot::request::extractors::{Path, State};
use eventually_api as api;
use jiff::Timestamp;

use super::responses::{Created, NoContent};
use super::{ClockState, categories, members, tasks, user_id};
use crate::access::{Sharing, foreign_key_id};
use crate::accounts::{self, NewAccount};
use crate::api::error::ApiError;
use crate::assignment;
use crate::events::{self, Change};
use crate::models::{Category, Membership, Profile, Task};

/// Checks that the logged-in user is an admin, and returns their ID.
pub(super) async fn admin<DB: DatabaseBackend>(db: DB, auth: &Auth) -> cot::Result<i64> {
    let admin_id = user_id(auth)?;
    let (_, profile) = accounts::get(db, admin_id).await?;
    if !profile.is_admin {
        return Err(ApiError::AdminOnly.into());
    }
    Ok(admin_id)
}

/// Creates an account. Only an admin can do this.
pub(super) async fn create(
    auth: Auth,
    db: Database,
    State(clock): ClockState,
    Json(request): Json<api::NewUser>,
) -> cot::Result<Created<api::User>> {
    let admin_id = admin(&db, &auth).await?;
    let user = accounts::create(
        &db,
        Some(admin_id),
        clock.now(),
        NewAccount {
            username: &request.username,
            password: &request.password,
            display_name: request.display_name.as_deref(),
            time_zone: request.time_zone.as_deref().unwrap_or("UTC"),
            is_admin: false,
        },
    )
    .await?;
    Ok(Created(user))
}

/// Lists every account, oldest first. Only an admin can do this.
pub(super) async fn list(auth: Auth, db: Database) -> cot::Result<Json<Vec<api::Account>>> {
    admin(&db, &auth).await?;
    let mut accounts = Vec::new();
    let mut profiles = Profile::objects().all(&db).await?;
    profiles.sort_by_key(|profile| foreign_key_id(&profile.user));
    for profile in profiles {
        if let Some(user) = DatabaseUser::get_by_id(&db, foreign_key_id(&profile.user)).await? {
            accounts.push(accounts::account_view(&user, &profile));
        }
    }
    Ok(Json(accounts))
}

/// Makes a user an admin or not, or deactivates or reactivates their account. Only an admin can
/// do this. A deactivated user can't log in, and their sessions and API tokens stop working until
/// the account is reactivated; their tasks stay as they are.
pub(super) async fn update(
    auth: Auth,
    db: Database,
    State(clock): ClockState,
    Path(target_id): Path<i64>,
    Json(request): Json<api::UpdateAccount>,
) -> cot::Result<Json<api::Account>> {
    let mut transaction = db.begin().await?;
    let admin_id = admin(&mut transaction, &auth).await?;
    let (user, mut profile) = accounts::get(&mut transaction, target_id)
        .await
        .map_err(|_| ApiError::NotFound("user"))?;
    let before = accounts::account_view(&user, &profile);
    if let Some(is_admin) = request.is_admin {
        profile.is_admin = is_admin;
    }
    if let Some(active) = request.active {
        profile.active = active;
    }
    profile.update(&mut transaction).await?;
    if !has_active_admin(&mut transaction).await? {
        return Err(ApiError::conflict("there has to be at least one active admin").into());
    }
    let after = accounts::account_view(&user, &profile);
    if after != before {
        events::record(
            &mut transaction,
            Some(admin_id),
            clock.now(),
            Change::updated("user.updated", "user", target_id, &before, &after),
        )
        .await?;
    }
    transaction.commit().await?;
    Ok(Json(after))
}

async fn has_active_admin<DB: DatabaseBackend>(db: DB) -> cot::Result<bool> {
    Ok(query!(Profile, $is_admin == true && $active == true)
        .exists(db)
        .await?)
}

/// Deletes an account. Only an admin can do this. The user's private categories go with their
/// tasks; each shared category they own passes to its longest-standing member, and their open
/// tasks in categories shared with them become unassigned (S7).
pub(super) async fn delete(
    auth: Auth,
    db: Database,
    State(clock): ClockState,
    Path(target_id): Path<i64>,
) -> cot::Result<NoContent> {
    let now = clock.now();
    let mut transaction = db.begin().await?;
    let admin_id = admin(&mut transaction, &auth).await?;
    let (user, profile) = accounts::get(&mut transaction, target_id)
        .await
        .map_err(|_| ApiError::NotFound("user"))?;
    let view = accounts::account_view(&user, &profile);

    leave_shared(&mut transaction, admin_id, target_id, now).await?;
    delete_owned(&mut transaction, admin_id, target_id, now).await?;

    query!(DatabaseUser, $id == target_id)
        .delete(&mut transaction)
        .await?;
    if !has_active_admin(&mut transaction).await? {
        return Err(ApiError::conflict("there has to be at least one active admin").into());
    }
    events::record(
        &mut transaction,
        Some(admin_id),
        now,
        Change::deleted("user.deleted", "user", target_id, &view),
    )
    .await?;
    transaction.commit().await?;
    Ok(NoContent)
}

/// Takes the user out of every category shared with them, and hands every shared category they
/// own over to its longest-standing member (S7).
async fn leave_shared<DB: DatabaseBackend>(
    mut db: DB,
    actor: i64,
    user_id: i64,
    now: Timestamp,
) -> cot::Result<()> {
    let user = ForeignKey::<DatabaseUser>::PrimaryKey(Auto::fixed(user_id));
    for membership in query!(Membership, $user == user).all(&mut db).await? {
        let category_id = foreign_key_id(&membership.category);
        let id = membership.id;
        query!(Membership, $id == id).delete(&mut db).await?;
        let category = query!(Category, $id == category_id)
            .get(&mut db)
            .await?
            .expect("a membership's category exists");
        let sharing = Sharing::around(&mut db, &category).await?;
        assignment::settle(&mut db, actor, now, &sharing.subtree(category_id)).await?;
    }

    // the shared categories nearest the top of the user's trees, each with what is in it
    let sharing = Sharing::of_user(&mut db, user_id).await?;
    let (_, owned) = categories::visible(&mut db, user_id).await?;
    for category in &owned {
        let id = category.id.expect("stored categories have an ID");
        let in_shared = category
            .parent
            .as_ref()
            .is_some_and(|parent| sharing.is_shared(foreign_key_id(parent)));
        if sharing.owner(id) == Some(user_id) && sharing.is_shared(id) && !in_shared {
            members::leave(&mut db, &sharing, user_id, id, now).await?;
        }
    }
    Ok(())
}

/// Deletes the categories the user still owns, all private now, with their tasks.
async fn delete_owned<DB: DatabaseBackend>(
    mut db: DB,
    actor: i64,
    user_id: i64,
    now: Timestamp,
) -> cot::Result<()> {
    let owned = categories::owned(&mut db, user_id).await?;
    for category in &owned {
        let key = ForeignKey::<Category>::from(category);
        let top_level = query!(Task, $category == key)
            .all(&mut db)
            .await?
            .into_iter()
            .filter(|task| task.parent.is_none());
        for task in top_level {
            tasks::delete_task(&mut db, actor, now, task).await?;
        }
    }
    let order = crate::ranking::tree_order(&owned);
    // sub-categories before the categories they are in
    for &id in order.iter().rev() {
        let category = owned
            .iter()
            .find(|category| category.id == Auto::fixed(id))
            .expect("the order is made of these categories");
        let view = categories::private_view(category);
        query!(Category, $id == id).delete(&mut db).await?;
        events::record(
            &mut db,
            Some(actor),
            now,
            Change::deleted("category.deleted", "category", id, &view),
        )
        .await?;
    }
    Ok(())
}
