//! Tasks.

use jiff::Timestamp;
use jiff::civil::Date;
use serde::{Deserialize, Serialize};

use crate::{NewRecurrence, Pacing, Recurrence, Update, Why};

/// A task.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct Task {
    /// ID of the task.
    pub id: i64,
    /// The title.
    pub title: String,
    /// Notes on the task in Markdown (T17); `null` when it has none.
    pub description: Option<String>,
    /// The category the task belongs to (C1).
    pub category_id: i64,
    /// Who the task is assigned to (S6); `null` for an unassigned task in a shared category, up
    /// for grabs (P11). A task in a private category is always its owner's (P9).
    pub assignee_id: Option<i64>,
    /// The task this one is a sub-task of (T7); `null` for a top-level task.
    pub parent_id: Option<i64>,
    /// The deadline, if the task has one (T9).
    pub deadline: Option<Deadline>,
    /// The day that counts as the deadline: the hard date, or a soft window's last day (T9).
    #[cfg_attr(
        feature = "schemars",
        schemars(with = "Option<String>", extend("format" = "date"))
    )]
    pub due: Option<Date>,
    /// The day that counts as the deadline for the reader, after their safety margin (M2, M7):
    /// the same as `due` when their margin doesn't apply or rounds to 0 days. Never before
    /// today, unless `due` is. It is always sent next to `due` (M8); `null` without a deadline,
    /// and in the history of changes.
    #[cfg_attr(
        feature = "schemars",
        schemars(with = "Option<String>", extend("format" = "date"))
    )]
    pub effective_due: Option<Date>,
    /// The earliest day the task can be worked on (T8).
    #[cfg_attr(
        feature = "schemars",
        schemars(with = "Option<String>", extend("format" = "date"))
    )]
    pub start_date: Option<Date>,
    /// The estimated effort in hours (T1); `null` for an unestimated task (T3). For a task with
    /// sub-tasks, its own estimate or its sub-tasks' total, whichever is greater (T6).
    pub effort: Option<f64>,
    /// The effort still left in hours (T4); `null` for an unestimated task. For a task with
    /// sub-tasks, its open sub-tasks' remaining effort plus the part of its own that their
    /// estimates don't cover yet (T6).
    pub remaining_effort: Option<f64>,
    /// The task's own estimate in hours, as set on it: the same as `effort` for a task without
    /// sub-tasks.
    pub own_effort: Option<f64>,
    /// The time logged through check-ins so far, in hours (T5), including the time logged on
    /// the task's sub-tasks.
    pub time_spent: f64,
    /// How many sub-tasks the task has directly, open or closed. Check-ins and setting the
    /// remaining effort are only for tasks without any (T6).
    pub sub_tasks: u32,
    /// How many of those are open. A task can be completed only when none are (K2).
    pub open_sub_tasks: u32,
    /// Whether the task is open or how it was closed (K1).
    pub state: TaskState,
    /// The section of its category's list the task is in (C4), or of its parent's sub-tasks;
    /// `null` for a closed task. A task with an open sub-task that has a deadline is in the
    /// deadline section even without a deadline of its own.
    pub section: Option<Section>,
    /// The task's place in the ordered section (O1): 1 for the first, and the same for tied
    /// tasks. Sub-tasks are ordered among the sub-tasks of their parent. `null` outside the
    /// ordered section. Tasks that haven't started yet keep their place,
    /// so the ranks in a list can skip a number (T8).
    pub rank: Option<u32>,
    /// Why the task is where it is in the list it came in (P6); `null` outside lists.
    pub why: Option<Why>,
    /// How the task is paced for the reader (F4, F5): for an open task with a deadline of its
    /// own and an estimate; `null` otherwise, and in the history of changes. A recurring task,
    /// or a sub-task of one, is paced only when its estimate is at or above the reader's limit
    /// for recurring tasks (F6).
    pub pacing: Option<Pacing>,
    /// How the task recurs (T12); `null` for a task that doesn't.
    pub recurrence: Option<Recurrence>,
    /// When the task was created.
    #[cfg_attr(feature = "schemars", schemars(with = "String", extend("format" = "date-time")))]
    pub created: Timestamp,
    /// When the task was completed, rejected or skipped; `null` while it is open.
    #[cfg_attr(
        feature = "schemars",
        schemars(with = "Option<String>", extend("format" = "date-time"))
    )]
    pub closed: Option<Timestamp>,
}

/// A deadline (T9).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Deadline {
    /// A specific date, without a time of day.
    Hard {
        /// The day the task is due.
        #[cfg_attr(feature = "schemars", schemars(with = "String", extend("format" = "date")))]
        date: Date,
    },
    /// A self-imposed window (T9).
    Soft {
        /// How long the window is.
        window: SoftWindow,
        /// The window's first day: a Monday for a week, the first of the month for a month.
        #[cfg_attr(feature = "schemars", schemars(with = "String", extend("format" = "date")))]
        start: Date,
    },
}

/// How long a soft deadline's window is. Weeks run from Monday to Sunday, and months are calendar
/// months.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum SoftWindow {
    /// One day.
    Day,
    /// Three days in a row.
    ThreeDays,
    /// A week, Monday to Sunday.
    Week,
    /// A calendar month.
    Month,
}

/// Whether a task is open or how it was closed (K1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum TaskState {
    /// Still to be done.
    Open,
    /// Done.
    Completed,
    /// Won't be done. Unlike a deleted task, a rejected one keeps its history. Rejecting a
    /// recurring task ends the routine.
    Rejected,
    /// An occurrence of a recurring task that was skipped, with its sub-tasks: the next one
    /// comes as if it had been done (T12).
    Skipped,
}

/// The sections of a category's list (C4). A list returns them in this order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Section {
    /// Tasks with a deadline, ranked by deadline pressure for the user reading the list (P3).
    Deadline,
    /// Tasks without a deadline, in their manual order with ties (O1).
    Ordered,
    /// Tasks without a deadline that haven't been placed yet, longest waiting first (O4).
    Unranked,
}

/// Request of `POST /api/v1/tasks/{id}/place`: where to put an open task without a deadline in
/// its category's order (O2), or back in Unranked (O4). A sub-task is placed among its parent's
/// sub-tasks. Another task named here must be in the same order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Place {
    /// First in the order, which also places a task in an empty order.
    First,
    /// Just before another task, and the tasks tied with it.
    Before {
        /// The other task.
        task_id: i64,
    },
    /// Just after another task, and the tasks tied with it.
    After {
        /// The other task.
        task_id: i64,
    },
    /// Tied with another task: about as important, at the same place.
    TieWith {
        /// The other task.
        task_id: i64,
    },
    /// Out of the order, back in Unranked.
    Unranked,
}

/// Request of `POST /api/v1/tasks`, and response of `POST /api/v1/tasks/parse`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct NewTask {
    /// The title.
    pub title: String,
    /// Notes on the task in Markdown (T17); none when left out or blank.
    #[serde(default)]
    pub description: Option<String>,
    /// The category; the user's Inbox when left out (C2), or the parent's category for a
    /// sub-task.
    #[serde(default)]
    pub category_id: Option<i64>,
    /// The open task to make this a sub-task of (T7). A sub-task is in its parent's category.
    #[serde(default)]
    pub parent_id: Option<i64>,
    /// The deadline, if any.
    #[serde(default)]
    pub deadline: Option<Deadline>,
    /// The start date, if any (T8).
    #[serde(default)]
    #[cfg_attr(
        feature = "schemars",
        schemars(with = "Option<String>", extend("format" = "date"))
    )]
    pub start_date: Option<Date>,
    /// The estimated effort in hours; unestimated when left out (T1, T3).
    #[serde(default)]
    pub effort: Option<f64>,
    /// The member to assign the task to, in a shared category (S6); unassigned when left out. A
    /// task in a private category is always its owner's (P9).
    #[serde(default)]
    pub assignee_id: Option<i64>,
    /// How the task recurs (T12); a one-off task when left out.
    #[serde(default)]
    pub recurrence: Option<NewRecurrence>,
}

/// Request of `PATCH /api/v1/tasks/{id}`: edits or moves a task (T16). Fields left out stay as
/// they are.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct UpdateTask {
    /// New title.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// New notes in Markdown (T17), or `null` or a blank text to remove them.
    #[serde(default, skip_serializing_if = "Update::is_keep")]
    #[cfg_attr(feature = "schemars", schemars(with = "Option<String>"))]
    pub description: Update<String>,
    /// The category to move the task to, with its sub-tasks (T16). A sub-task moves only with
    /// its parent, or when it is taken out of it with `parent_id`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub category_id: Option<i64>,
    /// The open task to make this a sub-task of, or `null` to make it a top-level task. Its
    /// sub-tasks come with it into the new parent's category (T7), and it starts in the
    /// Unranked section of its new parent's sub-tasks or of its category.
    #[serde(default, skip_serializing_if = "Update::is_keep")]
    #[cfg_attr(feature = "schemars", schemars(with = "Option<i64>"))]
    pub parent_id: Update<i64>,
    /// New deadline, or `null` to remove it.
    #[serde(default, skip_serializing_if = "Update::is_keep")]
    #[cfg_attr(feature = "schemars", schemars(with = "Option<Deadline>"))]
    pub deadline: Update<Deadline>,
    /// New start date, or `null` to remove it.
    #[serde(default, skip_serializing_if = "Update::is_keep")]
    #[cfg_attr(
        feature = "schemars",
        schemars(with = "Option<String>", extend("format" = "date"))
    )]
    pub start_date: Update<Date>,
    /// New estimate in hours, or `null` to make the task unestimated. A first estimate is all
    /// still to do; a changed one moves the remaining effort by the same amount, down to zero.
    #[serde(default, skip_serializing_if = "Update::is_keep")]
    #[cfg_attr(feature = "schemars", schemars(with = "Option<f64>"))]
    pub effort: Update<f64>,
    /// The effort still left in hours, overriding what it was (T5). Time spent stays as it is.
    /// Applied after `effort`; only for a task with an estimate.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remaining_effort: Option<f64>,
    /// The member to assign the task to, or `null` to unassign it, in a shared category (S6).
    #[serde(default, skip_serializing_if = "Update::is_keep")]
    #[cfg_attr(feature = "schemars", schemars(with = "Option<i64>"))]
    pub assignee_id: Update<i64>,
    /// How the task recurs, or `null` to stop repeating it, which makes it a one-off task
    /// (T12). A task already recurring keeps the day of its occurrence.
    #[serde(default, skip_serializing_if = "Update::is_keep")]
    #[cfg_attr(feature = "schemars", schemars(with = "Option<NewRecurrence>"))]
    pub recurrence: Update<NewRecurrence>,
}

/// Query of `GET /api/v1/categories/{id}/tasks`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct TaskListQuery {
    /// Which tasks to list; open ones when left out (K4).
    #[serde(default)]
    pub state: Option<TaskStateFilter>,
    /// Whether to list the tasks of the category's sub-categories too, merged into the same
    /// sections (C5).
    #[serde(default)]
    pub subtree: bool,
    /// Whether to list the open tasks whose start date is still to come as well, in their
    /// places among the others (T8), as the table and Gantt chart show them (V1, V3).
    #[serde(default)]
    pub upcoming: bool,
}

/// Query of `GET /api/v1/tasks/{id}/sub-tasks`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct SubTaskListQuery {
    /// Which sub-tasks to list; open ones when left out (K4).
    #[serde(default)]
    pub state: Option<TaskStateFilter>,
}

/// Query of `POST /api/v1/tasks/{id}/complete` and `/reject`, and of `DELETE /api/v1/tasks/{id}`.
/// Skipping an occurrence of a recurring task always skips its open sub-tasks with it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct SubTasksQuery {
    /// Whether to close the task's open sub-tasks the same way (K3), or to delete its sub-tasks
    /// with it. Without it, a task with open sub-tasks can't be closed (K2), and one with any
    /// sub-tasks can't be deleted.
    #[serde(default)]
    pub with_sub_tasks: bool,
}

/// Which tasks a list includes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum TaskStateFilter {
    /// Open tasks whose start date has come (T8).
    Open,
    /// Open tasks whose start date is still to come.
    Upcoming,
    /// Completed, rejected and skipped tasks.
    Closed,
    /// All tasks.
    All,
}

/// A "worked on it" check-in (T5).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct CheckIn {
    /// ID of the check-in.
    pub id: i64,
    /// The task worked on.
    pub task_id: i64,
    /// When it was logged.
    #[cfg_attr(feature = "schemars", schemars(with = "String", extend("format" = "date-time")))]
    pub at: Timestamp,
    /// How long was worked in hours; `null` when no duration was given.
    pub duration: Option<f64>,
}

/// Request of `POST /api/v1/tasks/{id}/check-ins`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct NewCheckIn {
    /// How long was worked in hours. It is added to the time spent and taken off the remaining
    /// effort, down to zero. Left out, the check-in only logs that the task was worked on.
    #[serde(default)]
    pub duration: Option<f64>,
    /// The day the work was done, in the user's time zone, today or earlier. Left out, it was
    /// done today.
    #[serde(default)]
    #[cfg_attr(
        feature = "schemars",
        schemars(with = "Option<String>", extend("format" = "date"))
    )]
    pub on: Option<Date>,
    /// Whether it logs what the user's timer on the task measured, which stops the timer. It is
    /// refused when the timer isn't on the task, so the same time isn't logged twice.
    #[serde(default)]
    pub ends_timer: bool,
}

/// Request of `POST /api/v1/tasks/{id}/closed-on`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct ClosedOn {
    /// The day the task was closed, in the user's time zone, today or earlier.
    #[cfg_attr(feature = "schemars", schemars(with = "String", extend("format" = "date")))]
    pub on: Date,
}

/// Request of `POST /api/v1/tasks/parse`: a line of quick-add text (A5).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct QuickAdd {
    /// The text, such as `read chapter 3 #course-x ~2h next week`, `mow @ben #house` or
    /// `vacuum every mon #house ~30min`.
    pub text: String,
    /// The category to use when the text has no `#category`; the Inbox when left out.
    #[serde(default)]
    pub category_id: Option<i64>,
}
