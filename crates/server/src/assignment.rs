//! Who a task is assigned to (S6, S7, P9, T16). A task in a shared category is assigned to one of
//! its members or to nobody, which puts it up for grabs (P11). A task in a private category is
//! always its owner's.

use cot::auth::db::DatabaseUser;
use cot::db::{Auto, DatabaseBackend, ForeignKey, Model, query};
use jiff::Timestamp;

use crate::access::{Sharing, foreign_key_id};
use crate::api::error::ApiError;
use crate::api::tasks::load_view;
use crate::events::{self, Change};
use crate::models::{Category, Task};
use crate::tree;

/// The user assigned to the task now.
pub(crate) fn of(task: &Task) -> Option<i64> {
    task.assignee.as_ref().map(foreign_key_id)
}

/// A foreign key to the user `user_id`.
pub(crate) fn user_key(user_id: Option<i64>) -> Option<ForeignKey<DatabaseUser>> {
    user_id.map(|id| ForeignKey::PrimaryKey(Auto::fixed(id)))
}

/// Who a task of the category `category_id` is assigned to when `wanted` is asked for: in a
/// private category its owner, in a shared one `wanted` if they are a member (S6).
///
/// # Errors
///
/// Returns an error if `wanted` isn't a member, or the category is private and `wanted` isn't
/// its owner.
pub(crate) fn checked(
    sharing: &Sharing,
    category_id: i64,
    wanted: Option<i64>,
) -> Result<Option<i64>, ApiError> {
    let owner = sharing
        .owner(category_id)
        .expect("the category is in its own tree");
    if !sharing.is_shared(category_id) {
        return match wanted {
            None => Ok(Some(owner)),
            Some(user_id) if user_id == owner => Ok(Some(owner)),
            Some(_) => Err(ApiError::invalid(
                "a task in a private category is its owner's; share the category to assign it \
                 to someone else",
            )),
        };
    }
    match wanted {
        Some(user_id) if !sharing.can_be_assigned(user_id, category_id) => Err(ApiError::invalid(
            "a task can be assigned only to a member of its category",
        )),
        wanted => Ok(wanted),
    }
}

/// Who an open task of the category is assigned to after its category changed, it moved, or a
/// member left (S7, T16): in a private category its owner; in a shared one the same member if
/// they still are one, and nobody otherwise.
fn settled(sharing: &Sharing, category_id: i64, current: Option<i64>) -> Option<i64> {
    if sharing.is_shared(category_id) {
        current.filter(|&user_id| sharing.can_be_assigned(user_id, category_id))
    } else {
        sharing.owner(category_id)
    }
}

/// Settles who the open tasks of these categories, all of one tree, are assigned to, and records
/// each change, as part of a larger change by `actor`.
pub(crate) async fn settle<DB: DatabaseBackend>(
    mut db: DB,
    actor: i64,
    now: Timestamp,
    category_ids: &[i64],
) -> cot::Result<()> {
    let Some(&first) = category_ids.first() else {
        return Ok(());
    };
    let Some(category) = query!(Category, $id == first).get(&mut db).await? else {
        return Ok(());
    };
    let sharing = Sharing::around(&mut db, &category).await?;
    for &category_id in category_ids {
        let key = ForeignKey::<Category>::PrimaryKey(Auto::fixed(category_id));
        let tasks = query!(Task, $category == key).all(&mut db).await?;
        for mut task in tasks.into_iter().filter(tree::is_open) {
            let assignee = settled(&sharing, category_id, of(&task));
            if assignee == of(&task) {
                continue;
            }
            let before = load_view(&mut db, &task).await?;
            task.assignee = user_key(assignee);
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
    }
    Ok(())
}
