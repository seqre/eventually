//! The history of changes (H2), read from the event stream (docs/STACK.md 2.3).
//!
//! Each change belongs to the category it happened in, or to the user whose settings or account
//! it changed. A user reads the changes in the categories they can see now, whenever they were
//! made, and their own settings' changes; an admin reads everything. A task's history is the
//! changes made to it while it was in a category the reader can see. Where a change names a
//! category the reader can't see, such as the private one a task was moved from, it shows
//! `null` instead.

use std::collections::{HashMap, HashSet};

use cot::db::{Database, DatabaseBackend, query};
use eventually_api as api;
use serde_json::{Map, Value};

use crate::access::Sharing;
use crate::accounts;
use crate::models::{Category, Event};
use crate::queries::{self, EventFilter};

/// Changes that aren't part of the history: digests going out and being read. Webhooks still
/// get them.
const NOT_HISTORY: &[&str] = &["digest.sent", "digests.read"];

/// Fields of a task that follow from others or from where the task is listed, so a change to
/// them isn't a change of its own.
const DERIVED_TASK_FIELDS: &[&str] = &[
    "id",
    "due",
    "effective_due",
    "sub_tasks",
    "open_sub_tasks",
    "rank",
    "why",
    "pacing",
];

/// Whose history is read.
#[derive(Debug, Clone)]
pub(crate) enum Reader {
    /// An admin, or a server-wide webhook, who reads everything.
    Everything,
    /// A user, who reads the changes in the categories they can see and to their own settings.
    User {
        id: i64,
        /// The categories they can see.
        categories: HashSet<i64>,
    },
}

impl Reader {
    /// `user_id` as a reader: everything for an admin.
    pub(crate) async fn of<DB: DatabaseBackend>(mut db: DB, user_id: i64) -> cot::Result<Self> {
        let (_, profile) = accounts::get(&mut db, user_id).await?;
        if profile.is_admin {
            return Ok(Self::Everything);
        }
        Self::user(db, user_id).await
    }

    /// `user_id` as a reader, whether or not they are an admin.
    pub(crate) async fn user<DB: DatabaseBackend>(db: DB, user_id: i64) -> cot::Result<Self> {
        let sharing = Sharing::of_user(db, user_id).await?;
        let categories = sharing
            .visible(user_id)
            .iter()
            .map(|category| category.id.expect("stored categories have an ID"))
            .collect();
        Ok(Self::User {
            id: user_id,
            categories,
        })
    }

    /// Whether the reader can see the category.
    pub(crate) fn sees(&self, category_id: i64) -> bool {
        match self {
            Self::Everything => true,
            Self::User { categories, .. } => categories.contains(&category_id),
        }
    }

    /// Whether the reader can read the change.
    pub(crate) fn can_read(&self, event: &Event) -> bool {
        match self {
            Self::Everything => true,
            Self::User { id, .. } => {
                event.subject == Some(*id)
                    || event.category.is_some_and(|category| self.sees(category))
                    || event.moved_from.is_some_and(|category| self.sees(category))
            }
        }
    }
}

/// Which changes a page of the history is about.
#[derive(Debug, Clone, Default)]
pub(crate) struct Scope {
    /// Only changes in these categories.
    pub(crate) categories: Option<Vec<i64>>,
    /// Only changes to this task.
    pub(crate) task: Option<i64>,
    /// Only changes to this user's settings and account.
    pub(crate) subject: Option<i64>,
    /// Only changes made by this user.
    pub(crate) actor: Option<i64>,
    /// Only this action, or with `.*` at its end every action of a kind of thing.
    pub(crate) action: Option<String>,
}

/// The most changes a page has, and how many it has when not asked.
const MAX_PAGE: u32 = 200;
const DEFAULT_PAGE: u32 = 50;

/// The changes in `scope` the reader can read, newest first: up to `limit` of them older than
/// `before`.
pub(crate) async fn page(
    db: &Database,
    reader: &Reader,
    scope: &Scope,
    before: Option<i64>,
    limit: Option<u32>,
) -> cot::Result<api::HistoryPage> {
    let limit = limit.unwrap_or(DEFAULT_PAGE).clamp(1, MAX_PAGE);
    let filter = EventFilter {
        before: before.unwrap_or(i64::MAX),
        reader: match reader {
            Reader::Everything => None,
            Reader::User { id, categories } => Some((*id, categories)),
        },
        categories: scope.categories.as_deref(),
        task: scope.task,
        subject: scope.subject,
        actor: scope.actor,
        action: scope.action.as_deref(),
        excluded: NOT_HISTORY,
        // one more than asked, to tell whether there is another page
        limit: limit + 1,
    };
    let mut events = queries::events(db, &filter).await?;
    let more = events.len() > limit as usize;
    events.truncate(limit as usize);

    let mut people = People::default();
    let mut names = Names::default();
    let mut entries = Vec::with_capacity(events.len());
    for event in &events {
        entries.push(entry(db, &mut people, &mut names, reader, event).await?);
    }
    let next_before = if more {
        entries.last().map(|entry| entry.id)
    } else {
        None
    };
    Ok(api::HistoryPage {
        entries,
        next_before,
    })
}

/// The people changes name, looked up once each.
#[derive(Default)]
pub(crate) struct People(HashMap<i64, Option<api::Person>>);

impl People {
    /// The user with this ID; `None` without one, or for an account deleted since.
    pub(crate) async fn get<DB: DatabaseBackend>(
        &mut self,
        db: DB,
        user_id: Option<i64>,
    ) -> cot::Result<Option<api::Person>> {
        let Some(user_id) = user_id else {
            return Ok(None);
        };
        if let Some(person) = self.0.get(&user_id) {
            return Ok(person.clone());
        }
        let person = match accounts::get(db, user_id).await {
            Ok((user, profile)) => Some(api::Person {
                id: user_id,
                username: user.username().to_owned(),
                display_name: accounts::display_name(&user, &profile),
            }),
            // an account deleted since
            Err(_) => None,
        };
        self.0.insert(user_id, person.clone());
        Ok(person)
    }
}

/// The names of the categories changes are about, looked up once each.
#[derive(Default)]
pub(crate) struct Names(HashMap<i64, Option<String>>);

impl Names {
    async fn get<DB: DatabaseBackend>(
        &mut self,
        db: DB,
        category_id: i64,
    ) -> cot::Result<Option<String>> {
        if let Some(name) = self.0.get(&category_id) {
            return Ok(name.clone());
        }
        let name = query!(Category, $id == category_id)
            .get(db)
            .await?
            .map(|category| category.name);
        self.0.insert(category_id, name.clone());
        Ok(name)
    }
}

/// The change as the reader reads it.
pub(crate) async fn entry<DB: DatabaseBackend>(
    mut db: DB,
    people: &mut People,
    names: &mut Names,
    reader: &Reader,
    event: &Event,
) -> cot::Result<api::HistoryEntry> {
    let before = parse(event.before.as_deref());
    let after = parse(event.after.as_deref());
    let title = match event.entity.as_str() {
        "task" => after
            .as_ref()
            .or(before.as_ref())
            .and_then(|task| task.get("title")?.as_str().map(str::to_owned)),
        // the category's name now, or the last one it had once deleted
        "category" => match names.get(&mut db, event.entity_id).await? {
            Some(name) => Some(name),
            None => before
                .as_ref()
                .and_then(|category| category.get("name")?.as_str().map(str::to_owned)),
        },
        _ => None,
    };
    Ok(api::HistoryEntry {
        id: event.id.expect("stored events have an ID"),
        at: event.at,
        actor_id: event.actor,
        actor: people.get(&mut db, event.actor).await?,
        action: event.action.clone(),
        entity: event.entity.clone(),
        entity_id: event.entity_id,
        title,
        category_id: event.category.filter(|&category| reader.sees(category)),
        changes: changes(&event.entity, before.as_ref(), after.as_ref(), reader),
    })
}

fn parse(json: Option<&str>) -> Option<Value> {
    serde_json::from_str(json?).ok()
}

/// The fields that differ between `before` and `after`: for something created all the fields it
/// was created with, and for something deleted those it had.
fn changes(
    entity: &str,
    before: Option<&Value>,
    after: Option<&Value>,
    reader: &Reader,
) -> Vec<api::FieldChange> {
    let empty = Map::new();
    let before = before.and_then(Value::as_object).unwrap_or(&empty);
    let after = after.and_then(Value::as_object).unwrap_or(&empty);
    let created_or_deleted = before.is_empty() || after.is_empty();
    // a task's own estimate is its estimate, unless it has sub-tasks
    let has_sub_tasks = [before, after]
        .iter()
        .any(|task| task.get("sub_tasks").and_then(Value::as_u64).unwrap_or(0) > 0);
    let mut fields: Vec<&String> = before.keys().chain(after.keys()).collect();
    fields.sort_unstable();
    fields.dedup();
    fields
        .into_iter()
        .filter(|field| {
            entity != "task"
                || !(DERIVED_TASK_FIELDS.contains(&field.as_str())
                    || (field.as_str() == "own_effort" && !has_sub_tasks))
        })
        .filter_map(|field| {
            let old = redact(
                entity,
                field,
                before.get(field).unwrap_or(&Value::Null),
                reader,
            );
            let new = redact(
                entity,
                field,
                after.get(field).unwrap_or(&Value::Null),
                reader,
            );
            let changed = if created_or_deleted {
                !old.is_null() || !new.is_null()
            } else {
                old != new
            };
            changed.then(|| api::FieldChange {
                field: field.clone(),
                before: old,
                after: new,
            })
        })
        .collect()
}

/// A field's value as the reader reads it: `null` for a category they can't see.
fn redact(entity: &str, field: &str, value: &Value, reader: &Reader) -> Value {
    let names_category = match entity {
        "task" => field == "category_id",
        "category" => matches!(field, "parent_id" | "shared_on"),
        _ => false,
    };
    match value.as_i64() {
        Some(id) if names_category && !reader.sees(id) => Value::Null,
        _ => value.clone(),
    }
}

/// The thing before or after a change as the reader reads it, for a webhook: with the
/// categories they can't see as `null`.
pub(crate) fn redacted(entity: &str, json: Option<&str>, reader: &Reader) -> Option<Value> {
    let mut value = parse(json)?;
    if let Some(fields) = value.as_object_mut() {
        for (field, value) in fields.iter_mut() {
            *value = redact(entity, field, value, reader);
        }
    }
    Some(value)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn member(categories: &[i64]) -> Reader {
        Reader::User {
            id: 1,
            categories: categories.iter().copied().collect(),
        }
    }

    #[test]
    fn a_change_lists_the_fields_that_differ() {
        let before = json!({ "id": 3, "title": "Paint", "state": "open", "rank": 1 });
        let after = json!({ "id": 3, "title": "Paint", "state": "completed", "rank": null });
        let changes = changes("task", Some(&before), Some(&after), &Reader::Everything);
        assert_eq!(
            changes,
            vec![api::FieldChange {
                field: "state".to_owned(),
                before: json!("open"),
                after: json!("completed"),
            }]
        );
    }

    #[test]
    fn something_created_lists_the_fields_it_has() {
        let after = json!({ "title": "Paint", "deadline": null, "time_spent": 0.0 });
        let fields: Vec<String> = changes("task", None, Some(&after), &Reader::Everything)
            .into_iter()
            .map(|change| change.field)
            .collect();
        assert_eq!(fields, ["time_spent", "title"]);
    }

    #[test]
    fn a_category_the_reader_cant_see_is_null() {
        let before = json!({ "title": "Paint", "category_id": 7 });
        let after = json!({ "title": "Paint", "category_id": 4 });
        let changes = changes("task", Some(&before), Some(&after), &member(&[4]));
        assert_eq!(changes[0].before, Value::Null);
        assert_eq!(changes[0].after, json!(4));
    }
}
