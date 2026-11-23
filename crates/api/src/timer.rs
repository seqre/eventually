//! The timer for the work on a task (T5): one per user, started on a task, paused and resumed,
//! and logged as a check-in when it stops.

use jiff::Timestamp;
use serde::{Deserialize, Serialize};

/// The user's timer, as `GET /api/v1/me/timer` returns it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct Timer {
    /// The task it measures the work on.
    pub task_id: i64,
    /// That task's title.
    pub task_title: String,
    /// Whether that task is still open. Completing it pauses the timer, which can then only be
    /// logged or discarded.
    pub task_open: bool,
    /// When it was started. The work counts on the day this falls on, in the user's days.
    #[cfg_attr(feature = "schemars", schemars(with = "String", extend("format" = "date-time")))]
    pub started: Timestamp,
    /// Whether it is running; `false` while it is paused.
    pub running: bool,
    /// The seconds it has measured, its pauses left out, at the moment of the response. While it
    /// runs, a client adds the time since then.
    pub elapsed_seconds: i64,
}

/// Request of `PUT /api/v1/me/timer`: start the timer on a task.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct StartTimer {
    /// The open task without sub-tasks to measure the work on.
    pub task_id: i64,
}

/// Request of `PATCH /api/v1/me/timer`: pause or resume it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct UpdateTimer {
    /// `false` pauses it, keeping what it measured; `true` resumes it.
    pub running: bool,
}
