//! Statistics: how the work went over time (R1–R4).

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
/// the period (R1–R4). Only tasks without sub-tasks count, each occurrence of a recurring task
/// on its own; days are the user's (S8).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct Statistics {
    /// What it counts by.
    pub by: StatisticsBy,
    /// The weeks or months, oldest first, through the one today is in.
    pub buckets: Vec<StatisticsBucket>,
}

/// A week or a month of the statistics (R2, R3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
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
}
