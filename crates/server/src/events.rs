//! The event stream: every change is recorded as an event in the same transaction as the change
//! itself (H1, docs/STACK.md 2.3).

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
        }
    }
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
    db: DB,
    actor: Option<i64>,
    at: Timestamp,
    change: Change,
) -> cot::Result<()> {
    let mut event = Event {
        id: Auto::auto(),
        actor,
        action: change.action.to_owned(),
        entity: change.entity.to_owned(),
        entity_id: change.entity_id,
        before: change.before,
        after: change.after,
        at,
    };
    event.insert(db).await?;
    Ok(())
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
