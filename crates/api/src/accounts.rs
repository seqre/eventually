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

/// Response of `GET /api/v1/session/auto`: who a browser is logged in as without the login screen
/// (S9), when the server is set up that way.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct AutoLogin {
    /// The name others see of the user browsers log in as.
    pub display_name: String,
    /// Whether someone logged out in this browser, so it shows the login screen until they choose
    /// to go on as this user again.
    pub logged_out: bool,
}

/// A user account, as its owner and the admin see it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct User {
    /// ID of the user.
    pub id: i64,
    /// The username, used to log in.
    pub username: String,
    /// The name other users see, such as "Anna".
    pub display_name: String,
    /// IANA time zone the user's days follow, such as `Europe/Warsaw` (S8).
    pub time_zone: String,
    /// The hour the user's day ends at, from 0 for midnight to 6 (S8). What happens after
    /// midnight but before it counts for the day before: today, the time logged on a day and
    /// the day a task was closed all follow it.
    pub day_end: u8,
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
    /// The name other users see; the username when not given.
    #[serde(default)]
    pub display_name: Option<String>,
    /// IANA time zone of the user; `UTC` when not given.
    #[serde(default)]
    pub time_zone: Option<String>,
}

/// Request of `PATCH /api/v1/me`: changes the user's own settings. Fields left out stay as they are.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct UpdateProfile {
    /// New name other users see.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display_name: Option<String>,
    /// New IANA time zone, such as `Europe/Warsaw`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub time_zone: Option<String>,
    /// The new hour the day ends at, from 0 for midnight to 6.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub day_end: Option<u8>,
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

/// Someone the user shares a category with, or the user themselves: `GET /api/v1/people`, for
/// showing who tasks are assigned to (S6).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct Person {
    /// ID of the user.
    pub id: i64,
    /// Their username, as `@username` in quick-add.
    pub username: String,
    /// The name others see.
    pub display_name: String,
}

/// An account as the admin manages it (S2): `GET /api/v1/users`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct Account {
    /// ID of the user.
    pub id: i64,
    /// The username, used to log in.
    pub username: String,
    /// The name other users see.
    pub display_name: String,
    /// Whether the user is an admin.
    pub is_admin: bool,
    /// Whether the user can log in; a deactivated account keeps its data.
    pub active: bool,
}

/// Request of `PATCH /api/v1/users/{id}`: the admin makes a user an admin or not, or deactivates
/// or reactivates their account. Fields left out stay as they are. There is always at least one
/// active admin.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct UpdateAccount {
    /// Makes the user an admin, or not.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub is_admin: Option<bool>,
    /// Deactivates the account (`false`): the user can't log in, and their sessions and API tokens
    /// stop working until it is reactivated (`true`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active: Option<bool>,
}

/// Request of `POST /api/v1/invitations`: the admin invites someone (S2).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct NewInvitation {
    /// Who the invitation is for, such as "Anna", to tell invitations apart.
    #[serde(default)]
    pub note: Option<String>,
}

/// An invitation to set up an account (S2). It can be used once, within 7 days.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct Invitation {
    /// ID of the invitation.
    pub id: i64,
    /// Who it is for, as the admin noted.
    pub note: Option<String>,
    /// When it was created.
    #[cfg_attr(feature = "schemars", schemars(with = "String", extend("format" = "date-time")))]
    pub created: Timestamp,
    /// When it stops working.
    #[cfg_attr(feature = "schemars", schemars(with = "String", extend("format" = "date-time")))]
    pub expires: Timestamp,
    /// Whether it is still waiting, was used or ran out.
    pub state: LinkState,
    /// The account set up with it, once used.
    pub user_id: Option<i64>,
}

/// Whether a one-time link still works.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum LinkState {
    /// It can still be used.
    Pending,
    /// It was used.
    Used,
    /// It ran out unused.
    Expired,
}

/// Response of `POST /api/v1/invitations`: the invitation and its secret.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct CreatedInvitation {
    /// The new invitation.
    pub invitation: Invitation,
    /// The secret of the link `/join/<token>` the admin sends to the person. It is shown only
    /// once: the server stores just its hash.
    pub token: String,
}

/// Response of `GET /api/v1/join/{token}`: the invitation still works.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct InvitationCheck {
    /// When it stops working.
    #[cfg_attr(feature = "schemars", schemars(with = "String", extend("format" = "date-time")))]
    pub expires: Timestamp,
}

/// Request of `POST /api/v1/join/{token}`: sets up an account with an invitation, and logs in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct Join {
    /// The username, used to log in.
    pub username: String,
    /// The name other users see; the username when not given.
    #[serde(default)]
    pub display_name: Option<String>,
    /// The password.
    pub password: String,
    /// IANA time zone of the user; `UTC` when not given.
    #[serde(default)]
    pub time_zone: Option<String>,
}

/// Response of `POST /api/v1/users/{id}/password-reset`: a one-time link that lets the user set
/// a new password, within 7 days.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct CreatedPasswordReset {
    /// The user whose password it resets.
    pub user_id: i64,
    /// When it stops working.
    #[cfg_attr(feature = "schemars", schemars(with = "String", extend("format" = "date-time")))]
    pub expires: Timestamp,
    /// The secret of the link `/reset-password/<token>` the admin sends to the user. It is shown
    /// only once.
    pub token: String,
}

/// Response of `GET /api/v1/password-reset/{token}`: the link still works.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct PasswordResetCheck {
    /// The username whose password it resets.
    pub username: String,
    /// When it stops working.
    #[cfg_attr(feature = "schemars", schemars(with = "String", extend("format" = "date-time")))]
    pub expires: Timestamp,
}

/// Request of `POST /api/v1/password-reset/{token}`: sets a new password, logs out the user's
/// other sessions, and logs in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct NewPassword {
    /// The new password.
    pub password: String,
}
