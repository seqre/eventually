//! Missed soft deadlines move forward by the length of their window (N4).

use std::collections::HashMap;

use cot::db::{Database, Model, query};
use eventually_core::Clock;
use jiff::civil::Date;

use crate::access::foreign_key_id;
use crate::accounts;
use crate::api::tasks::{deadline, load_view, set_deadline_to};
use crate::assignment;
use crate::events::{self, Change};
use crate::models::{Category, Task};
use crate::tree;

/// Moves every open task's missed soft deadline forward, so it ends today or later. A task's
/// days follow the time zone of whoever holds it: its assignee, or its category's owner. Each
/// move is a change the server makes, recorded as `task.deadline_moved`, which notifies about it.
pub(crate) async fn move_missed(db: &Database, clock: &dyn Clock) -> cot::Result<()> {
    let tasks: Vec<Task> = Task::objects()
        .all(db)
        .await?
        .into_iter()
        .filter(|task| tree::is_open(task) && task.deadline_window.is_some())
        .collect();
    if tasks.is_empty() {
        return Ok(());
    }
    let owners: HashMap<i64, i64> = Category::objects()
        .all(db)
        .await?
        .iter()
        .map(|category| {
            let id = category.id.expect("stored categories have an ID");
            (id, foreign_key_id(&category.owner))
        })
        .collect();

    let mut todays: HashMap<i64, Option<Date>> = HashMap::new();
    let now = clock.now();
    for mut task in tasks {
        let holder =
            assignment::of(&task).or_else(|| owners.get(&foreign_key_id(&task.category)).copied());
        let Some(holder) = holder else {
            continue;
        };
        let today = if let Some(today) = todays.get(&holder) {
            *today
        } else {
            let today = accounts::get(db, holder)
                .await
                .ok()
                .map(|(_, profile)| accounts::today(&profile, clock));
            todays.insert(holder, today);
            today
        };
        let Some(today) = today else {
            continue;
        };
        if deadline(&task)
            .and_then(|deadline| deadline.moved_forward(today))
            .is_none()
        {
            continue;
        }

        // read it again in the transaction, in case it changed since
        let id = task.id.expect("stored tasks have an ID");
        let mut transaction = db.begin().await?;
        let Some(current) = query!(Task, $id == id).get(&mut transaction).await? else {
            continue;
        };
        task = current;
        let Some(moved) = deadline(&task)
            .filter(|_| tree::is_open(&task))
            .and_then(|deadline| deadline.moved_forward(today))
        else {
            continue;
        };
        let before = load_view(&mut transaction, &task).await?;
        set_deadline_to(&mut task, Some(moved));
        task.update(&mut transaction).await?;
        let after = load_view(&mut transaction, &task).await?;
        events::record(
            &mut transaction,
            None,
            now,
            Change::updated("task.deadline_moved", "task", id, &before, &after),
        )
        .await?;
        transaction.commit().await?;
    }
    Ok(())
}
