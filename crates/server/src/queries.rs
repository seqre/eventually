//! Queries the ORM can't express, as raw SQL (docs/STACK.md 2.2). Raw SQL is checked only when
//! it runs, so each query has a test against a real database in `tests/queries.rs`.

use std::collections::HashMap;

use cot::db::{Database, model};
use jiff::Timestamp;

/// A task's check-ins, added up: the sum of their durations and the latest of them.
#[derive(Debug)]
#[model(model_type = "internal")]
struct TaskCheckIns {
    #[model(primary_key)]
    task: i64,
    minutes: i64,
    last: Timestamp,
}

/// A task's own check-ins, without its sub-tasks', added up (T5).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CheckIns {
    /// The time spent in minutes: the sum of their durations.
    pub minutes: i64,
    /// When the latest one was made.
    pub last: Timestamp,
}

/// The check-ins of each task of a category that has any, added up (T5, F5). Tasks without
/// check-ins are left out.
///
/// # Errors
///
/// Returns an error if the database can't be read.
pub async fn check_ins_in_category(
    db: &Database,
    category_id: i64,
) -> cot::Result<HashMap<i64, CheckIns>> {
    let rows: Vec<TaskCheckIns> = db
        .raw_as_with(
            "SELECT task.id, COALESCE(SUM(check_in.minutes), 0), MAX(check_in.at)
             FROM eventually__task AS task
             JOIN eventually__check_in AS check_in ON check_in.task = task.id
             WHERE task.category = ?
             GROUP BY task.id",
            &[&category_id],
        )
        .await?;
    Ok(rows
        .into_iter()
        .map(|row| {
            let check_ins = CheckIns {
                minutes: row.minutes,
                last: row.last,
            };
            (row.task, check_ins)
        })
        .collect())
}
