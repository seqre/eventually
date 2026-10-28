//! Categories, nested to any depth, and each user's Inbox (C1–C3, K7).

use cot::auth::Auth;
use cot::auth::db::DatabaseUser;
use cot::db::{Auto, Database, DatabaseBackend, ForeignKey, Model, query};
use cot::json::Json;
use cot::request::extractors::{Path, State, UrlQuery};
use eventually_api as api;

use super::responses::{Created, NoContent};
use super::{ClockState, user_id};
use crate::access::{self, foreign_key_id};
use crate::api::error::ApiError;
use crate::events::{self, Change};
use crate::models::{Category, Task};

/// The API representation of a category.
pub(crate) fn view(category: &Category) -> api::Category {
    api::Category {
        id: category.id.expect("stored categories have an ID"),
        name: category.name.clone(),
        parent_id: category.parent.as_ref().map(foreign_key_id),
        is_inbox: category.is_inbox,
    }
}

/// Lists the user's categories, the Inbox first and the others in the order they were created.
pub(super) async fn list(auth: Auth, db: Database) -> cot::Result<Json<Vec<api::Category>>> {
    let mut categories = owned(&db, user_id(&auth)?).await?;
    categories.sort_by_key(|category| (!category.is_inbox, category.id.expect("stored")));
    Ok(Json(categories.iter().map(view).collect()))
}

/// Returns a category.
pub(super) async fn get(
    auth: Auth,
    db: Database,
    Path(category_id): Path<i64>,
) -> cot::Result<Json<api::Category>> {
    let category = access::category(&db, user_id(&auth)?, category_id).await?;
    Ok(Json(view(&category)))
}

/// Creates a category, at the top level or inside another one (C3).
pub(super) async fn create(
    auth: Auth,
    db: Database,
    State(clock): ClockState,
    Json(request): Json<api::NewCategory>,
) -> cot::Result<Created<api::Category>> {
    let user_id = user_id(&auth)?;
    let name = name(&request.name)?;
    let now = clock.now();

    let mut transaction = db.begin().await?;
    let parent = match request.parent_id {
        Some(parent_id) => {
            let categories = owned(&mut transaction, user_id).await?;
            Some(check_parent(&categories, None, parent_id)?)
        }
        None => None,
    };
    let mut category = Category {
        id: Auto::auto(),
        owner: ForeignKey::PrimaryKey(Auto::fixed(user_id)),
        parent,
        name,
        is_inbox: false,
        created: now,
    };
    category.insert(&mut transaction).await?;
    let view = view(&category);
    events::record(
        &mut transaction,
        Some(user_id),
        now,
        Change::created("category.created", "category", view.id, &view),
    )
    .await?;
    transaction.commit().await?;

    Ok(Created(view))
}

/// Renames a category or moves it into another one.
pub(super) async fn update(
    auth: Auth,
    db: Database,
    State(clock): ClockState,
    Path(category_id): Path<i64>,
    Json(request): Json<api::UpdateCategory>,
) -> cot::Result<Json<api::Category>> {
    let user_id = user_id(&auth)?;

    let mut transaction = db.begin().await?;
    let mut category = access::category(&mut transaction, user_id, category_id).await?;
    let before = view(&category);
    if category.is_inbox && request != api::UpdateCategory::default() {
        return Err(ApiError::conflict("the Inbox can't be renamed or moved").into());
    }

    if let Some(new_name) = &request.name {
        category.name = name(new_name)?;
    }
    match request.parent_id {
        api::Update::Set(parent_id) => {
            let categories = owned(&mut transaction, user_id).await?;
            category.parent = Some(check_parent(&categories, Some(category_id), parent_id)?);
        }
        api::Update::Clear => category.parent = None,
        api::Update::Keep => {}
    }
    category.update(&mut transaction).await?;

    let after = view(&category);
    if after != before {
        let action = if after.parent_id == before.parent_id {
            "category.renamed"
        } else {
            "category.moved"
        };
        events::record(
            &mut transaction,
            Some(user_id),
            clock.now(),
            Change::updated(action, "category", category_id, &before, &after),
        )
        .await?;
    }
    transaction.commit().await?;

    Ok(Json(after))
}

/// Deletes a category with its sub-categories. Their tasks are deleted or moved to another
/// category, as the caller chooses (K7).
pub(super) async fn delete(
    auth: Auth,
    db: Database,
    State(clock): ClockState,
    Path(category_id): Path<i64>,
    UrlQuery(query): UrlQuery<api::DeleteCategoryQuery>,
) -> cot::Result<NoContent> {
    let user_id = user_id(&auth)?;
    let now = clock.now();

    let mut transaction = db.begin().await?;
    let category = access::category(&mut transaction, user_id, category_id).await?;
    if category.is_inbox {
        return Err(ApiError::conflict("the Inbox can't be deleted").into());
    }
    let categories = owned(&mut transaction, user_id).await?;
    let deleted = subtree(&categories, category_id);

    let mut tasks = Vec::new();
    for &id in &deleted {
        let key = ForeignKey::<Category>::PrimaryKey(Auto::fixed(id));
        tasks.extend(query!(Task, $category == key).all(&mut transaction).await?);
    }
    // sub-tasks go with their parents
    let all_tasks = tasks.len();
    tasks.retain(|task| task.parent.is_none());
    if !tasks.is_empty() {
        match query.tasks {
            None => {
                return Err(ApiError::conflict(format!(
                    "the category has {all_tasks} tasks: delete them with `tasks=delete`, or \
                     move them with `tasks=move&move_to=<category ID>`"
                ))
                .into());
            }
            Some(api::TaskDisposal::Delete) => {
                for task in tasks {
                    super::tasks::delete_task(&mut transaction, user_id, now, task).await?;
                }
            }
            Some(api::TaskDisposal::Move) => {
                let target_id = query
                    .move_to
                    .ok_or_else(|| ApiError::invalid("`tasks=move` needs `move_to`"))?;
                let target = access::category(&mut transaction, user_id, target_id).await?;
                if deleted.contains(&target_id) {
                    return Err(ApiError::invalid(
                        "the tasks can't move to a category that is being deleted",
                    )
                    .into());
                }
                for task in tasks {
                    super::tasks::move_task(&mut transaction, user_id, now, task, &target).await?;
                }
            }
        }
    }

    // sub-categories first, since a category can't be deleted while others are inside it
    for &id in deleted.iter().rev() {
        let category = categories
            .iter()
            .find(|category| category.id == Auto::fixed(id))
            .expect("the subtree is made of these categories");
        query!(Category, $id == id).delete(&mut transaction).await?;
        events::record(
            &mut transaction,
            Some(user_id),
            now,
            Change::deleted("category.deleted", "category", id, &view(category)),
        )
        .await?;
    }
    transaction.commit().await?;

    Ok(NoContent)
}

/// The categories the user owns.
pub(crate) async fn owned<DB: DatabaseBackend>(db: DB, user_id: i64) -> cot::Result<Vec<Category>> {
    let owner = ForeignKey::<DatabaseUser>::PrimaryKey(Auto::fixed(user_id));
    Ok(query!(Category, $owner == owner).all(db).await?)
}

/// Returns the user's Inbox.
pub(crate) async fn inbox<DB: DatabaseBackend>(db: DB, user_id: i64) -> cot::Result<Category> {
    let owner = ForeignKey::<DatabaseUser>::PrimaryKey(Auto::fixed(user_id));
    let inbox = query!(Category, $owner == owner && $is_inbox == true)
        .get(db)
        .await?;
    Ok(inbox.expect("every user has an Inbox"))
}

fn name(name: &str) -> Result<String, ApiError> {
    let name = name.trim();
    if name.is_empty() {
        Err(ApiError::invalid("the name can't be empty"))
    } else {
        Ok(name.to_owned())
    }
}

/// Checks that `parent_id` can hold `category_id` (or a new category, for `None`): it is one of
/// the user's categories, not the Inbox, and not the category itself or inside it.
fn check_parent(
    categories: &[Category],
    category_id: Option<i64>,
    parent_id: i64,
) -> Result<ForeignKey<Category>, ApiError> {
    let parent = categories
        .iter()
        .find(|category| category.id == Auto::fixed(parent_id))
        .ok_or(ApiError::NotFound("parent category"))?;
    if parent.is_inbox {
        return Err(ApiError::invalid("categories can't be nested in the Inbox"));
    }
    if let Some(category_id) = category_id
        && subtree(categories, category_id).contains(&parent_id)
    {
        return Err(ApiError::invalid(
            "a category can't be moved into itself or one of its sub-categories",
        ));
    }
    Ok(ForeignKey::from(parent))
}

/// The IDs of the category and everything nested in it, parents before their children.
pub(crate) fn subtree(categories: &[Category], root_id: i64) -> Vec<i64> {
    let mut ids = vec![root_id];
    let mut next = 0;
    while let Some(&parent_id) = ids.get(next) {
        ids.extend(
            categories
                .iter()
                .filter(|category| category.parent.as_ref().map(foreign_key_id) == Some(parent_id))
                .map(|category| category.id.expect("stored categories have an ID")),
        );
        next += 1;
    }
    ids
}
