//! The event stream: every change is recorded as an event in the same transaction as the change
//! itself (H1, docs/STACK.md 2.3). Each event says where it happened, which decides who can read
//! it in the history (H2) and which webhooks get it (A3).

use cot::db::query::{ExprSort, Query};
use cot::db::{Auto, DatabaseBackend, Model};
use jiff::Timestamp;
use serde::Serialize;

use crate::models::Event;

/// A change to record: what happened to which entity, with the entity before and after it in its
/// API representation.
#[derive(Debug)]
pub(crate) struct Change {
    action: &'static str,
    entity: &'static str,
    entity_id: i64,
    before: Option<String>,
    after: Option<String>,
    /// The user whose settings or account changed, when the entity doesn't tell.
    subject: Option<i64>,
}

impl Change {
    /// An entity was created; `after` is its new state.
    pub(crate) fn created(
        action: &'static str,
        entity: &'static str,
        entity_id: i64,
        after: &impl Serialize,
    ) -> Self {
        Self {
            action,
            entity,
            entity_id,
            before: None,
            after: Some(json(after)),
            subject: None,
        }
    }

    /// An entity changed; `action` says how, such as `task.completed`.
    pub(crate) fn updated(
        action: &'static str,
        entity: &'static str,
        entity_id: i64,
        before: &impl Serialize,
        after: &impl Serialize,
    ) -> Self {
        Self {
            action,
            entity,
            entity_id,
            before: Some(json(before)),
            after: Some(json(after)),
            subject: None,
        }
    }

    /// An entity was deleted; `before` is its last state.
    pub(crate) fn deleted(
        action: &'static str,
        entity: &'static str,
        entity_id: i64,
        before: &impl Serialize,
    ) -> Self {
        Self {
            action,
            entity,
            entity_id,
            before: Some(json(before)),
            after: None,
            subject: None,
        }
    }

    /// The change concerns `user_id`'s own things, such as a digest that went out to them, so
    /// it is in their history (H2).
    pub(crate) fn for_user(mut self, user_id: i64) -> Self {
        self.subject = Some(user_id);
        self
    }

    /// Where the change happened: the category, the one a task moved from, and the user whose
    /// settings or account it is, as [`Event`] keeps them.
    fn place(&self, actor: Option<i64>) -> (Option<i64>, Option<i64>, Option<i64>) {
        match self.entity {
            "task" => {
                let before = self.before.as_deref().and_then(category_id);
                let after = self.after.as_deref().and_then(category_id);
                let moved_from = before.filter(|_| after.is_some() && before != after);
                (after.or(before), moved_from, None)
            }
            "category" => (Some(self.entity_id), None, None),
            // the entity is the user's settings, under their ID
            "user" | "free_time" | "margin" | "notification_settings" | "digests" => {
                (None, None, Some(self.entity_id))
            }
            // the user's own things, their own settings for a category, and the webhooks they
            // manage
            "token" | "push_device" | "category_notifications" | "webhook" => (None, None, actor),
            _ => (None, None, self.subject),
        }
    }
}

/// The `category_id` of an entity's JSON.
fn category_id(json: &str) -> Option<i64> {
    serde_json::from_str::<serde_json::Value>(json)
        .ok()?
        .get("category_id")?
        .as_i64()
}

fn json(value: &impl Serialize) -> String {
    serde_json::to_string(value).expect("API types always serialize")
}

/// Records a change made by `actor` (a user ID, or `None` for the server itself) at `at`.
///
/// # Errors
///
/// Returns an error if the event can't be stored. Then the transaction the change is part of
/// must not be committed either.
pub(crate) async fn record<DB: DatabaseBackend>(
    mut db: DB,
    actor: Option<i64>,
    at: Timestamp,
    change: Change,
) -> cot::Result<()> {
    let (category, moved_from, subject) = change.place(actor);
    let mut event = Event {
        id: Auto::auto(),
        actor,
        action: change.action.to_owned(),
        entity: change.entity.to_owned(),
        entity_id: change.entity_id,
        before: change.before,
        after: change.after,
        at,
        category,
        moved_from,
        subject,
    };
    event.insert(&mut db).await?;
    // webhooks get the change once it's committed (A3)
    crate::webhooks::wake(&mut db, at).await
}

/// The ID of the latest event; 0 before there is any.
pub(crate) async fn last_id<DB: DatabaseBackend>(db: DB) -> cot::Result<i64> {
    let mut latest = Query::<Event>::new();
    latest
        .order_by([<Event as Model>::Fields::id.desc()])
        .limit(1);
    // `get` would take the first row whatever the order
    Ok(latest
        .all(db)
        .await?
        .first()
        .map_or(0, |event| event.id.expect("stored events have an ID")))
}

/// An event as it was recorded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordedEvent {
    /// ID of the user who made the change; `None` for the server itself.
    pub actor: Option<i64>,
    /// What happened, such as `task.completed`.
    pub action: String,
    /// The kind of entity that changed, such as `task`.
    pub entity: String,
    /// ID of the entity.
    pub entity_id: i64,
    /// The entity before the change, as JSON.
    pub before: Option<String>,
    /// The entity after the change, as JSON.
    pub after: Option<String>,
    /// When the change was made.
    pub at: Timestamp,
}

/// Returns all events, oldest first.
///
/// # Errors
///
/// Returns an error if the events can't be read.
pub async fn all<DB: DatabaseBackend>(db: DB) -> cot::Result<Vec<RecordedEvent>> {
    let mut events = Event::objects().all(db).await?;
    events.sort_by_key(|event| event.id.expect("stored events have an ID"));
    Ok(events
        .into_iter()
        .map(|event| RecordedEvent {
            actor: event.actor,
            action: event.action,
            entity: event.entity,
            entity_id: event.entity_id,
            before: event.before,
            after: event.after,
            at: event.at,
        })
        .collect())
}
