//! Request and response types of the eventually API (`/api/v1`).
//!
//! The server and the web app both use these types, so the web app talks to the server only
//! through the same public API every client uses.

mod accounts;
mod categories;
mod history;
mod notifications;
mod pacing;
mod problem;
mod ranking;
mod recurrence;
mod statistics;
mod tasks;
mod timer;
mod update;
mod webhooks;

use jiff::civil::Date;
use serde::{Deserialize, Serialize};

pub use crate::accounts::{
    Account, AutoLogin, CreatedInvitation, CreatedPasswordReset, CreatedToken, Invitation,
    InvitationCheck, Join, LinkState, LoginRequest, NewInvitation, NewPassword, NewToken, NewUser,
    PasswordResetCheck, Person, Token, UpdateAccount, UpdateProfile, User,
};
pub use crate::categories::{
    Category, DeleteCategoryQuery, ExistingTasks, Handover, Member, NewCategory, NewMember, Role,
    TaskDisposal, UpdateCategory,
};
pub use crate::history::{
    FieldChange, HistoryEntry, HistoryFilter, HistoryPage, HistoryQuery, SearchQuery, SearchResults,
};
pub use crate::notifications::{
    Cadence, CategoryNotifications, Digest, DigestSlot, MAX_DEVICE_NAME_LENGTH, MarkRead,
    NewPushDevice, Notice, NoticeTask, NotificationChoices, NotificationFeed,
    NotificationFeedQuery, NotificationSettings, PushDevice, PushKey, PushKeys, PushMessage,
    QuietHours, Reminders, TestPush, UnreadCount, UpdatePushDevice, guess_device_name,
};
pub use crate::pacing::{
    Margin, MarginCategory, MarginRange, Pacing, PacingDay, PacingDays, PacingDaysQuery,
    PacingLimits, PacingStatus, PacingSummary, PacingWarning, PlannedTask, Stretch,
};
pub use crate::problem::Problem;
pub use crate::ranking::{
    FreeTime, FreeTimeOverride, RankedListQuery, RankingWeights, Urgency, Week, Why,
};
pub use crate::recurrence::{
    NewRecurrence, Nth, Recurrence, RecurrenceUnit, Schedule, ScheduleDates, SchedulePreview,
    Weekday,
};
pub use crate::statistics::{
    AgeBand, Statistics, StatisticsAge, StatisticsAgeBand, StatisticsBucket, StatisticsBy,
    StatisticsCategory, StatisticsEstimates, StatisticsPeriod, StatisticsQuery, StatisticsRatios,
    StatisticsSpread, StatisticsWeekday, StatisticsWhose,
};
pub use crate::tasks::{
    CheckIn, ClosedOn, Deadline, NewCheckIn, NewTask, Place, QuickAdd, Section, SoftWindow,
    SubTaskListQuery, SubTasksQuery, Task, TaskListQuery, TaskState, TaskStateFilter, UpdateTask,
};
pub use crate::timer::{StartTimer, Timer, UpdateTimer};
pub use crate::update::Update;
pub use crate::webhooks::{
    CreatedWebhook, DeliveryState, MAX_WEBHOOK_NAME_LENGTH, MAX_WEBHOOK_URL_LENGTH, NewWebhook,
    UpdateWebhook, Webhook, WebhookChange, WebhookDelivery, WebhookEvent, WebhookScope,
    WebhookSecret,
};

/// Response of `GET /api/v1/health`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct HealthResponse {
    /// Always `"ok"` when the server can answer.
    pub status: String,
}

/// Query of `GET /api/v1/hello`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct HelloQuery {
    /// IANA time zone the date is computed in, such as `Europe/Warsaw`.
    pub tz: String,
}

/// Response of `GET /api/v1/hello`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct HelloResponse {
    /// A greeting.
    pub message: String,
    /// Today's date in the requested time zone.
    #[cfg_attr(feature = "schemars", schemars(with = "String", extend("format" = "date")))]
    pub today: Date,
}
