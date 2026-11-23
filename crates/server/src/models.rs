//! The database models. Migrations are generated from them with `just migrations`.

use cot::auth::db::DatabaseUser;
use cot::db::{Auto, ForeignKey, LimitedString, model};
use jiff::Timestamp;
use jiff::civil::{Date, Time};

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
    /// The hour the user's day ends at, from 0 for midnight to 6 (S8): what happens before it
    /// counts for the day before.
    #[model(default = 0)]
    pub(crate) day_end: i64,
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
    /// The smallest part, in minutes, a plan splits a task into (F9); 0 for no limit.
    #[model(default = 30)]
    pub(crate) pacing_min_part_minutes: i64,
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
    /// Notes on the task in Markdown (T17); empty for none.
    #[model(default = "")]
    pub(crate) description: String,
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
    /// Who logged it, whose day it counts on (F10); `None` once their account is gone.
    #[model(foreign_key(on_delete = "set_none"))]
    pub(crate) user: Option<ForeignKey<DatabaseUser>>,
    pub(crate) at: Timestamp,
    /// How long was worked, in minutes; `None` for a check-in without a duration.
    pub(crate) minutes: Option<i64>,
    /// How much the check-in took off the remaining effort, so undoing it gives exactly that
    /// back; `None` when the task was unestimated.
    pub(crate) remaining_taken: Option<i64>,
}

/// A user's timer for the work on a task (T5), one per user: it measures while it runs, and
/// what it measured is logged as a check-in when it stops (`eventually_core::timer`).
#[derive(Debug, Clone)]
#[model]
pub(crate) struct Timer {
    #[model(primary_key)]
    pub(crate) id: Auto<i64>,
    #[model(unique, foreign_key(on_delete = "cascade"))]
    pub(crate) user: ForeignKey<DatabaseUser>,
    #[model(foreign_key(on_delete = "cascade"))]
    pub(crate) task: ForeignKey<Task>,
    /// When it was first started, the day the work counts on.
    pub(crate) started: Timestamp,
    /// The seconds measured by its spells before a pause.
    pub(crate) banked_seconds: i64,
    /// When the running spell began; `None` while it is paused.
    pub(crate) running_since: Option<Timestamp>,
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
    /// The category the change happened in (H2): a task's category after the change, or before
    /// it for a deleted task, or the category that changed itself; `None` for anything else.
    pub(crate) category: Option<i64>,
    /// The category a task was in before a change that moved it to another.
    pub(crate) moved_from: Option<i64>,
    /// The user whose settings or account changed, who can read the change in their history
    /// (H2); `None` for anything else.
    pub(crate) subject: Option<i64>,
}

/// Room for the name of a reminder's cadence or kind, or a digest's slot, such as
/// `every_three_days`.
pub(crate) const MAX_NOTIFICATION_NAME_LENGTH: u32 = 24;

/// Room for the name of a server setting, such as `vapid_private_key`.
pub(crate) const MAX_SETTING_NAME_LENGTH: u32 = 64;

/// A user's notification settings (N2, N3), and when their last digest went out. A user without
/// one has the defaults and hasn't had a digest yet.
#[derive(Debug, Clone)]
#[model]
pub(crate) struct NotificationSetting {
    #[model(primary_key)]
    pub(crate) id: Auto<i64>,
    #[model(unique, foreign_key(on_delete = "cascade"))]
    pub(crate) user: ForeignKey<DatabaseUser>,
    /// When the morning digest goes out; `None` when it's off.
    pub(crate) morning_digest: Option<Time>,
    /// When the evening digest goes out; `None` when it's off.
    pub(crate) evening_digest: Option<Time>,
    /// When the quiet hours start; `None` for none.
    pub(crate) quiet_from: Option<Time>,
    /// When the quiet hours end; set with `quiet_from`.
    pub(crate) quiet_to: Option<Time>,
    /// How many days before its deadline a task starts being reminded of.
    pub(crate) due_soon_days: i64,
    /// How often each kind of reminder comes back, by `eventually_core::notifications::Cadence`
    /// name.
    pub(crate) due_soon: LimitedString<MAX_NOTIFICATION_NAME_LENGTH>,
    pub(crate) overdue: LimitedString<MAX_NOTIFICATION_NAME_LENGTH>,
    pub(crate) tight: LimitedString<MAX_NOTIFICATION_NAME_LENGTH>,
    pub(crate) over: LimitedString<MAX_NOTIFICATION_NAME_LENGTH>,
    pub(crate) stalled: LimitedString<MAX_NOTIFICATION_NAME_LENGTH>,
    /// When digests were last looked at for the user; the next one is the first due after it.
    pub(crate) last_digest: Option<Timestamp>,
}

/// What notifies a user about a shared category and the categories nested in it that have no
/// choices of their own (N5). A user has at most one per category.
#[derive(Debug, Clone)]
#[model]
pub(crate) struct CategoryNotification {
    #[model(primary_key)]
    pub(crate) id: Auto<i64>,
    #[model(foreign_key(on_delete = "cascade"))]
    pub(crate) user: ForeignKey<DatabaseUser>,
    #[model(foreign_key(on_delete = "cascade"))]
    pub(crate) category: ForeignKey<Category>,
    pub(crate) muted: bool,
    pub(crate) new_task: bool,
    pub(crate) assigned: bool,
    pub(crate) completed: bool,
    pub(crate) up_for_grabs: bool,
}

/// The last day a reminder of one kind went out to a user about a task, or about all of their
/// tasks together, so it comes back at its cadence (N2).
#[derive(Debug, Clone)]
#[model]
pub(crate) struct Reminder {
    #[model(primary_key)]
    pub(crate) id: Auto<i64>,
    #[model(foreign_key(on_delete = "cascade"))]
    pub(crate) user: ForeignKey<DatabaseUser>,
    /// The task; `None` for all of the user's tasks together.
    #[model(foreign_key(on_delete = "cascade"))]
    pub(crate) task: Option<ForeignKey<Task>>,
    /// `due_soon`, `overdue`, `tight`, `over` or `stalled`.
    pub(crate) kind: LimitedString<MAX_NOTIFICATION_NAME_LENGTH>,
    /// The day it last went out, in the user's time zone.
    pub(crate) last_sent: Date,
}

/// A digest that went out to a user (N3).
#[derive(Debug, Clone)]
#[model]
pub(crate) struct Digest {
    #[model(primary_key)]
    pub(crate) id: Auto<i64>,
    #[model(foreign_key(on_delete = "cascade"))]
    pub(crate) user: ForeignKey<DatabaseUser>,
    pub(crate) sent: Timestamp,
    /// `morning` or `evening`.
    pub(crate) slot: LimitedString<MAX_NOTIFICATION_NAME_LENGTH>,
    pub(crate) read: bool,
}

/// One thing a digest tells a user about, or that waits for their next digest (N1, N5).
#[derive(Debug, Clone)]
#[model]
pub(crate) struct Notice {
    #[model(primary_key)]
    pub(crate) id: Auto<i64>,
    #[model(foreign_key(on_delete = "cascade"))]
    pub(crate) user: ForeignKey<DatabaseUser>,
    /// The digest it went out in; `None` while it waits for the next one.
    #[model(foreign_key(on_delete = "cascade"))]
    pub(crate) digest: Option<ForeignKey<Digest>>,
    /// When it happened.
    pub(crate) at: Timestamp,
    /// The notice as JSON in its API representation, `eventually_api::Notice`.
    pub(crate) body: String,
}

/// The most characters a push device's name has.
pub(crate) const MAX_DEVICE_NAME_LENGTH: u32 = 64;

/// A device a user's notifications are pushed to: a browser's push subscription (A4, N3). A
/// browser is one user's device at a time.
#[derive(Debug, Clone)]
#[model]
pub(crate) struct PushDevice {
    #[model(primary_key)]
    pub(crate) id: Auto<i64>,
    #[model(foreign_key(on_delete = "cascade"))]
    pub(crate) user: ForeignKey<DatabaseUser>,
    /// What the user calls it.
    pub(crate) name: LimitedString<MAX_DEVICE_NAME_LENGTH>,
    #[model(unique)]
    pub(crate) endpoint: String,
    /// The browser's public key, as unpadded URL-safe base64.
    pub(crate) p256dh: String,
    /// The shared authentication secret, as unpadded URL-safe base64.
    pub(crate) auth: String,
    pub(crate) created: Timestamp,
}

/// A value the server keeps for itself, such as its key for browser push, or how far
/// notifications have followed the events.
#[derive(Debug, Clone)]
#[model]
pub(crate) struct ServerSetting {
    #[model(primary_key)]
    pub(crate) id: Auto<i64>,
    #[model(unique)]
    pub(crate) name: LimitedString<MAX_SETTING_NAME_LENGTH>,
    pub(crate) value: String,
}

/// The most characters a webhook's name has.
pub(crate) const MAX_WEBHOOK_NAME_LENGTH: u32 = 64;

/// Room for the name of a webhook's scope or a delivery's state, such as `delivered`.
pub(crate) const MAX_WEBHOOK_STATE_LENGTH: u32 = 16;

/// A URL the changes are sent to as they happen (A3).
#[derive(Debug, Clone)]
#[model]
pub(crate) struct Webhook {
    #[model(primary_key)]
    pub(crate) id: Auto<i64>,
    /// What it is for.
    pub(crate) name: LimitedString<MAX_WEBHOOK_NAME_LENGTH>,
    pub(crate) url: String,
    /// Which changes it gets: `user`, `category` or `server`.
    pub(crate) scope: LimitedString<MAX_WEBHOOK_STATE_LENGTH>,
    /// The user a `user` webhook gets the changes of; it goes with their account.
    #[model(foreign_key(on_delete = "cascade"))]
    pub(crate) owner: Option<ForeignKey<DatabaseUser>>,
    /// The category a `category` webhook is for, or the one the others are narrowed to; the
    /// webhook goes with it.
    #[model(foreign_key(on_delete = "cascade"))]
    pub(crate) category: Option<ForeignKey<Category>>,
    /// The user whose changes a `server` webhook is narrowed to. Not a foreign key, like the
    /// actors of events.
    pub(crate) actor: Option<i64>,
    /// The actions it gets, such as `task.completed` or `task.*`, separated by commas; empty for
    /// every change.
    pub(crate) actions: String,
    /// The signing secret, `whsec_` and base64; it has to be kept as it is to sign with.
    pub(crate) secret: String,
    pub(crate) active: bool,
    /// ID of the user who set it up.
    pub(crate) created_by: i64,
    pub(crate) created: Timestamp,
    /// ID of the last event before it was set up: it gets only the ones after.
    pub(crate) after_event: i64,
}

/// A change sent to a webhook, or a test, with how its tries went (A3).
#[derive(Debug, Clone)]
#[model]
pub(crate) struct WebhookDelivery {
    #[model(primary_key)]
    pub(crate) id: Auto<i64>,
    #[model(foreign_key(on_delete = "cascade"))]
    pub(crate) webhook: ForeignKey<Webhook>,
    /// ID of the event sent; `None` for a test.
    pub(crate) event: Option<i64>,
    /// The `type` sent, such as `task.created` or `webhook.test`.
    pub(crate) action: String,
    /// The body sent, as JSON, the same on each try.
    pub(crate) body: String,
    /// `pending`, `delivered`, `retrying` or `failed`.
    pub(crate) state: LimitedString<MAX_WEBHOOK_STATE_LENGTH>,
    pub(crate) attempts: i64,
    /// The status of the last answer; `None` when there was none.
    pub(crate) status_code: Option<i64>,
    /// Why the last try failed.
    pub(crate) error: Option<String>,
    pub(crate) created: Timestamp,
    pub(crate) last_attempt: Option<Timestamp>,
}
