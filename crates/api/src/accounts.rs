//! Users, logging in and API tokens.

use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use crate::PacingLimits;

/// Request of `POST /api/v1/session`: logs in with a username and password.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct LoginRequest {
    /// The username.
    pub username: String,
    /// The password.
    pub password: String,
}

/// A user account, as its owner and the admin see it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct User {
    /// ID of the user.
    pub id: i64,
    /// The username, used to log in.
    pub username: String,
    /// IANA time zone the user's days follow, such as `Europe/Warsaw` (S8).
    pub time_zone: String,
    /// Whether the user is the server admin, who creates the other accounts (S2).
    pub is_admin: bool,
    /// Whether the user has turned on the Quick wins list (P12).
    pub quick_wins: bool,
    /// The longest original estimate a quick win can have, in hours; 0.5 unless the user
    /// changed it (P12).
    pub quick_win_limit: f64,
    /// The user's limits for pacing nudges (F5).
    pub pacing_limits: PacingLimits,
}

/// Request of `POST /api/v1/users`: the admin creates an account (S2).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct NewUser {
    /// The username, used to log in.
    pub username: String,
    /// The initial password.
    pub password: String,
    /// IANA time zone of the user; `UTC` when not given.
    #[serde(default)]
    pub time_zone: Option<String>,
}

/// Request of `PATCH /api/v1/me`: changes the user's own settings. Fields left out stay as they are.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct UpdateProfile {
    /// New IANA time zone, such as `Europe/Warsaw`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub time_zone: Option<String>,
    /// Turns the Quick wins list on or off (P12).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quick_wins: Option<bool>,
    /// New limit for quick wins, in hours.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quick_win_limit: Option<f64>,
    /// New limits for pacing nudges, all three at once (F5).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pacing_limits: Option<PacingLimits>,
}

/// Request of `POST /api/v1/tokens`: creates a personal API token.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct NewToken {
    /// What the token is for, such as "phone" or "backup script".
    pub name: String,
}

/// A personal API token, without its secret.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct Token {
    /// ID of the token.
    pub id: i64,
    /// What the token is for.
    pub name: String,
    /// When the token was created.
    #[cfg_attr(feature = "schemars", schemars(with = "String", extend("format" = "date-time")))]
    pub created: Timestamp,
}

/// Response of `POST /api/v1/tokens`: the new token and its secret.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct CreatedToken {
    /// The new token.
    pub token: Token,
    /// The secret to send as `Authorization: Bearer <secret>`. It is shown only once: the server
    /// stores just its hash.
    pub secret: String,
}
