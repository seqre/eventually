//! Reminders and notifications (N1–N5): the settings, the choices for each shared category, the
//! notification feed and browser push.

use jiff::Timestamp;
use jiff::civil::{Date, Time};
use serde::{Deserialize, Serialize};

use crate::{Deadline, PacingWarning, Person};

/// Body of `GET` and `PUT /api/v1/me/notifications/settings`: when the user's digests go out and
/// how often reminders come back (N2, N3). Everything waits for the next digest; nothing goes out
/// on its own.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct NotificationSettings {
    /// When the morning digest goes out, in whole minutes, such as `08:00`; `null` to turn it off.
    /// 08:00 by default.
    #[cfg_attr(feature = "schemars", schemars(with = "Option<String>", extend("format" = "partial-time")))]
    pub morning_digest: Option<Time>,
    /// When the evening digest goes out; `null` to turn it off. 18:00 by default.
    #[cfg_attr(feature = "schemars", schemars(with = "Option<String>", extend("format" = "partial-time")))]
    pub evening_digest: Option<Time>,
    /// Hours when no digest goes out; a digest that falls in them waits for the next one.
    /// From 22:00 to 07:00 by default; `null` for none.
    pub quiet_hours: Option<QuietHours>,
    /// How often each kind of reminder comes back.
    pub reminders: Reminders,
}

/// Hours of the day when no digest goes out (N3). They can run past midnight.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct QuietHours {
    /// When they start, in whole minutes.
    #[cfg_attr(feature = "schemars", schemars(with = "String", extend("format" = "partial-time")))]
    pub from: Time,
    /// When they end, in whole minutes; the first time that isn't quiet any more.
    #[cfg_attr(feature = "schemars", schemars(with = "String", extend("format" = "partial-time")))]
    pub to: Time,
}

/// How often each kind of reminder comes back about the same task while it still applies (N2).
/// While a task is on track, nothing reminds about it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct Reminders {
    /// How many days before its deadline a task starts being reminded of: 1 for the day before
    /// and the day itself, 0 for the day only. Counts with the user's own deadline (M2). A
    /// recurring task without a deadline is reminded of before the day of its occurrence. 1 by
    /// default.
    pub due_soon_days: u32,
    /// A deadline coming up. Daily by default.
    pub due_soon: Cadence,
    /// A hard deadline that has passed with the task still open (N4). Missed soft deadlines move
    /// forward instead. In every digest by default.
    pub overdue: Cadence,
    /// A task, or all tasks together, needing close to all of the free time before a deadline
    /// (F5). Every three days by default.
    pub tight: Cadence,
    /// A task, or all tasks together, needing more than the free time. Daily by default.
    pub over: Cadence,
    /// A big task with nothing logged for a while. Weekly by default.
    pub stalled: Cadence,
}

/// How often a reminder comes back.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Cadence {
    /// In every digest.
    EveryDigest,
    /// In the first digest of each day.
    Daily,
    /// Every three days.
    EveryThreeDays,
    /// Once a week.
    Weekly,
    /// Never.
    Never,
}

/// What notifies a member about a shared category and its sub-categories (N5).
#[expect(
    clippy::struct_excessive_bools,
    reason = "each is a choice of its own, as the settings show them"
)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct NotificationChoices {
    /// Nothing at all from the category, not even reminders about the member's own tasks.
    pub muted: bool,
    /// Someone else adds a task. Off by default.
    pub new_task: bool,
    /// Someone else assigns a task to the member. On by default.
    pub assigned: bool,
    /// Someone else completes a task. Off by default.
    pub completed: bool,
    /// Reminders and pacing nudges about tasks up for grabs (F7), and their soft deadlines
    /// moving forward. On by default.
    pub up_for_grabs: bool,
}

/// Response of `GET`, `PUT` and `DELETE /api/v1/categories/{id}/notifications`: what notifies the
/// user about a shared category.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct CategoryNotifications {
    /// The category.
    pub category_id: i64,
    /// The choices that apply in it.
    pub choices: NotificationChoices,
    /// Whether they come from the category the nearest above it with choices of its own, or the
    /// defaults, rather than being set on this one.
    pub inherited: bool,
}

/// Query of `GET /api/v1/me/notifications`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct NotificationFeedQuery {
    /// Only digests older than this one, for the next page.
    pub before: Option<i64>,
}

/// Response of `GET /api/v1/me/notifications`: the user's digests, newest first, 20 at a time.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct NotificationFeed {
    /// How many of all of the user's digests are unread.
    pub unread: u32,
    /// The digests.
    pub digests: Vec<Digest>,
}

/// Body of `POST /api/v1/me/notifications/read`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct MarkRead {
    /// Marks this digest and every older one read; `null` for all of them.
    pub up_to: Option<i64>,
}

/// Response of `POST /api/v1/me/notifications/read`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct UnreadCount {
    /// How many digests are still unread.
    pub unread: u32,
}

/// A digest: what came up since the one before, sent together (N3).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct Digest {
    /// ID of the digest.
    pub id: i64,
    /// When it went out.
    #[cfg_attr(feature = "schemars", schemars(with = "String", extend("format" = "date-time")))]
    pub sent: Timestamp,
    /// Which digest of the day it is.
    pub slot: DigestSlot,
    /// Whether the user has read it.
    pub read: bool,
    /// What it tells about: reminders first, then what other people did, in the order it
    /// happened.
    pub notices: Vec<Notice>,
}

/// The digests of a day.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum DigestSlot {
    /// The morning digest.
    Morning,
    /// The evening digest.
    Evening,
}

/// One thing a digest tells about (N1, N4, N5). It shows the task as it was then.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Notice {
    /// A deadline is coming up, or a recurring task without one is for that day.
    DueSoon {
        /// The task.
        task: NoticeTask,
        /// The day it's due for the user, after their safety margin, or the day of the occurrence.
        #[cfg_attr(feature = "schemars", schemars(with = "String", extend("format" = "date")))]
        due: Date,
    },
    /// A hard deadline has passed with the task still open (N4).
    Overdue {
        /// The task.
        task: NoticeTask,
        /// The day it was due.
        #[cfg_attr(feature = "schemars", schemars(with = "String", extend("format" = "date")))]
        due: Date,
    },
    /// A pacing nudge (F5–F7).
    Pacing {
        /// What needs attention.
        warning: PacingWarning,
        /// The task it is about; `null` for all tasks together.
        task: Option<NoticeTask>,
    },
    /// A soft deadline was missed and moved forward by its window (N4).
    DeadlineMoved {
        /// The task.
        task: NoticeTask,
        /// The day it was due before.
        #[cfg_attr(feature = "schemars", schemars(with = "String", extend("format" = "date")))]
        was_due: Date,
        /// The deadline it has now.
        deadline: Deadline,
    },
    /// Someone assigned a task to the user.
    Assigned {
        /// The task.
        task: NoticeTask,
        /// Who did; `null` when the server did, as when a member left.
        by: Option<Person>,
    },
    /// Someone else added a task to a shared category.
    NewTask {
        /// The task.
        task: NoticeTask,
        /// Who did.
        by: Option<Person>,
    },
    /// Someone else completed a task in a shared category.
    Completed {
        /// The task.
        task: NoticeTask,
        /// Who did.
        by: Option<Person>,
    },
}

/// The task a notice is about, as it was when the notice was made.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct NoticeTask {
    /// ID of the task.
    pub id: i64,
    /// Its title.
    pub title: String,
    /// The category it is in.
    pub category_id: i64,
    /// The category's name.
    pub category: String,
    /// Whether it is up for grabs in a shared category (P11).
    pub up_for_grabs: bool,
}

/// Response of `GET /api/v1/push/key`: the server's public key for browser push (VAPID).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct PushKey {
    /// The key as unpadded URL-safe base64, for `applicationServerKey` in
    /// `PushManager.subscribe()`.
    pub public_key: String,
}

/// Body and response of `PUT /api/v1/me/push-subscription`, and response of `GET`: where the
/// user's digests are pushed to. It is the browser's `PushSubscription` as JSON. A user has one;
/// subscribing in another browser replaces it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct PushSubscription {
    /// The push service's URL for this browser.
    pub endpoint: String,
    /// The browser's keys.
    pub keys: PushKeys,
}

/// The keys of a push subscription, as unpadded URL-safe base64.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct PushKeys {
    /// The browser's public key.
    pub p256dh: String,
    /// The shared authentication secret.
    pub auth: String,
}

/// What a digest's push notification carries, as JSON. The app's service worker shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct PushMessage {
    /// ID of the digest, to open it in the app.
    pub digest_id: i64,
    /// Which digest of the day it is.
    pub slot: DigestSlot,
    /// How many notices it has.
    pub notices: u32,
    /// The titles of the tasks of its first few notices, without repeats.
    pub titles: Vec<String>,
}
