//! Webhooks (A3): changes sent to another service as they happen.

use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::HistoryEntry;

/// The most characters a webhook's name has.
pub const MAX_WEBHOOK_NAME_LENGTH: usize = 64;

/// The most characters a webhook's URL has.
pub const MAX_WEBHOOK_URL_LENGTH: usize = 2048;

/// Which changes a webhook gets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum WebhookScope {
    /// The changes its owner can read in the history (H2): in the categories they can see, and
    /// to their own settings and account. Anyone can add one for themselves.
    User {
        /// Only changes in this category and the categories nested in it.
        #[serde(default)]
        category_id: Option<i64>,
    },
    /// The changes in a category and the categories nested in it. Set up and managed by the
    /// category's owner, whoever that is at the time.
    Category { category_id: i64 },
    /// Every change on the server. Set up and managed by admins.
    Server {
        /// Only changes in this category and the categories nested in it.
        #[serde(default)]
        category_id: Option<i64>,
        /// Only changes made by this user.
        #[serde(default)]
        user_id: Option<i64>,
    },
}

/// A webhook: `GET /api/v1/webhooks`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct Webhook {
    pub id: i64,
    /// What the webhook is for.
    pub name: String,
    /// Where the changes are sent, as a `POST` of a [`WebhookEvent`].
    pub url: String,
    pub scope: WebhookScope,
    /// Only these kinds of changes: actions such as `task.completed`, or every action of a kind
    /// of thing, such as `task.*`. Empty for every change.
    pub actions: Vec<String>,
    /// Whether changes are sent; changes made while a webhook is paused aren't sent later.
    pub active: bool,
    /// ID of the user who set it up.
    pub created_by: i64,
    #[cfg_attr(feature = "schemars", schemars(with = "String", extend("format" = "date-time")))]
    pub created: Timestamp,
    /// The latest delivery, if there has been one.
    pub last_delivery: Option<WebhookDelivery>,
}

/// Body of `POST /api/v1/webhooks`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct NewWebhook {
    /// 1 to 64 characters.
    pub name: String,
    /// An `http://` or `https://` URL, of any host, local network ones included.
    pub url: String,
    pub scope: WebhookScope,
    /// Only these kinds of changes; every change when left out.
    #[serde(default)]
    pub actions: Vec<String>,
}

/// Body of `PATCH /api/v1/webhooks/{id}`: the fields to change.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct UpdateWebhook {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    /// Only these kinds of changes; empty for every change.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub actions: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active: Option<bool>,
}

/// Response of `POST /api/v1/webhooks`: the new webhook and its signing secret.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct CreatedWebhook {
    pub webhook: Webhook,
    /// The secret each delivery is signed with, `whsec_` and base64, as Standard Webhooks
    /// libraries take it. It is shown only once, and again only by making a new one.
    pub secret: String,
}

/// Response of `POST /api/v1/webhooks/{id}/secret`: the webhook's new signing secret, which
/// replaces the old one at once.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct WebhookSecret {
    pub secret: String,
}

/// Where a delivery stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum DeliveryState {
    /// Not tried yet.
    Pending,
    /// The receiver answered with a 2xx status.
    Delivered,
    /// The last try failed; it is tried again later.
    Retrying,
    /// Every try failed, over about two days; it isn't tried again.
    Failed,
}

/// One change sent to a webhook, or a test: `GET /api/v1/webhooks/{id}/deliveries`, newest first.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct WebhookDelivery {
    /// ID of the delivery, also its `webhook-id` header; the same on each try.
    pub id: i64,
    /// The change sent, as the `id` of its history entry; `null` for a test.
    pub event_id: Option<i64>,
    /// The `type` of the [`WebhookEvent`] sent, such as `task.created` or `webhook.test`.
    pub action: String,
    pub state: DeliveryState,
    /// How many times it was tried.
    pub attempts: u32,
    /// The status the receiver answered the last try with; `null` when it didn't answer.
    pub status_code: Option<u16>,
    /// Why the last try failed.
    pub error: Option<String>,
    /// When the change was queued to be sent.
    #[cfg_attr(feature = "schemars", schemars(with = "String", extend("format" = "date-time")))]
    pub created: Timestamp,
    /// When it was last tried.
    #[cfg_attr(
        feature = "schemars",
        schemars(with = "Option<String>", extend("format" = "date-time"))
    )]
    pub last_attempt: Option<Timestamp>,
}

/// What a webhook receives: the body of each `POST`, signed as Standard Webhooks sign it. The
/// `webhook-id` header has the delivery's ID, `webhook-timestamp` the time of the try in Unix
/// seconds, and `webhook-signature` is `v1,` and the base64 HMAC-SHA256 of
/// `{webhook-id}.{webhook-timestamp}.{body}`, keyed with the secret's bytes after `whsec_`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct WebhookEvent {
    /// What happened, as the change's `action`, or `webhook.test` for a test.
    #[serde(rename = "type")]
    pub kind: String,
    /// When it happened.
    #[cfg_attr(feature = "schemars", schemars(with = "String", extend("format" = "date-time")))]
    pub timestamp: Timestamp,
    pub webhook_id: i64,
    /// The change; `null` for a test.
    pub data: Option<WebhookChange>,
}

/// A change as a webhook receives it: its history entry, and the thing before and after.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct WebhookChange {
    pub entry: HistoryEntry,
    /// The thing before the change, in its API representation, such as a `Task`; `null` when it
    /// was created.
    pub before: Option<Value>,
    /// The thing after the change; `null` when it was deleted.
    pub after: Option<Value>,
}
