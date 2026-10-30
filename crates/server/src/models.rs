//! The database models. Migrations are generated from them with `just migrations`.

use cot::auth::db::DatabaseUser;
use cot::db::{Auto, ForeignKey, LimitedString, model};
use jiff::Timestamp;
use jiff::civil::Date;

/// The longest IANA time zone name is 32 characters; this leaves room.
pub(crate) const MAX_TIME_ZONE_LENGTH: u32 = 64;

/// Room for a recurring task's schedule, such as `weeks/2/tue,thu`.
pub(crate) const MAX_SCHEDULE_LENGTH: u32 = 64;

/// Room for the name of a soft deadline's window, such as `three_days`.
pub(crate) const MAX_WINDOW_LENGTH: u32 = 16;

/// Room for the name of a kind of week of free time, such as `weekdays_and_weekend`.
pub(crate) const MAX_WEEK_KIND_LENGTH: u32 = 32;

/// Room for the kind of a one-time link, such as `password_reset`.
pub(crate) const MAX_LINK_KIND_LENGTH: u32 = 16;

/// A BLAKE3 hash in hex.
pub(crate) const HASH_LENGTH: u32 = 64;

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
    /// An admin of the server, who creates the other accounts (S2).
    pub(crate) is_admin: bool,
    /// The name other users see; empty for the username.
    #[model(default = "")]
    pub(crate) display_name: String,
    /// Whether the user can log in (S2); an admin deactivates an account instead of deleting it
    /// to keep its data.
    #[model(default = true)]
    pub(crate) active: bool,
    /// Whether the user has turned on the Quick wins list (P12).
    #[model(default = false)]
    pub(crate) quick_wins: bool,
    /// The longest original estimate a quick win can have, in minutes (P12).
    #[model(default = 30)]
    pub(crate) quick_win_limit: i64,
    /// Whether the safety margin applies to soft deadlines too (M6).
    #[model(default = false)]
    pub(crate) margin_soft_deadlines: bool,
    /// Whether the safety margin applies to recurring tasks too (M6).
    #[model(default = false)]
    pub(crate) margin_recurring: bool,
    /// The percentage of the free time from which the hours needed count as tight (F5).
    #[model(default = 80)]
    pub(crate) pacing_tight_percent: i64,
    /// The least remaining effort, in minutes, that makes a task big enough to stall (F5).
    #[model(default = 480)]
    pub(crate) stalled_minutes: i64,
    /// How many days without anything logged make a big task stalled (F5).
    #[model(default = 7)]
    pub(crate) stalled_days: i64,
    /// The least estimate, in minutes, that gets a recurring task pacing nudges (F6).
    #[model(default = 240)]
    pub(crate) recurring_pacing_minutes: i64,
}

/// A row of a user's safety margin table (M2). A user without any has no margin (M3).
#[derive(Debug, Clone)]
#[model]
pub(crate) struct MarginRange {
    #[model(primary_key)]
    pub(crate) id: Auto<i64>,
    #[model(foreign_key(on_delete = "cascade"))]
    pub(crate) user: ForeignKey<DatabaseUser>,
    /// The least remaining effort the row is for, in minutes.
    pub(crate) from_minutes: i64,
    /// The percentage of the remaining effort; 0 for no margin.
    pub(crate) percent: i64,
}

/// A user's safety margin turned off or back on for a category and its sub-categories (M5). It
/// is the user's setting, not the category's (M1): a user has at most one per category.
#[derive(Debug, Clone)]
#[model]
pub(crate) struct MarginCategory {
    #[model(primary_key)]
    pub(crate) id: Auto<i64>,
    #[model(foreign_key(on_delete = "cascade"))]
    pub(crate) user: ForeignKey<DatabaseUser>,
    #[model(foreign_key(on_delete = "cascade"))]
    pub(crate) category: ForeignKey<Category>,
    pub(crate) applies: bool,
}

/// A user's usual free time per day (F1). A user without one hasn't set their free time.
#[derive(Debug, Clone)]
#[model]
pub(crate) struct FreeTimeWeek {
    #[model(primary_key)]
    pub(crate) id: Auto<i64>,
    #[model(unique, foreign_key(on_delete = "cascade"))]
    pub(crate) user: ForeignKey<DatabaseUser>,
    /// How the week is set, such as `every_day`, so the settings show it the same way.
    pub(crate) kind: LimitedString<MAX_WEEK_KIND_LENGTH>,
    /// Free minutes on each day of the week.
    pub(crate) monday: i64,
    pub(crate) tuesday: i64,
    pub(crate) wednesday: i64,
    pub(crate) thursday: i64,
    pub(crate) friday: i64,
    pub(crate) saturday: i64,
    pub(crate) sunday: i64,
}

/// Free time for specific dates instead of the usual (F2). A user's overrides don't overlap.
#[derive(Debug, Clone)]
#[model]
pub(crate) struct FreeTimeOverride {
    #[model(primary_key)]
    pub(crate) id: Auto<i64>,
    #[model(foreign_key(on_delete = "cascade"))]
    pub(crate) user: ForeignKey<DatabaseUser>,
    pub(crate) first: Date,
    pub(crate) last: Date,
    /// Free minutes on each of these days.
    pub(crate) minutes: i64,
}

/// The ranking weights of the whole server, set by the admin (P4, P5). There is at most one row;
/// without it the defaults of `eventually_core::ranking::Weights` apply.
#[derive(Debug, Clone)]
#[model]
pub(crate) struct RankingWeights {
    #[model(primary_key)]
    pub(crate) id: Auto<i64>,
    pub(crate) deadline_pressure: f64,
    pub(crate) hard_deadline: f64,
    pub(crate) unblocking: f64,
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

/// A user a category is shared with, and with it its whole subtree (S4). The category's owner
/// isn't a member: a category without members is private.
#[derive(Debug, Clone)]
#[model]
pub(crate) struct Membership {
    #[model(primary_key)]
    pub(crate) id: Auto<i64>,
    #[model(foreign_key(on_delete = "cascade"))]
    pub(crate) category: ForeignKey<Category>,
    #[model(foreign_key(on_delete = "cascade"))]
    pub(crate) user: ForeignKey<DatabaseUser>,
    /// When they became a member; the longest-standing member takes over when the owner leaves
    /// (S7).
    pub(crate) joined: Timestamp,
}

/// A one-time link the admin sends: an invitation to set up an account, or a password reset
/// (S2). Only the hash of its secret is stored.
#[derive(Debug, Clone)]
#[model]
pub(crate) struct AccountLink {
    #[model(primary_key)]
    pub(crate) id: Auto<i64>,
    /// `invitation` or `password_reset`.
    pub(crate) kind: LimitedString<MAX_LINK_KIND_LENGTH>,
    #[model(unique)]
    pub(crate) token_hash: LimitedString<HASH_LENGTH>,
    /// The user whose password it resets, or the account an invitation set up once used.
    #[model(foreign_key(on_delete = "cascade"))]
    pub(crate) user: Option<ForeignKey<DatabaseUser>>,
    /// Who an invitation is for, as the admin noted.
    pub(crate) note: Option<String>,
    /// ID of the admin who made it.
    pub(crate) created_by: i64,
    pub(crate) created: Timestamp,
    pub(crate) expires: Timestamp,
    pub(crate) used: Option<Timestamp>,
}

/// A task.
#[derive(Debug, Clone)]
#[model]
pub(crate) struct Task {
    #[model(primary_key)]
    pub(crate) id: Auto<i64>,
    pub(crate) category: ForeignKey<Category>,
    /// The task this one is a sub-task of, always in the same category (T7). Sub-tasks are
    /// deleted before their parent.
    pub(crate) parent: Option<ForeignKey<Task>>,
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
    /// The task's key in its category's order (O1, `eventually_core::order`), or a sub-task's
    /// in the order of its parent's sub-tasks; `None` for a task with a deadline or one in
    /// Unranked. Tied tasks share a key.
    pub(crate) position: Option<String>,
    /// When the task last went into Unranked (O4); `None` when that was when it was created.
    pub(crate) unranked_since: Option<Timestamp>,
    /// Who the task is assigned to (S6): in a shared category a member, or `None` for a task up
    /// for grabs (P11); in a private category its owner, or `None`, which counts as the owner too
    /// (P9).
    #[model(foreign_key(on_delete = "set_none"))]
    pub(crate) assignee: Option<ForeignKey<DatabaseUser>>,
    pub(crate) created: Timestamp,
    pub(crate) completed: Option<Timestamp>,
    /// When the task was rejected, or skipped if `skipped` is set.
    pub(crate) rejected: Option<Timestamp>,
    /// Whether the rejection was skipping an occurrence of a recurring task, or of one of its
    /// sub-tasks (T12): a skipped task counts as rejected, but the next occurrence still comes.
    #[model(default = false)]
    pub(crate) skipped: bool,
    /// The schedule the task recurs on, by `eventually_core::recurrence::Schedule::code`; `None`
    /// for a one-off task (T12).
    pub(crate) recurrence: Option<LimitedString<MAX_SCHEDULE_LENGTH>>,
    /// The day this occurrence of a recurring task is for (T13, T14); set with `recurrence`.
    pub(crate) occurrence: Option<Date>,
    /// Whether the next occurrence stays with the assignee in a shared category (T15).
    #[model(default = false)]
    pub(crate) keep_assignee: bool,
    /// The occurrence this one was copied from when it was closed (T13).
    #[model(foreign_key(on_delete = "set_none"))]
    pub(crate) previous: Option<ForeignKey<Task>>,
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
