//! Queries the ORM can't express, as raw SQL (docs/STACK.md 2.2). Raw SQL is checked only when
//! it runs, so each query has a test against a real database: in `tests/queries.rs`, or for
//! those the API answers with directly, the history and search, in the API's tests.

use std::collections::{HashMap, HashSet};

use cot::db::{Database, model};
use eventually_api::TaskStateFilter;
use jiff::Timestamp;
use jiff::civil::Date;
use serde_json::Value;

use crate::models::{Event, Task};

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

/// IDs, or names, as a JSON array, for `json_each` in SQL.
fn json_list<T: Into<Value>>(items: impl IntoIterator<Item = T>) -> String {
    Value::from(items.into_iter().map(Into::into).collect::<Vec<Value>>()).to_string()
}

/// Which events [`events`] returns (H2).
#[derive(Debug)]
pub(crate) struct EventFilter<'a> {
    /// Only events older than the one with this ID.
    pub(crate) before: i64,
    /// Only events this user can read, as their ID and the categories they can see: those in
    /// the categories, or the ones a task moved from, and those about the user's own settings.
    /// `None` for every event.
    pub(crate) reader: Option<(i64, &'a HashSet<i64>)>,
    /// Only events in these categories, or about tasks that moved from them.
    pub(crate) categories: Option<&'a [i64]>,
    /// Only events about this task.
    pub(crate) task: Option<i64>,
    /// Only events about this user's settings and account.
    pub(crate) subject: Option<i64>,
    /// Only events this user caused.
    pub(crate) actor: Option<i64>,
    /// Only this action, or with `.*` at its end every action of a kind of thing.
    pub(crate) action: Option<&'a str>,
    /// Never these actions.
    pub(crate) excluded: &'a [&'a str],
    /// At most this many.
    pub(crate) limit: u32,
}

/// The events the filter lets through, newest first.
pub(crate) async fn events(db: &Database, filter: &EventFilter<'_>) -> cot::Result<Vec<Event>> {
    let (reader, visible) = match filter.reader {
        Some((id, categories)) => (Some(id), json_list(categories.iter().copied())),
        None => (None, "[]".to_owned()),
    };
    let categories = filter.categories.map(|ids| json_list(ids.iter().copied()));
    Ok(db
        .raw_as_with(
            r#"SELECT id, actor, action, entity, entity_id, "before", "after", at, category,
                moved_from, subject
            FROM eventually__event
            WHERE id < ?1
              AND (?2 IS NULL OR subject = ?2
                OR category IN (SELECT value FROM json_each(?3))
                OR moved_from IN (SELECT value FROM json_each(?3)))
              AND (?4 IS NULL OR category IN (SELECT value FROM json_each(?4))
                OR moved_from IN (SELECT value FROM json_each(?4)))
              AND (?5 IS NULL OR (entity = 'task' AND entity_id = ?5))
              AND (?6 IS NULL OR subject = ?6)
              AND (?7 IS NULL OR actor = ?7)
              AND (?8 IS NULL OR action = ?8
                OR (substr(?8, -2) = '.*'
                  AND substr(action, 1, length(?8) - 1) = substr(?8, 1, length(?8) - 1)))
              AND action NOT IN (SELECT value FROM json_each(?9))
            ORDER BY id DESC
            LIMIT ?10"#,
            &[
                &filter.before,
                &reader,
                &visible,
                &categories,
                &filter.task,
                &filter.subject,
                &filter.actor,
                &filter.action.map(str::to_owned),
                &json_list(filter.excluded.iter().copied()),
                &i64::from(filter.limit),
            ],
        )
        .await?)
}

/// What [`search_tasks`] looks for (H3).
#[derive(Debug)]
pub(crate) struct TaskSearch<'a> {
    /// An FTS5 query over the titles and descriptions.
    pub(crate) words: &'a str,
    /// Only tasks in these categories.
    pub(crate) categories: &'a [i64],
    pub(crate) state: TaskStateFilter,
    /// Today for the user, which tells open tasks that have started from upcoming ones.
    pub(crate) today: Date,
    pub(crate) limit: u32,
    pub(crate) offset: u32,
}

/// The tasks whose titles and descriptions match, in the FTS5 index `eventually__task_search`
/// (migrations `m_0011_history` and `m_0014_description`): open ones first, newest first, then
/// closed ones, the most recently closed first. A sub-task waits with a task above it that hasn't started (T8).
pub(crate) async fn search_tasks(db: &Database, search: &TaskSearch<'_>) -> cot::Result<Vec<Task>> {
    let state = match search.state {
        TaskStateFilter::Open => "open",
        TaskStateFilter::Upcoming => "upcoming",
        TaskStateFilter::Closed => "closed",
        TaskStateFilter::All => "all",
    };
    Ok(db
        .raw_as_with(
            "WITH RECURSIVE waiting(id) AS (
                SELECT id FROM eventually__task WHERE start_date > ?4
                UNION
                SELECT sub_task.id FROM eventually__task AS sub_task
                JOIN waiting ON sub_task.parent = waiting.id
            )
            SELECT task.id, task.category, task.parent, task.title, task.description, task.deadline,
                task.deadline_window, task.start_date, task.effort, task.remaining_effort,
                task.position, task.unranked_since, task.assignee, task.created, task.completed,
                task.rejected, task.skipped, task.recurrence, task.occurrence, task.keep_assignee,
                task.previous
            FROM eventually__task_search
            JOIN eventually__task AS task ON task.id = eventually__task_search.rowid
            WHERE eventually__task_search MATCH ?1
              AND task.category IN (SELECT value FROM json_each(?2))
              AND CASE ?3
                WHEN 'all' THEN 1
                WHEN 'closed' THEN task.completed IS NOT NULL OR task.rejected IS NOT NULL
                WHEN 'open' THEN task.completed IS NULL AND task.rejected IS NULL
                  AND task.id NOT IN (SELECT id FROM waiting)
                ELSE task.completed IS NULL AND task.rejected IS NULL
                  AND task.id IN (SELECT id FROM waiting)
              END
            ORDER BY task.completed IS NULL AND task.rejected IS NULL DESC,
              coalesce(task.completed, task.rejected, task.created) DESC, task.id DESC
            LIMIT ?5 OFFSET ?6",
            &[
                &search.words,
                &json_list(search.categories.iter().copied()),
                &state,
                &search.today,
                &i64::from(search.limit),
                &i64::from(search.offset),
            ],
        )
        .await?)
}

/// A task's first estimate, as the history of changes keeps it (H1).
#[derive(Debug)]
#[model(model_type = "internal")]
struct FirstEstimate {
    #[model(primary_key)]
    task: i64,
    hours: f64,
}

/// The first estimate each of these tasks was given, in hours, as the history of changes keeps
/// it (H1, R5): the earliest change that left it with an estimate of its own. A task that never
/// had one since the history began is left out.
///
/// # Errors
///
/// Returns an error if the database can't be read.
pub(crate) async fn first_estimates(
    db: &Database,
    task_ids: &[i64],
) -> cot::Result<HashMap<i64, f64>> {
    let rows: Vec<FirstEstimate> = db
        .raw_as_with(
            r#"SELECT entity_id, CAST(json_extract("after", '$.own_effort') AS REAL)
            FROM eventually__event
            WHERE entity = 'task'
              AND entity_id IN (SELECT value FROM json_each(?1))
              AND json_extract("after", '$.own_effort') IS NOT NULL
            ORDER BY id"#,
            &[&json_list(task_ids.iter().copied())],
        )
        .await?;
    let mut first = HashMap::new();
    for row in rows {
        first.entry(row.task).or_insert(row.hours);
    }
    Ok(first)
}

/// A check-in with a duration, as the statistics count it.
#[derive(Debug)]
#[model(model_type = "internal")]
pub(crate) struct Logged {
    #[model(primary_key)]
    id: i64,
    pub(crate) at: Timestamp,
    pub(crate) minutes: i64,
    /// Who logged it; `None` once their account is gone.
    pub(crate) by: Option<i64>,
}

/// The check-ins with a duration on the tasks of these categories (T5, R9).
///
/// # Errors
///
/// Returns an error if the database can't be read.
pub(crate) async fn logged(db: &Database, category_ids: &[i64]) -> cot::Result<Vec<Logged>> {
    Ok(db
        .raw_as_with(
            r#"SELECT check_in.id, check_in.at, check_in.minutes, check_in."user"
            FROM eventually__check_in AS check_in
            JOIN eventually__task AS task ON task.id = check_in.task
            WHERE task.category IN (SELECT value FROM json_each(?1))
              AND check_in.minutes IS NOT NULL"#,
            &[&json_list(category_ids.iter().copied())],
        )
        .await?)
}
