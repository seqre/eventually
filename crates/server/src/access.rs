//! Who may see and change what (S1, S6).
//!
//! Every access check goes through this module. Until sharing comes in M8, a category and its
//! tasks are accessible only to the category's owner.

use cot::db::{Auto, DatabaseBackend, ForeignKey, Model, query};

use crate::api::error::ApiError;
use crate::models::{Category, Task};

/// Whether `user_id` may see and change the category and its tasks.
pub(crate) fn can_access(user_id: i64, category: &Category) -> bool {
    *category.owner.primary_key() == Auto::fixed(user_id)
}

/// Returns the category if `user_id` may access it. Categories the user can't access are reported
/// as missing, so their IDs don't reveal that they exist.
pub(crate) async fn category<DB: DatabaseBackend>(
    db: DB,
    user_id: i64,
    category_id: i64,
) -> cot::Result<Category> {
    let category = query!(Category, $id == category_id).get(db).await?;
    match category {
        Some(category) if can_access(user_id, &category) => Ok(category),
        _ => Err(ApiError::NotFound("category").into()),
    }
}

/// Returns the task and its category if `user_id` may access them.
pub(crate) async fn task<DB: DatabaseBackend>(
    mut db: DB,
    user_id: i64,
    task_id: i64,
) -> cot::Result<(Task, Category)> {
    let Some(task) = query!(Task, $id == task_id).get(&mut db).await? else {
        return Err(ApiError::NotFound("task").into());
    };
    let category_id = foreign_key_id(&task.category);
    let category = category(&mut db, user_id, category_id)
        .await
        .map_err(|_| ApiError::NotFound("task"))?;
    Ok((task, category))
}

/// The ID a foreign key points to.
pub(crate) fn foreign_key_id<T: Model<PrimaryKey = Auto<i64>>>(key: &ForeignKey<T>) -> i64 {
    key.primary_key()
        .expect("a stored foreign key always has an ID")
}
