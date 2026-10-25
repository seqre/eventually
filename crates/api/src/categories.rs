//! Categories (C1–C3).

use serde::{Deserialize, Serialize};

use crate::Update;

/// A category: a list of tasks that can be nested in another category (C3).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct Category {
    /// ID of the category.
    pub id: i64,
    /// The name, such as "University".
    pub name: String,
    /// The category this one is nested in; `null` for a top-level category.
    pub parent_id: Option<i64>,
    /// Whether this is the user's Inbox, which holds tasks created without a category (C2). The
    /// Inbox is always top-level and can't be deleted.
    pub is_inbox: bool,
}

/// Request of `POST /api/v1/categories`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct NewCategory {
    /// The name.
    pub name: String,
    /// The category to nest the new one in; top-level when left out.
    #[serde(default)]
    pub parent_id: Option<i64>,
}

/// Request of `PATCH /api/v1/categories/{id}`: renames or moves a category. Fields left out stay
/// as they are.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct UpdateCategory {
    /// New name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// New parent category, or `null` to make the category top-level.
    #[serde(default, skip_serializing_if = "Update::is_keep")]
    #[cfg_attr(feature = "schemars", schemars(with = "Option<i64>"))]
    pub parent_id: Update<i64>,
}

/// Query of `DELETE /api/v1/categories/{id}`: what happens to the tasks in the category and its
/// sub-categories (K7).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct DeleteCategoryQuery {
    /// Required when there are tasks: delete them, or move them to `move_to`.
    #[serde(default)]
    pub tasks: Option<TaskDisposal>,
    /// The category the tasks move to when `tasks` is `move`, such as the Inbox.
    #[serde(default)]
    pub move_to: Option<i64>,
}

/// What happens to the tasks of a deleted category (K7).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum TaskDisposal {
    /// The tasks are deleted with the category.
    Delete,
    /// The tasks move to another category.
    Move,
}
