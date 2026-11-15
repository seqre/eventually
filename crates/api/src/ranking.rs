//! Free time, ranking and the lists across categories: Next up, Whenever and Quick wins (F1, F2,
//! P1–P13).

use jiff::Timestamp;
use jiff::civil::Date;
use serde::{Deserialize, Serialize};

/// Body of `GET` and `PUT /api/v1/me/free-time`: about how much time a day the user has for
/// tasks (F1, F2).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct FreeTime {
    /// The usual free time in a week; `null` while the user hasn't set it. Without it, deadline
    /// pressure compares remaining effort with the calendar days left (P3).
    pub week: Option<Week>,
    /// Dates with other free time than usual, earliest first. They can't overlap, and need
    /// `week` to be set.
    #[serde(default)]
    pub overrides: Vec<FreeTimeOverride>,
}

/// The usual free time in a week, in hours per day (F1).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Week {
    /// The same every day.
    EveryDay {
        /// Hours on each day.
        hours: f64,
    },
    /// One amount on weekdays, Monday to Friday, and another on Saturday and Sunday.
    WeekdaysAndWeekend {
        /// Hours on each weekday.
        weekdays: f64,
        /// Hours on each weekend day.
        weekend: f64,
    },
    /// Set for each day of the week.
    PerWeekday {
        /// Hours on Mondays.
        monday: f64,
        /// Hours on Tuesdays.
        tuesday: f64,
        /// Hours on Wednesdays.
        wednesday: f64,
        /// Hours on Thursdays.
        thursday: f64,
        /// Hours on Fridays.
        friday: f64,
        /// Hours on Saturdays.
        saturday: f64,
        /// Hours on Sundays.
        sunday: f64,
    },
}

/// Free time for specific dates instead of the usual, such as a vacation or a busy day (F2).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct FreeTimeOverride {
    /// The first day.
    #[cfg_attr(feature = "schemars", schemars(with = "String", extend("format" = "date")))]
    pub first: Date,
    /// The last day, included; the same as `first` for a single day.
    #[cfg_attr(feature = "schemars", schemars(with = "String", extend("format" = "date")))]
    pub last: Date,
    /// Hours on each of these days; 0 for none.
    pub hours: f64,
}

/// Body of `GET` and `PUT /api/v1/ranking-weights`: the named weights every ranking on the
/// server uses (P4, P5). Only the admin can change them (S2).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct RankingWeights {
    /// How much deadline pressure counts.
    pub deadline_pressure: f64,
    /// How many times more a hard deadline's pressure counts than a soft one's (P2).
    pub hard_deadline: f64,
    /// How much each task a task unblocks counts.
    pub unblocking: f64,
}

/// Query of `GET /api/v1/next-up`, `/whenever` and `/quick-wins` (P13).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct RankedListQuery {
    /// Only tasks whose remaining effort fits in this many hours, such as `0.25` for "I have 15
    /// minutes". Unestimated tasks are left out.
    #[serde(default)]
    pub available: Option<f64>,
    /// Only tasks in this category and its sub-categories.
    #[serde(default)]
    pub category_id: Option<i64>,
    /// Whether to list the tasks whose start date is still to come as well, ranked among the
    /// others (T8), as the table and Gantt chart show them (V1, V3).
    #[serde(default)]
    pub upcoming: bool,
    /// Next up only: whether to keep the tasks due later, whose own date (`effective_due`) is
    /// more than two months away, which it leaves out otherwise (P7). A task stays when one of
    /// its open sub-tasks is due sooner.
    #[serde(default)]
    pub later: bool,
}

/// Why a task is where it is in a list (P6).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Why {
    /// Ranked by deadline pressure and the tasks it unblocks (P1–P3, P7). A task with sub-tasks
    /// ranks by its own deadline or by its most pressing open sub-task's, whichever ranks it
    /// higher (T6).
    Deadline {
        /// How urgent it is.
        urgency: Urgency,
        /// Whether the deadline is hard, which weighs its pressure more (P2).
        hard: bool,
        /// How many tasks it unblocks.
        unblocks: u32,
        /// What tasks of the same urgency kind are sorted by, higher first: the weighted
        /// pressure and tasks unblocked.
        score: f64,
        /// The open sub-task, at any depth, whose deadline this is, when the task ranks by a
        /// sub-task's deadline rather than its own; `null` when it ranks by its own.
        sub_task_id: Option<i64>,
    },
    /// In its category's order, or a sub-task in its parent's (O1, P8).
    Ordered {
        /// Its rank in that order.
        rank: u32,
        /// How many tasks it unblocks.
        unblocks: u32,
    },
    /// In its category's Unranked section, or its parent's, after every ordered task (O4, P8).
    Unranked {
        /// When it went into Unranked; the longest waiting go first.
        #[cfg_attr(feature = "schemars", schemars(with = "String", extend("format" = "date-time")))]
        since: Timestamp,
        /// How many tasks it unblocks.
        unblocks: u32,
    },
}

/// How urgent a task with a deadline is (P1). Overdue tasks rank first, then those without free
/// time left, then the others by score, and unestimated ones last.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Urgency {
    /// The deadline has passed.
    Overdue {
        /// Days since the due date.
        days: u32,
    },
    /// There's effort left but no free time before the deadline.
    NoFreeTime {
        /// The remaining effort in hours.
        remaining: f64,
        /// Days from today, or the start date if it's later, through the due date.
        days_left: u32,
    },
    /// The share of the time left that the remaining effort needs.
    Pressure {
        /// The remaining effort in hours.
        remaining: f64,
        /// Days from today, or the start date if it's later, through the due date.
        days_left: u32,
        /// The free hours in those days; `null` when calendar days are counted instead, in a
        /// shared category or while the user hasn't set their free time (P3).
        free: Option<f64>,
        /// The remaining effort divided by the free hours, such as 2.5 for needing two and a
        /// half times the free time; counting calendar days, the hours a day it needs.
        pressure: f64,
    },
    /// The task has no estimate, so it ranks after the estimated ones, by its due date.
    Unestimated {
        /// Days from today, or the start date if it's later, through the due date.
        days_left: u32,
    },
}
