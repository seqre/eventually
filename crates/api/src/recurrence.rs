//! Recurring tasks (T12–T15).

use jiff::civil::Date;
use serde::{Deserialize, Serialize};

/// A schedule a task recurs on (T12). A fixed one counts its days, weeks, months or years from
/// the day of the task's occurrence; a relative one (`after`) from the day it was closed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Schedule {
    /// Every `every` days.
    Days {
        /// How many days apart, from 1 to 999.
        every: u32,
    },
    /// Every `every` weeks, on these weekdays.
    Weeks {
        /// How many weeks apart, from 1 to 999.
        every: u32,
        /// The weekdays, at least one; sent Monday first.
        on: Vec<Weekday>,
    },
    /// Every `every` months, on a day of the month. A day the month doesn't have falls on its
    /// last day, so the 31st is the 30th in November.
    MonthDay {
        /// How many months apart, from 1 to 999.
        every: u32,
        /// The day of the month, from 1 to 31.
        day: u8,
    },
    /// Every `every` months, on the first to fourth or the last of a weekday in the month, such
    /// as the first Monday.
    MonthWeekday {
        /// How many months apart, from 1 to 999.
        every: u32,
        /// Which of the month's weekdays.
        nth: Nth,
        /// The weekday.
        weekday: Weekday,
    },
    /// Every `every` years, on a date. The 29th of February is the 28th in other years.
    Years {
        /// How many years apart, from 1 to 999.
        every: u32,
        /// The month, from 1 to 12.
        month: u8,
        /// The day of the month.
        day: u8,
    },
    /// `count` days, weeks or months after the day the last occurrence was closed.
    After {
        /// How many, from 1 to 999.
        count: u32,
        /// Of what.
        unit: RecurrenceUnit,
    },
}

/// A day of the week.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Weekday {
    /// Monday.
    Monday,
    /// Tuesday.
    Tuesday,
    /// Wednesday.
    Wednesday,
    /// Thursday.
    Thursday,
    /// Friday.
    Friday,
    /// Saturday.
    Saturday,
    /// Sunday.
    Sunday,
}

/// Which of a month's weekdays a monthly schedule lands on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Nth {
    /// The first.
    First,
    /// The second.
    Second,
    /// The third.
    Third,
    /// The fourth.
    Fourth,
    /// The last, which is the fourth or the fifth.
    Last,
}

/// What a relative schedule counts in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum RecurrenceUnit {
    /// Days.
    Days,
    /// Weeks.
    Weeks,
    /// Calendar months; from the 31st, a month later is the last day of a shorter month.
    Months,
}

/// How a task recurs, as part of the task (T12–T15). Each occurrence is a task of its own, and
/// only one is open at a time: completing or skipping it makes the next one, as a fresh copy
/// with its sub-tasks and its deadline the same number of days after its occurrence's day
/// (T13). Rejecting or deleting it ends the routine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct Recurrence {
    /// The schedule.
    pub schedule: Schedule,
    /// Whether the next occurrence stays with the same member in a shared category; without
    /// it, the next occurrence is unassigned, up for grabs (T15).
    pub keep_assignee: bool,
    /// The day this occurrence is for. The task's start date is this day too, unless it was
    /// changed, so the task appears in lists on it (T8).
    #[cfg_attr(feature = "schemars", schemars(with = "String", extend("format" = "date")))]
    pub occurrence: Date,
    /// The day the next occurrence would land on if this one were closed today, for the reader
    /// (T14); `null` once it is closed, and in the history of changes.
    #[cfg_attr(
        feature = "schemars",
        schemars(with = "Option<String>", extend("format" = "date"))
    )]
    pub next: Option<Date>,
    /// The occurrence before this one; `null` for the first, or when that one was deleted.
    pub previous_id: Option<i64>,
    /// The occurrence that followed this one, in the same category; `null` while it is open,
    /// and after it was rejected, which ended the routine.
    pub next_id: Option<i64>,
}

/// How a task is to recur, in `POST /api/v1/tasks` and `PATCH /api/v1/tasks/{id}` (T12, T15).
/// A task that starts recurring without a start date is for the first scheduled day from today,
/// or, if it is due before that, the last scheduled day by its deadline; when that day is still
/// to come, it becomes the start date.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct NewRecurrence {
    /// The schedule.
    pub schedule: Schedule,
    /// Whether the next occurrence stays with the same member in a shared category (T15).
    #[serde(default)]
    pub keep_assignee: bool,
}

/// Request of `POST /api/v1/schedules/preview`: when a schedule's occurrences would land, to
/// show before it is saved (T12).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct SchedulePreview {
    /// The schedule.
    pub schedule: Schedule,
    /// The day of the current occurrence, for a task that already recurs; left out, the first
    /// occurrence is worked out as for a task that starts recurring today.
    #[serde(default)]
    #[cfg_attr(
        feature = "schemars",
        schemars(with = "Option<String>", extend("format" = "date"))
    )]
    pub occurrence: Option<Date>,
    /// The task's start date, which is the first occurrence's day when given.
    #[serde(default)]
    #[cfg_attr(
        feature = "schemars",
        schemars(with = "Option<String>", extend("format" = "date"))
    )]
    pub start_date: Option<Date>,
    /// The day the task is due, which can move its first occurrence earlier.
    #[serde(default)]
    #[cfg_attr(
        feature = "schemars",
        schemars(with = "Option<String>", extend("format" = "date"))
    )]
    pub due: Option<Date>,
}

/// Response of `POST /api/v1/schedules/preview`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct ScheduleDates {
    /// The day of the current or first occurrence.
    #[cfg_attr(feature = "schemars", schemars(with = "String", extend("format" = "date")))]
    pub occurrence: Date,
    /// The day the next occurrence would land on if the current one were closed today, in the
    /// user's time zone (T14).
    #[cfg_attr(feature = "schemars", schemars(with = "String", extend("format" = "date")))]
    pub next: Date,
    /// The three occurrences after the current one, if each is closed on its own day.
    #[cfg_attr(feature = "schemars", schemars(with = "Vec<String>"))]
    pub upcoming: Vec<Date>,
}
