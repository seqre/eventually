//! Tasks.

use jiff::Timestamp;
use jiff::civil::Date;
use serde::{Deserialize, Serialize};

use crate::Update;

/// A task.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct Task {
    /// ID of the task.
    pub id: i64,
    /// The title.
    pub title: String,
    /// The category the task belongs to (C1).
    pub category_id: i64,
    /// The deadline, if the task has one (T10).
    pub deadline: Option<Deadline>,
    /// Whether the task is open or how it was closed (K1).
    pub state: TaskState,
    /// When the task was created.
    #[cfg_attr(feature = "schemars", schemars(with = "String", extend("format" = "date-time")))]
    pub created: Timestamp,
    /// When the task was completed or rejected; `null` while it is open.
    #[cfg_attr(
        feature = "schemars",
        schemars(with = "Option<String>", extend("format" = "date-time"))
    )]
    pub closed: Option<Timestamp>,
}

/// A deadline (T10).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Deadline {
    /// A specific date, without a time of day.
    Hard {
        /// The day the task is due.
        #[cfg_attr(feature = "schemars", schemars(with = "String", extend("format" = "date")))]
        date: Date,
    },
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
    /// Won't be done. Unlike a deleted task, a rejected one keeps its history.
    Rejected,
}

/// Request of `POST /api/v1/tasks`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct NewTask {
    /// The title.
    pub title: String,
    /// The category; the user's Inbox when left out (C2).
    #[serde(default)]
    pub category_id: Option<i64>,
    /// The deadline, if any.
    #[serde(default)]
    pub deadline: Option<Deadline>,
}

/// Request of `PATCH /api/v1/tasks/{id}`: edits or moves a task (T17). Fields left out stay as
/// they are.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct UpdateTask {
    /// New title.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// The category to move the task to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub category_id: Option<i64>,
    /// New deadline, or `null` to remove it.
    #[serde(default, skip_serializing_if = "Update::is_keep")]
    #[cfg_attr(feature = "schemars", schemars(with = "Option<Deadline>"))]
    pub deadline: Update<Deadline>,
}

/// Query of `GET /api/v1/categories/{id}/tasks`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct TaskListQuery {
    /// Which tasks to list; open ones when left out (K4).
    #[serde(default)]
    pub state: Option<TaskStateFilter>,
}

/// Which tasks a list includes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum TaskStateFilter {
    /// Open tasks.
    Open,
    /// Completed and rejected tasks.
    Closed,
    /// All tasks.
    All,
}
