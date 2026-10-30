//! Webhooks (A3, docs/STACK.md 2.3, 2.8): the changes sent to other services as they happen.
//!
//! Every change wakes the follower, which goes through the events after its cursor and queues a
//! delivery for each webhook that gets the change, moving the cursor in the same transaction, so
//! no change is skipped or sent twice. A webhook gets what its scope's reader can read in the
//! history (H2), as they read it. Each delivery is a queued job: it is signed as Standard Webhooks
//! sign it, and retried with backoff for about two days.

use std::collections::HashMap;
use std::time::Duration;

use async_trait::async_trait;
use base64ct::{Base64, Encoding};
use cot::db::{Auto, Database, DatabaseBackend, ForeignKey, LimitedString, Model, query};
use cot::tasks::{QueuedTask, Task, TaskContext, TaskRun};
use cot::{App, ProjectContext};
use eventually_api as api;
use hmac::{Hmac, Mac};
use jiff::Timestamp;
use sha2::Sha256;
use tracing::warn;

use crate::access::{Sharing, foreign_key_id};
use crate::history::{self, Names, People, Reader};
use crate::models::{Category, Event, Webhook, WebhookDelivery};
use crate::notifications::store;

/// The queued task that follows the events.
const FOLLOW: &str = "eventually_webhooks::follow";

/// The queued task that sends one delivery.
const DELIVER: &str = "eventually_webhooks::deliver";

/// The server setting with the ID of the last event followed.
const CURSOR: &str = "webhooks_cursor";

/// How many times a delivery is tried: the last try is about 45 hours after the first.
const ATTEMPTS: u32 = 8;

/// How many finished deliveries of each webhook are kept, for seeing how they went.
const KEPT: usize = 100;

/// How long a receiver has to answer.
const TIMEOUT: Duration = Duration::from_secs(10);

/// The `type` of a test delivery.
pub(crate) const TEST: &str = "webhook.test";

/// The app that sends the webhooks.
pub(crate) struct WebhooksApp;

#[async_trait]
impl App for WebhooksApp {
    fn name(&self) -> &'static str {
        "eventually_webhooks"
    }

    async fn init(&self, context: &mut ProjectContext) -> cot::Result<()> {
        start(context.database()).await
    }

    fn queued_tasks(&self) -> Vec<QueuedTask> {
        vec![
            QueuedTask::new(Follow),
            QueuedTask::new(Deliver::new()).max_attempts(ATTEMPTS),
        ]
    }
}

/// Starts following the events from the latest one, so the history before webhooks existed
/// isn't sent. Does nothing once following has started.
async fn start(db: &Database) -> cot::Result<()> {
    if store::get(db, CURSOR).await?.is_none() {
        let last = crate::events::last_id(db).await?;
        store::set(db, CURSOR, last.to_string()).await?;
    }
    Ok(())
}

/// Has the follower look at the events once the change made at `at` is committed: queued in the
/// change's transaction, it replaces a run still waiting, so changes made together are followed
/// together. Without any webhook there's nothing to follow them for: a webhook gets only the
/// changes made after it was set up, so the follower catches up then.
pub(crate) async fn wake<DB: DatabaseBackend>(mut db: DB, at: Timestamp) -> cot::Result<()> {
    if !Webhook::objects().exists(&mut db).await? {
        return Ok(());
    }
    cot::tasks::db::queue(db, TaskRun::new(FOLLOW, at).with_key(FOLLOW)).await
}

struct Follow;

#[async_trait]
impl Task for Follow {
    fn name(&self) -> &'static str {
        FOLLOW
    }

    async fn run(&self, context: &TaskContext<'_>) -> cot::Result<()> {
        follow(
            context.project().database(),
            context.project().tasks().clock().now(),
        )
        .await
    }
}

/// Queues a delivery to each webhook that gets each event after the cursor, and moves the cursor
/// past them in the same transaction.
async fn follow(db: &Database, now: Timestamp) -> cot::Result<()> {
    let mut transaction = db.begin().await?;
    let cursor: i64 = store::get(&mut transaction, CURSOR)
        .await?
        .and_then(|value| value.parse().ok())
        .unwrap_or(0);
    let mut events = query!(Event, $id > cursor).all(&mut transaction).await?;
    let Some(last) = events
        .iter()
        .map(|event| event.id.expect("stored events have an ID"))
        .max()
    else {
        return Ok(());
    };
    events.sort_by_key(|event| event.id.expect("stored events have an ID"));

    let webhooks = query!(Webhook, $active == true)
        .all(&mut transaction)
        .await?;
    let mut audiences = HashMap::new();
    for webhook in &webhooks {
        let id = webhook.id.expect("stored webhooks have an ID");
        audiences.insert(id, Audience::of(&mut transaction, webhook).await?);
    }
    let (mut people, mut names) = (People::default(), Names::default());
    let mut sent = Vec::new();
    for event in &events {
        for webhook in &webhooks {
            let id = webhook.id.expect("stored webhooks have an ID");
            let Some(audience) = &audiences[&id] else {
                continue;
            };
            if !audience.gets(webhook, event) {
                continue;
            }
            let entry = history::entry(
                &mut transaction,
                &mut people,
                &mut names,
                &audience.reader,
                event,
            )
            .await?;
            let change = api::WebhookChange {
                entry,
                before: history::redacted(&event.entity, event.before.as_deref(), &audience.reader),
                after: history::redacted(&event.entity, event.after.as_deref(), &audience.reader),
            };
            let body = api::WebhookEvent {
                kind: event.action.clone(),
                timestamp: event.at,
                webhook_id: id,
                data: Some(change),
            };
            let event_id = event.id.expect("stored events have an ID");
            queue(&mut transaction, id, Some(event_id), &body, now).await?;
            sent.push(id);
        }
    }
    sent.sort_unstable();
    sent.dedup();
    for webhook in sent {
        prune(&mut transaction, webhook).await?;
    }
    store::set(&mut transaction, CURSOR, last.to_string()).await?;
    transaction.commit().await?;
    Ok(())
}

/// Who a webhook's changes are read as, and the categories it is narrowed to.
struct Audience {
    reader: Reader,
    /// The category it is for or narrowed to, with the categories nested in it.
    categories: Option<Vec<i64>>,
}

impl Audience {
    /// The audience of a webhook; `None` when nobody is left to read its changes.
    async fn of<DB: DatabaseBackend>(mut db: DB, webhook: &Webhook) -> cot::Result<Option<Self>> {
        let category = match &webhook.category {
            Some(key) => {
                let id = foreign_key_id(key);
                match query!(Category, $id == id).get(&mut db).await? {
                    Some(category) => Some(category),
                    None => return Ok(None),
                }
            }
            None => None,
        };
        let categories = match &category {
            Some(category) => Some(
                Sharing::around(&mut db, category)
                    .await?
                    .subtree(category.id.expect("stored categories have an ID")),
            ),
            None => None,
        };
        let reader = match (webhook.scope.as_str(), &webhook.owner, &category) {
            ("server", ..) => Reader::Everything,
            ("user", Some(owner), _) => Reader::user(&mut db, foreign_key_id(owner)).await?,
            // as the category's owner reads it, whoever that is now
            ("category", _, Some(category)) => {
                Reader::user(&mut db, foreign_key_id(&category.owner)).await?
            }
            _ => return Ok(None),
        };
        Ok(Some(Self { reader, categories }))
    }

    /// Whether the webhook gets the change.
    fn gets(&self, webhook: &Webhook, event: &Event) -> bool {
        let in_categories = self.categories.as_ref().is_none_or(|ids| {
            [event.category, event.moved_from]
                .into_iter()
                .flatten()
                .any(|category| ids.contains(&category))
        });
        event.id.expect("stored events have an ID") > webhook.after_event
            && self.reader.can_read(event)
            && in_categories
            && webhook.actor.is_none_or(|actor| event.actor == Some(actor))
            && takes(&webhook.actions, &event.action)
    }
}

/// Whether a webhook that takes `actions`, separated by commas, takes `action`.
fn takes(actions: &str, action: &str) -> bool {
    actions.is_empty()
        || actions
            .split(',')
            .any(|pattern| match pattern.strip_suffix('*') {
                Some(prefix) => action.starts_with(prefix),
                None => pattern == action,
            })
}

/// Queues the delivery of `body` to the webhook.
pub(crate) async fn queue<DB: DatabaseBackend>(
    mut db: DB,
    webhook: i64,
    event: Option<i64>,
    body: &api::WebhookEvent,
    now: Timestamp,
) -> cot::Result<WebhookDelivery> {
    let mut delivery = WebhookDelivery {
        id: Auto::auto(),
        webhook: ForeignKey::PrimaryKey(Auto::fixed(webhook)),
        event,
        action: body.kind.clone(),
        body: serde_json::to_string(body).expect("webhook events always serialize"),
        state: state_name(api::DeliveryState::Pending),
        attempts: 0,
        status_code: None,
        error: None,
        created: now,
        last_attempt: None,
    };
    delivery.insert(&mut db).await?;
    let id = delivery.id.expect("the delivery was just stored");
    let run = TaskRun::new(DELIVER, now).with_payload(&id)?;
    cot::tasks::db::queue(&mut db, run).await?;
    Ok(delivery)
}

/// Removes the oldest finished deliveries of the webhook beyond the [`KEPT`] latest.
async fn prune<DB: DatabaseBackend>(mut db: DB, webhook: i64) -> cot::Result<()> {
    let key = ForeignKey::<Webhook>::PrimaryKey(Auto::fixed(webhook));
    let mut deliveries = query!(WebhookDelivery, $webhook == key)
        .all(&mut db)
        .await?;
    deliveries.sort_by_key(|delivery| std::cmp::Reverse(delivery.id.expect("stored")));
    for delivery in deliveries.iter().skip(KEPT) {
        if matches!(delivery.state.as_str(), "delivered" | "failed") {
            let id = delivery.id;
            query!(WebhookDelivery, $id == id).delete(&mut db).await?;
        }
    }
    Ok(())
}

/// Sends one delivery. A receiver that doesn't answer with a 2xx status is tried again later,
/// until [`ATTEMPTS`] tries have failed.
struct Deliver {
    client: reqwest::Client,
}

impl Deliver {
    fn new() -> Self {
        Self {
            client: reqwest::Client::builder()
                .timeout(TIMEOUT)
                .user_agent(concat!("eventually/", env!("CARGO_PKG_VERSION")))
                .build()
                .expect("the HTTP client's settings are valid"),
        }
    }
}

#[async_trait]
impl Task for Deliver {
    fn name(&self) -> &'static str {
        DELIVER
    }

    async fn run(&self, context: &TaskContext<'_>) -> cot::Result<()> {
        let id: i64 = context.payload()?;
        let db = context.project().database();
        let Some(mut delivery) = query!(WebhookDelivery, $id == id).get(db).await? else {
            return Ok(());
        };
        let webhook_id = foreign_key_id(&delivery.webhook);
        let Some(webhook) = query!(Webhook, $id == webhook_id).get(db).await? else {
            return Ok(());
        };
        let now = context.project().tasks().clock().now();
        let result = self.send(&webhook, &delivery, now).await;

        let attempts = context.attempt() + 1;
        delivery.attempts = i64::from(attempts);
        delivery.last_attempt = Some(now);
        let (state, status, error) = match &result {
            Ok(status) => (api::DeliveryState::Delivered, Some(*status), None),
            Err((status, error)) => {
                let state = if attempts >= ATTEMPTS {
                    api::DeliveryState::Failed
                } else {
                    api::DeliveryState::Retrying
                };
                (state, *status, Some(error.clone()))
            }
        };
        delivery.state = state_name(state);
        delivery.status_code = status.map(i64::from);
        delivery.error = error;
        delivery.update(db).await?;

        match result {
            Ok(_) => Ok(()),
            Err((_, error)) => {
                warn!(webhook = webhook_id, delivery = id, attempts, %error, "a webhook delivery failed");
                Err(cot::Error::internal(WebhookError(error)))
            }
        }
    }
}

impl Deliver {
    /// Posts the delivery, and returns the status the receiver answered with, or that and why
    /// it failed.
    async fn send(
        &self,
        webhook: &Webhook,
        delivery: &WebhookDelivery,
        now: Timestamp,
    ) -> Result<u16, (Option<u16>, String)> {
        let id = delivery
            .id
            .expect("stored deliveries have an ID")
            .to_string();
        let timestamp = now.as_second();
        let signature = sign(&webhook.secret, &id, timestamp, &delivery.body)
            .ok_or_else(|| (None, "the signing secret is broken".to_owned()))?;
        let response = self
            .client
            .post(&webhook.url)
            .header("content-type", "application/json")
            .header("webhook-id", &id)
            .header("webhook-timestamp", timestamp.to_string())
            .header("webhook-signature", signature)
            .body(delivery.body.clone())
            .send()
            .await
            .map_err(|error| (None, describe(&error)))?;
        let status = response.status();
        if status.is_success() {
            Ok(status.as_u16())
        } else {
            Err((
                Some(status.as_u16()),
                format!("the receiver answered {status}"),
            ))
        }
    }
}

/// Why a request couldn't be made, without the URL, which the webhook shows anyway.
fn describe(error: &reqwest::Error) -> String {
    let what = if error.is_timeout() {
        "the receiver didn't answer in time"
    } else if error.is_connect() {
        "couldn't connect to the receiver"
    } else {
        "the request failed"
    };
    match std::error::Error::source(error) {
        Some(source) => format!("{what}: {source}"),
        None => what.to_owned(),
    }
}

/// A delivery that failed.
#[derive(Debug, thiserror::Error)]
#[error("webhook: {0}")]
struct WebhookError(String);

/// The `webhook-signature` of a delivery (Standard Webhooks): `v1,` and the base64 HMAC-SHA256
/// of `{id}.{timestamp}.{body}`, keyed with the secret's bytes after `whsec_`.
pub(crate) fn sign(secret: &str, id: &str, timestamp: i64, body: &str) -> Option<String> {
    let key = Base64::decode_vec(secret.strip_prefix("whsec_")?).ok()?;
    let mut mac = Hmac::<Sha256>::new_from_slice(&key).ok()?;
    mac.update(format!("{id}.{timestamp}.").as_bytes());
    mac.update(body.as_bytes());
    Some(format!(
        "v1,{}",
        Base64::encode_string(&mac.finalize().into_bytes())
    ))
}

/// A new signing secret: `whsec_` and 24 random bytes in base64.
pub(crate) fn new_secret() -> String {
    let mut bytes = [0; 24];
    getrandom::fill(&mut bytes).expect("the OS gives random bytes");
    format!("whsec_{}", Base64::encode_string(&bytes))
}

fn state_name(
    state: api::DeliveryState,
) -> LimitedString<{ crate::models::MAX_WEBHOOK_STATE_LENGTH }> {
    let name = match state {
        api::DeliveryState::Pending => "pending",
        api::DeliveryState::Delivered => "delivered",
        api::DeliveryState::Retrying => "retrying",
        api::DeliveryState::Failed => "failed",
    };
    LimitedString::new(name).expect("state names are short")
}

fn state(name: &str) -> api::DeliveryState {
    match name {
        "delivered" => api::DeliveryState::Delivered,
        "retrying" => api::DeliveryState::Retrying,
        "failed" => api::DeliveryState::Failed,
        _ => api::DeliveryState::Pending,
    }
}

/// The API representation of a delivery.
pub(crate) fn delivery_view(delivery: &WebhookDelivery) -> api::WebhookDelivery {
    api::WebhookDelivery {
        id: delivery.id.expect("stored deliveries have an ID"),
        event_id: delivery.event,
        action: delivery.action.clone(),
        state: state(delivery.state.as_str()),
        attempts: u32::try_from(delivery.attempts).unwrap_or(0),
        status_code: delivery
            .status_code
            .and_then(|code| u16::try_from(code).ok()),
        error: delivery.error.clone(),
        created: delivery.created,
        last_attempt: delivery.last_attempt,
    }
}

/// The webhook's scope as the API shows it.
pub(crate) fn scope_view(webhook: &Webhook) -> api::WebhookScope {
    let category_id = webhook.category.as_ref().map(foreign_key_id);
    match (webhook.scope.as_str(), category_id) {
        ("category", Some(category_id)) => api::WebhookScope::Category { category_id },
        ("server", _) => api::WebhookScope::Server {
            category_id,
            user_id: webhook.actor,
        },
        _ => api::WebhookScope::User { category_id },
    }
}

/// The API representation of a webhook, with its latest delivery.
pub(crate) fn view(webhook: &Webhook, last: Option<&WebhookDelivery>) -> api::Webhook {
    api::Webhook {
        id: webhook.id.expect("stored webhooks have an ID"),
        name: webhook.name.as_str().to_owned(),
        url: webhook.url.clone(),
        scope: scope_view(webhook),
        actions: actions(&webhook.actions),
        active: webhook.active,
        created_by: webhook.created_by,
        created: webhook.created,
        last_delivery: last.map(delivery_view),
    }
}

/// The actions a webhook takes, as stored.
pub(crate) fn actions(stored: &str) -> Vec<String> {
    if stored.is_empty() {
        Vec::new()
    } else {
        stored.split(',').map(str::to_owned).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deliveries_are_signed_as_standard_webhooks_sign_them() {
        // the example of the Standard Webhooks specification
        let signature = sign(
            "whsec_MfKQ9r8GKYqrTwjUPD8ILPZIo2LaLaSw",
            "msg_p5jXN8AQM9LWM0D4loKWxJek",
            1_614_265_330,
            r#"{"test": 2432232314}"#,
        );
        assert_eq!(
            signature.as_deref(),
            Some("v1,g0hM9SsE+OTPJTGt/tmIKtSyZlE3uFJELVlNIOLJ1OE=")
        );
    }

    #[test]
    fn secrets_can_sign() {
        let secret = new_secret();
        assert!(secret.starts_with("whsec_"));
        assert!(sign(&secret, "1", 0, "{}").is_some());
    }

    #[test]
    fn actions_match_exactly_or_by_kind() {
        assert!(takes("", "task.created"));
        assert!(takes("task.created", "task.created"));
        assert!(takes("category.*,task.*", "task.completed"));
        assert!(!takes("task.completed", "task.created"));
        assert!(!takes("task.*", "category.created"));
    }
}
