//! Statistics: how the work went over time (R1–R9).

use jiff::civil::Date;
use serde::{Deserialize, Serialize};

/// Query of `GET /api/v1/me/statistics`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct StatisticsQuery {
    /// How far back to go: the last 3 months unless asked.
    #[serde(default)]
    pub period: StatisticsPeriod,
    /// Whether to count by the week or the month: by the week unless asked.
    #[serde(default)]
    pub by: StatisticsBy,
    /// Only the tasks in this category and its sub-categories.
    #[serde(default)]
    pub category_id: Option<i64>,
    /// Whose tasks to count: everyone's the user can see unless asked.
    #[serde(default)]
    pub whose: StatisticsWhose,
}

/// How far back statistics go (R1). Each starts with the whole week or month it falls in.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub enum StatisticsPeriod {
    /// This week and the three before it.
    #[serde(rename = "4w")]
    Weeks4,
    /// This month and the two before it.
    #[default]
    #[serde(rename = "3m")]
    Months3,
    /// This month and the eleven before it.
    #[serde(rename = "1y")]
    Year,
    /// Back to the first day anything counted happened on.
    #[serde(rename = "all")]
    All,
}

/// What statistics count by (R1).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum StatisticsBy {
    /// Weeks from Monday to Sunday.
    #[default]
    Week,
    /// Calendar months.
    Month,
}

/// Whose tasks statistics count (R1).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum StatisticsWhose {
    /// Every task the user can see, in their own categories and the ones shared with them.
    #[default]
    Everyone,
    /// The user's, as in Next up: every task of their private categories, and those assigned to
    /// them in shared ones (P9).
    Mine,
}

/// Response of `GET /api/v1/me/statistics`: what happened to the tasks in each week or month of
/// the period, how the tasks of each category stand, how long the open tasks have waited, and
/// on which days of the week work was done (R1–R9). Only tasks without sub-tasks count, each
/// occurrence of a recurring task on its own; days are the user's (S8).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct Statistics {
    /// What it counts by.
    pub by: StatisticsBy,
    /// The weeks or months, oldest first, through the one today is in.
    pub buckets: Vec<StatisticsBucket>,
    /// Each category counted, in no particular order, with the categories inside it added in
    /// (R6).
    pub categories: Vec<StatisticsCategory>,
    /// How long the open tasks have waited by today (R7).
    pub age: StatisticsAge,
    /// The days of the week, Monday first, over the period (R9).
    pub weekdays: Vec<StatisticsWeekday>,
}

/// A week or a month of the statistics (R2, R3, R5, R7, R8).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct StatisticsBucket {
    /// Its first day: a Monday or the first of a month.
    #[cfg_attr(feature = "schemars", schemars(with = "String", extend("format" = "date")))]
    pub first: Date,
    /// Its last day: a Sunday or the last of a month, or today for the one still going.
    #[cfg_attr(feature = "schemars", schemars(with = "String", extend("format" = "date")))]
    pub last: Date,
    /// The tasks created in it.
    pub created: u32,
    /// The tasks completed in it.
    pub completed: u32,
    /// The tasks rejected in it.
    pub rejected: u32,
    /// The occurrences of recurring tasks skipped in it.
    pub skipped: u32,
    /// The tasks open at its end, however long ago they were created.
    pub open: u32,
    /// The tasks with a deadline completed in it on or before their deadline's day (R8).
    pub on_time: u32,
    /// The tasks with a deadline completed in it after their deadline's day (R8).
    pub late: u32,
    /// How the time logged on the tasks completed in it compares with their estimates (R5).
    pub estimate: StatisticsEstimates,
    /// How many days the tasks completed in it took, from the day they could be worked on
    /// (R7).
    pub lifetime: StatisticsSpread,
}

/// How the time logged on completed tasks compares with their estimates (R5), against the first
/// estimate each was given and against the one it has now. Only tasks with an estimate and
/// some time logged count.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct StatisticsEstimates {
    /// Against the first estimate, as the history of changes keeps it (H1).
    pub first: StatisticsRatios,
    /// Against the estimate the tasks have now.
    pub current: StatisticsRatios,
}

/// The time logged on some tasks against their estimates (R5).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct StatisticsRatios {
    /// The tasks counted.
    pub tasks: u32,
    /// Those that took longer than estimated.
    pub over: u32,
    /// The median of the time logged on each divided by its estimate; `null` without a task.
    pub median: Option<f64>,
}

/// How many days some tasks waited or took (R7).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct StatisticsSpread {
    /// The tasks counted.
    pub tasks: u32,
    /// The median, in days; `null` without a task.
    pub median_days: Option<f64>,
    /// The average, in days; `null` without a task.
    pub average_days: Option<f64>,
}

/// A category's figures, with those of the categories inside it (R6).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct StatisticsCategory {
    pub category_id: i64,
    /// The tasks open now.
    pub open: u32,
    /// The effort left on them, in hours.
    pub hours_left: f64,
    /// The tasks completed in the period.
    pub completed: u32,
    /// How the time logged on those compares with their estimates (R5).
    pub estimate: StatisticsEstimates,
}

/// How long the open tasks have waited by today, from the day they were created or their start
/// date, whichever is later (R7). Tasks that can't be worked on yet don't count.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct StatisticsAge {
    /// Their median and average age.
    pub spread: StatisticsSpread,
    /// How many are in each band of age, the youngest first.
    pub bands: Vec<StatisticsAgeBand>,
}

/// A band of age and the open tasks in it (R7).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct StatisticsAgeBand {
    pub band: AgeBand,
    pub tasks: u32,
}

/// How long an open task has waited (R7).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum AgeBand {
    /// Less than a week.
    UnderAWeek,
    /// One to four weeks.
    UnderFourWeeks,
    /// Four weeks to three months (91 days).
    UnderThreeMonths,
    /// Three to six months (182 days).
    UnderSixMonths,
    /// Six months to a year.
    UnderAYear,
    /// A year or more.
    AYearOrMore,
}

/// A day of the week over the period (R9).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct StatisticsWeekday {
    /// The tasks completed on it.
    pub completed: u32,
    /// The hours logged on it through check-ins (T5): everyone's on the tasks counted, or only
    /// the user's when only their tasks are.
    pub hours_logged: f64,
}
