//! Queries the ORM can't express, as raw SQL (docs/STACK.md 2.2). Raw SQL is checked only when
//! it runs, so each query has a test against a real database in `tests/queries.rs`.

use std::collections::HashMap;

use cot::db::{Database, model};

/// A task's time spent: the sum of its check-ins' durations.
#[derive(Debug)]
#[model(model_type = "internal")]
struct TimeSpent {
    #[model(primary_key)]
    task: i64,
    minutes: i64,
}

/// The time spent in minutes on each task of a category that has any check-ins (T5). Tasks
/// without check-ins are left out.
///
/// # Errors
///
/// Returns an error if the database can't be read.
pub async fn time_spent_in_category(
    db: &Database,
    category_id: i64,
) -> cot::Result<HashMap<i64, i64>> {
    let rows: Vec<TimeSpent> = db
        .raw_as_with(
            "SELECT task.id, COALESCE(SUM(check_in.minutes), 0)
             FROM eventually__task AS task
             JOIN eventually__check_in AS check_in ON check_in.task = task.id
             WHERE task.category = ?
             GROUP BY task.id",
            &[&category_id],
        )
        .await?;
    Ok(rows
        .into_iter()
        .map(|row| (row.task, row.minutes))
        .collect())
}
