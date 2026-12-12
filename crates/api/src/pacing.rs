//! Pacing and the personal safety margin (F4, F5, M1–M8).

use jiff::civil::Date;
use serde::{Deserialize, Serialize};

/// Body of `GET` and `PUT /api/v1/me/margin`: the user's safety margin (M1–M6). There is none by
/// default (M3). It counts only in the user's own rankings and pacing (M7).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct Margin {
    /// Ranges of remaining effort, each from its `from` up to the next one's, and the share of
    /// the remaining effort kept free before the deadline (M2). Below the first range there is
    /// no margin. Sorted by `from` in the response.
    #[serde(default)]
    pub ranges: Vec<MarginRange>,
    /// Whether the margin applies to soft deadlines too; off unless turned on (M6).
    #[serde(default)]
    pub soft_deadlines: bool,
    /// Whether the margin applies to recurring tasks and their sub-tasks too; off unless turned
    /// on (M6).
    #[serde(default)]
    pub recurring: bool,
    /// The categories the margin is turned off or back on for. Every other category takes its
    /// parent's, and a top-level category without one has it on (M4, M5).
    #[serde(default)]
    pub categories: Vec<MarginCategory>,
}

/// A range of a margin table (M2).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct MarginRange {
    /// The least remaining effort the range is for, in hours.
    pub from: f64,
    /// The percentage of the remaining effort, from 0 for no margin to 100. It is turned into
    /// days by counting back from the deadline through the user's free time for each day until
    /// it is covered, rounded to the nearest day.
    pub percent: u32,
}

/// The margin turned off or back on for a category and its sub-categories (M5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct MarginCategory {
    /// The category.
    pub category_id: i64,
    /// Whether the margin applies in it.
    pub applies: bool,
}

/// The user's limits for pacing nudges (F5), part of their profile.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct PacingLimits {
    /// The percentage of the free time from which the hours needed count as tight: 80 unless
    /// the user changed it, from 1 to 100.
    pub tight_percent: u32,
    /// The least remaining effort, in hours, that makes a task big enough to count as stalled: 8
    /// unless the user changed it.
    pub stalled_effort: f64,
    /// How many days without anything logged make a big task stalled: 7 unless the user
    /// changed it, at least 1.
    pub stalled_days: u32,
    /// The least estimate, in hours, a recurring task needs to get pacing nudges (F6): 4 unless
    /// the user changed it, and when left out. Smaller ones get only reminders that they are due.
    #[serde(default = "default_recurring_effort")]
    pub recurring_effort: f64,
    /// The smallest part, in hours, a plan splits a task into (F9): 0.5 unless the user changed
    /// it, and when left out. 0 for no limit.
    #[serde(default = "default_min_part")]
    pub min_part: f64,
}

fn default_recurring_effort() -> f64 {
    4.0
}

fn default_min_part() -> f64 {
    0.5
}

/// How a task with a deadline is paced (F4, F8), counting with the reader's effective deadline
/// and the free time their earlier deadlines leave for it.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct Pacing {
    /// The remaining effort in hours, its sub-tasks' included.
    pub remaining: f64,
    /// Days from today, or the start date if it's later, through the effective deadline; 0 once
    /// it has passed.
    pub days_left: u32,
    /// The days of those the plan puts it on (F8, F9), at least 1.
    pub work_days: u32,
    /// The hours a day it needs: the remaining effort over `work_days`.
    pub needed_per_day: f64,
    /// The free hours earlier deadlines leave for it in those days; `null` while the user hasn't
    /// set their free time.
    pub free: Option<f64>,
    /// The free hours earlier deadlines take in those days; `null` without free time.
    pub free_taken: Option<f64>,
    /// The days of those with any free time left for it, at least 1.
    pub free_days: u32,
    /// The free hours a day left for it, on average over `free_days`; `null` without free time.
    pub free_per_day: Option<f64>,
    /// How the remaining effort compares with the free time left for it; `null` without free
    /// time.
    pub status: Option<PacingStatus>,
    /// Days since anything was logged on the task or its sub-tasks, or since it was created.
    pub idle_days: u32,
    /// Whether the task is big and hasn't moved for longer than the user's limits allow (F5).
    /// Only tasks that have started can be stalled.
    pub stalled: bool,
}

/// How the hours needed compare with the free time (F5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum PacingStatus {
    /// Below the user's tight limit.
    OnTrack,
    /// At or above the tight limit, but below all of the free time.
    Tight,
    /// All of the free time or more, or the deadline has passed with effort left.
    Over,
}

/// Response of `GET /api/v1/me/pacing`: how all of the user's tasks with a deadline are paced
/// together, and what needs their attention (F4, F5).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct PacingSummary {
    /// The stretch from today through an upcoming deadline that needs the largest share of the
    /// free time in it, counting everything due by then; `null` when no open task with an
    /// estimate has a deadline. Without free time, the one that needs the most hours a day.
    pub tightest: Option<Stretch>,
    /// How many open tasks with a deadline have no estimate, which pacing can't count.
    pub unestimated: u32,
    /// The nudges, most pressing first: all tasks together, then single tasks over and tight
    /// in the order of Next up, then stalled ones (F5).
    pub warnings: Vec<PacingWarning>,
    /// Today and the 13 days after it, each with its free time, the time logged on it and the
    /// hours of each task that
    /// fall on it: every task's remaining effort spread over the days from today, or its start
    /// date, through its effective deadline. The earliest deadlines get the free time first (F8),
    /// and later tasks spread over what is left, in parts no smaller than the user's smallest
    /// (F9). What doesn't fit goes on top, so a day can hold more than its free time.
    pub days: Vec<PacingDay>,
}

/// Query of `GET /api/v1/me/pacing/days`: the days to send, both included.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct PacingDaysQuery {
    /// The first day.
    #[cfg_attr(feature = "schemars", schemars(with = "String", extend("format" = "date")))]
    pub from: Date,
    /// The last day.
    #[cfg_attr(feature = "schemars", schemars(with = "String", extend("format" = "date")))]
    pub to: Date,
}

/// Response of `GET /api/v1/me/pacing/days`: the user's days in a range, past ones with what they
/// logged and coming ones with what the plan puts on them (F4, F10).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct PacingDays {
    /// The days asked for that have anything to show, between `earliest` and `latest`.
    pub days: Vec<PacingDay>,
    /// The first day there is: the first with time logged, or today.
    #[cfg_attr(feature = "schemars", schemars(with = "String", extend("format" = "date")))]
    pub earliest: Date,
    /// The last day there is: the last anything is planned on, at least 13 days from today.
    #[cfg_attr(feature = "schemars", schemars(with = "String", extend("format" = "date")))]
    pub latest: Date,
}

/// A day of the user's plan, and the time they logged on it (F4, F10).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct PacingDay {
    /// The day.
    #[cfg_attr(feature = "schemars", schemars(with = "String", extend("format" = "date")))]
    pub date: Date,
    /// The free hours on it; `null` while the user hasn't set their free time.
    pub free: Option<f64>,
    /// The hours of all tasks that the plan puts on it; on today, on top of `logged`.
    pub planned: f64,
    /// Of those, the hours that can't wait for a later day: what the free time after it can't
    /// hold before the deadlines, when the days before it went as planned. The rest could be done
    /// later and still be on time. `null` while the user hasn't set their free time.
    #[serde(default)]
    pub must: Option<f64>,
    /// The hours of each task that fall on it, in the order of Next up. A task with sub-tasks
    /// that have deadlines of their own counts here without their effort, which they count
    /// with.
    pub tasks: Vec<PlannedTask>,
    /// The hours the user logged on it, on any task.
    pub logged: f64,
    /// The hours the user logged on each task on it, in the order of Next up where it is there.
    pub logged_tasks: Vec<PlannedTask>,
}

/// The hours of a task on a day.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct PlannedTask {
    /// The task.
    pub task_id: i64,
    /// Its title, to name a task that isn't in Next up, such as one closed since; `null` for a
    /// task in a category the user no longer sees.
    pub title: Option<String>,
    /// Its hours on the day.
    pub hours: f64,
    /// Of those, the hours that can't wait for a later day, as in the day's `must`; 0 for time
    /// logged and while the user hasn't set their free time.
    #[serde(default)]
    pub must: f64,
}

/// A stretch from today through a deadline, with everything due by then (F4).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct Stretch {
    /// Its last day: an upcoming effective deadline, or today when only overdue tasks are due.
    #[cfg_attr(feature = "schemars", schemars(with = "String", extend("format" = "date")))]
    pub until: Date,
    /// The days in it, today included.
    pub days: u32,
    /// The remaining hours of the tasks due by its last day, overdue ones included.
    pub needed: f64,
    /// The hours a day it needs.
    pub needed_per_day: f64,
    /// How many tasks are due by then.
    pub tasks: u32,
    /// The free hours in it; `null` while the user hasn't set their free time.
    pub free: Option<f64>,
    /// The free hours a day in it, on average; `null` without free time.
    pub free_per_day: Option<f64>,
    /// How the hours needed compare with the free time; `null` without free time.
    pub status: Option<PacingStatus>,
}

/// Something pacing nudges the user about (F5). Notifications for them come later (M10).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum PacingWarning {
    /// All tasks together need close to or more than the free time: the summary's tightest
    /// stretch is tight or over.
    Overall {
        /// Tight or over.
        status: PacingStatus,
        /// The stretch's last day.
        #[cfg_attr(feature = "schemars", schemars(with = "String", extend("format" = "date")))]
        until: Date,
    },
    /// A task on its own needs close to or more than the free time before its deadline. A
    /// sub-task is named only when the task it is part of isn't. A task past its deadline isn't
    /// one: it is overdue.
    Task {
        /// The task.
        task_id: i64,
        /// Its title.
        title: String,
        /// How it is paced.
        pacing: Pacing,
    },
    /// A big task that has started has had nothing logged for a while.
    Stalled {
        /// The task.
        task_id: i64,
        /// Its title.
        title: String,
        /// How it is paced.
        pacing: Pacing,
    },
}
