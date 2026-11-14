//! The history of changes (H1, H2) and full-text search (H3).

use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{Person, Task, TaskStateFilter};

/// One change from the history (H2): who did what and when.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct HistoryEntry {
    /// ID of the change; later changes have greater IDs.
    pub id: i64,
    /// When it was made.
    #[cfg_attr(feature = "schemars", schemars(with = "String", extend("format" = "date-time")))]
    pub at: Timestamp,
    /// ID of the user who made it; `null` for a change the server made itself, such as a soft
    /// deadline moved forward (N4).
    pub actor_id: Option<i64>,
    /// The user who made it; `null` for the server, and for an account deleted since.
    pub actor: Option<Person>,
    /// What happened, such as `task.created`, `task.completed`, `task.rejected`,
    /// `task.updated`, `task.moved`, `category.member_added` or `free_time.updated`.
    pub action: String,
    /// The kind of thing that changed, such as `task`, `category` or `free_time`.
    pub entity: String,
    /// ID of the thing that changed: for a user's settings, the user's.
    pub entity_id: i64,
    /// The task's title or the category's name after the change, or before it when it was
    /// deleted; `null` for settings.
    pub title: Option<String>,
    /// The category the change happened in; `null` for settings, and for a category the reader
    /// can't see.
    pub category_id: Option<i64>,
    /// The fields that changed, in the thing's API representation, such as a task's `title` or
    /// `state`. Empty for something created or deleted. A category the reader can't see, such
    /// as the one a task was moved from, is `null`.
    pub changes: Vec<FieldChange>,
}

/// A field that changed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct FieldChange {
    /// The field's name in the API representation, such as `title`.
    pub field: String,
    /// The value before; `null` when it had none.
    pub before: Value,
    /// The value after; `null` when it was cleared.
    pub after: Value,
}

/// A page of the history, newest first.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct HistoryPage {
    pub entries: Vec<HistoryEntry>,
    /// The `before` that asks for the next, older page; `null` on the last page.
    pub next_before: Option<i64>,
}

/// Query of the history of a category, a task, or the user's settings.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct HistoryQuery {
    /// Only changes older than the one with this ID: the `next_before` of the previous page.
    #[serde(default)]
    pub before: Option<i64>,
    /// How many changes a page has: 1 to 200, 50 when left out.
    #[serde(default)]
    pub limit: Option<u32>,
}

/// Query of `GET /api/v1/history`: everything the user can read, or for an admin everything,
/// narrowed down.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct HistoryFilter {
    /// Only changes older than the one with this ID: the `next_before` of the previous page.
    #[serde(default)]
    pub before: Option<i64>,
    /// How many changes a page has: 1 to 200, 50 when left out.
    #[serde(default)]
    pub limit: Option<u32>,
    /// Only changes in this category and the categories nested in it.
    #[serde(default)]
    pub category: Option<i64>,
    /// Only changes made by this user.
    #[serde(default)]
    pub actor: Option<i64>,
    /// Only these kinds of changes: an action such as `task.completed`, or every action of a
    /// kind of thing, such as `task.*`.
    #[serde(default)]
    pub action: Option<String>,
}

/// Query of `GET /api/v1/search` (H3).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct SearchQuery {
    /// The words to look for in the tasks' titles and descriptions (T17), in any order, each in
    /// either. Accents and case don't matter, and the last word can be the start of one: `dent`
    /// finds "Dentist".
    pub q: String,
    /// Only tasks in this category and the categories nested in it.
    #[serde(default)]
    pub category: Option<i64>,
    /// Which tasks to look through; all of them, closed ones included, when left out.
    #[serde(default)]
    pub state: Option<TaskStateFilter>,
    /// How many tasks a page has: 1 to 200, 50 when left out.
    #[serde(default)]
    pub limit: Option<u32>,
    /// How many tasks to skip, for the next page.
    #[serde(default)]
    pub offset: Option<u32>,
}

/// Response of `GET /api/v1/search`: the tasks found, open ones first, newest first, then closed
/// ones, the most recently closed first.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct SearchResults {
    pub tasks: Vec<Task>,
    /// Whether there are more after these.
    pub more: bool,
}
