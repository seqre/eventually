//! The database models. Migrations are generated from them with `just migrations`.

use cot::auth::db::DatabaseUser;
use cot::db::{Auto, ForeignKey, LimitedString, model};
use jiff::Timestamp;
use jiff::civil::Date;

/// The longest IANA time zone name is 32 characters; this leaves room.
pub(crate) const MAX_TIME_ZONE_LENGTH: u32 = 64;

/// Room for the name of a soft deadline's window, such as `three_days`.
pub(crate) const MAX_WINDOW_LENGTH: u32 = 16;

/// Settings of a user that Cot's `DatabaseUser` doesn't hold (docs/STACK.md 2.6).
#[derive(Debug, Clone)]
#[model]
pub(crate) struct Profile {
    #[model(primary_key)]
    pub(crate) id: Auto<i64>,
    #[model(unique, foreign_key(on_delete = "cascade"))]
    pub(crate) user: ForeignKey<DatabaseUser>,
    /// IANA time zone name, such as `Europe/Warsaw` (S8).
    pub(crate) time_zone: LimitedString<MAX_TIME_ZONE_LENGTH>,
    /// The server admin, who creates the other accounts (S2).
    pub(crate) is_admin: bool,
}

/// A category of tasks. Categories nest to any depth (C3); each user has one Inbox (C2).
#[derive(Debug, Clone)]
#[model]
pub(crate) struct Category {
    #[model(primary_key)]
    pub(crate) id: Auto<i64>,
    #[model(foreign_key(on_delete = "cascade"))]
    pub(crate) owner: ForeignKey<DatabaseUser>,
    pub(crate) parent: Option<ForeignKey<Category>>,
    pub(crate) name: String,
    pub(crate) is_inbox: bool,
    pub(crate) created: Timestamp,
}

/// A user a category is shared with. Sharing comes in M8; until then the table stays empty, and
/// access is checked against the owner alone (`access`).
#[derive(Debug, Clone)]
#[model]
pub(crate) struct CategoryMember {
    #[model(primary_key)]
    pub(crate) id: Auto<i64>,
    #[model(foreign_key(on_delete = "cascade"))]
    pub(crate) category: ForeignKey<Category>,
    #[model(foreign_key(on_delete = "cascade"))]
    pub(crate) user: ForeignKey<DatabaseUser>,
}

/// A task.
#[derive(Debug, Clone)]
#[model]
pub(crate) struct Task {
    #[model(primary_key)]
    pub(crate) id: Auto<i64>,
    pub(crate) category: ForeignKey<Category>,
    pub(crate) title: String,
    /// The day that counts as the deadline: the hard date, or a soft window's last day (T9).
    pub(crate) deadline: Option<Date>,
    /// The window of a soft deadline, by its `eventually_core` name; `None` for a hard one.
    pub(crate) deadline_window: Option<LimitedString<MAX_WINDOW_LENGTH>>,
    /// The earliest day the task can be worked on (T8).
    pub(crate) start_date: Option<Date>,
    /// The estimate in minutes; `None` for an unestimated task (T1, T3).
    pub(crate) effort: Option<i64>,
    /// The effort still left in minutes, set whenever `effort` is (T4).
    pub(crate) remaining_effort: Option<i64>,
    /// The task's key in its category's order (O1, `eventually_core::order`); `None` for a task
    /// with a deadline or one in Unranked. Tied tasks share a key.
    pub(crate) position: Option<String>,
    /// When the task last went into Unranked (O4); `None` when that was when it was created.
    pub(crate) unranked_since: Option<Timestamp>,
    /// Who the task is for. Set to the creator until assignees can be chosen (M8).
    #[model(foreign_key(on_delete = "set_none"))]
    pub(crate) assignee: Option<ForeignKey<DatabaseUser>>,
    pub(crate) created: Timestamp,
    pub(crate) completed: Option<Timestamp>,
    pub(crate) rejected: Option<Timestamp>,
}

/// A "worked on it" check-in (T5). The task's time spent is the sum of its check-ins.
#[derive(Debug, Clone)]
#[model]
pub(crate) struct CheckIn {
    #[model(primary_key)]
    pub(crate) id: Auto<i64>,
    #[model(foreign_key(on_delete = "cascade"))]
    pub(crate) task: ForeignKey<Task>,
    pub(crate) at: Timestamp,
    /// How long was worked, in minutes; `None` for a check-in without a duration.
    pub(crate) minutes: Option<i64>,
    /// How much the check-in took off the remaining effort, so undoing it gives exactly that
    /// back; `None` when the task was unestimated.
    pub(crate) remaining_taken: Option<i64>,
}

/// A change, recorded in the same transaction as the change itself (H1, docs/STACK.md 2.3).
#[derive(Debug, Clone)]
#[model]
pub(crate) struct Event {
    #[model(primary_key)]
    pub(crate) id: Auto<i64>,
    /// ID of the user who made the change; `None` for changes made by the server itself. Not a
    /// foreign key, so the history outlives deleted accounts.
    pub(crate) actor: Option<i64>,
    /// What happened, such as `task.completed`.
    pub(crate) action: String,
    /// The kind of entity that changed, such as `task`.
    pub(crate) entity: String,
    pub(crate) entity_id: i64,
    /// The entity before the change, as JSON in its API representation; `None` when it was
    /// created.
    pub(crate) before: Option<String>,
    /// The entity after the change; `None` when it was deleted.
    pub(crate) after: Option<String>,
    pub(crate) at: Timestamp,
}
