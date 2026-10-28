//! Categories (C1–C3) and sharing them (S3–S5, S7).

use jiff::Timestamp;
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
    /// The category this one is nested in; `null` for a top-level category, and for a shared
    /// category whose parent the reader can't see (S4).
    pub parent_id: Option<i64>,
    /// Whether this is the user's Inbox, which holds tasks created without a category (C2). The
    /// Inbox is always top-level and can't be deleted.
    pub is_inbox: bool,
    /// The owner of the category (S5).
    pub owner_id: i64,
    /// Whether the category is shared, on its own or through a category it is in (S4).
    pub shared: bool,
    /// The reader's role in the category (S5).
    pub role: Role,
}

/// A member's role in a shared category (S5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Role {
    /// Manages the members and the category itself, and works with its tasks.
    Owner,
    /// Works with the tasks: creates, edits, orders, assigns, claims, closes and deletes them.
    Editor,
}

/// A member of a shared category (S4, S5), from `GET /api/v1/categories/{id}/members`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct Member {
    /// ID of the user.
    pub user_id: i64,
    /// Their username.
    pub username: String,
    /// The name others see.
    pub display_name: String,
    /// Their role.
    pub role: Role,
    /// The category they were added to: this one, or a category it is in, whose whole subtree
    /// they share (S4). The owner's is the top category they own of the shared ones.
    pub shared_on: i64,
    /// When they became a member.
    #[cfg_attr(feature = "schemars", schemars(with = "String", extend("format" = "date-time")))]
    pub joined: Timestamp,
}

/// Request of `POST /api/v1/categories/{id}/members`: the owner shares the category, with its
/// subtree, with another user (S4).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct NewMember {
    /// The username of the user to add.
    pub username: String,
    /// What happens to the open tasks already in the category and its subtree, when this first
    /// member shares it: required then, ignored after (S6).
    #[serde(default)]
    pub existing_tasks: Option<ExistingTasks>,
}

/// Who the open tasks of a category are for once it is shared.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum ExistingTasks {
    /// They stay assigned to the owner.
    Owner,
    /// They become unassigned, up for grabs (P11).
    Unassigned,
}

/// Request of `POST /api/v1/categories/{id}/owner`: the owner hands the category over to another
/// member and becomes an editor (S5).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct Handover {
    /// The member who becomes the owner.
    pub user_id: i64,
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
