//! Following the events (docs/STACK.md 2.3): what other people do in shared categories, and the
//! soft deadlines the server moves, become notices that wait for each user's next digest (N1,
//! N4, N5).

use std::collections::HashMap;

use cot::db::{Auto, Database, DatabaseBackend, ForeignKey, Model, query};
use eventually_api as api;

use super::settings::Choices;
use super::store;
use crate::access::{Sharing, foreign_key_id};
use crate::accounts;
use crate::models::{Category, Event, Notice};

/// The server setting with the ID of the last event followed.
const CURSOR: &str = "notifications_cursor";

/// Starts following the events from the latest one, so the history before notifications existed
/// doesn't notify anyone. Does nothing once following has started.
pub(crate) async fn start(db: &Database) -> cot::Result<()> {
    if store::get(db, CURSOR).await?.is_none() {
        let last = Event::objects()
            .all(db)
            .await?
            .iter()
            .map(|event| event.id.expect("stored events have an ID"))
            .max()
            .unwrap_or(0);
        store::set(db, CURSOR, last.to_string()).await?;
    }
    Ok(())
}

/// Turns the events after the last one followed into notices, and moves the cursor past them in
/// the same transaction, so no event is skipped or followed twice.
pub(crate) async fn follow(db: &Database) -> cot::Result<()> {
    let mut transaction = db.begin().await?;
    let cursor: i64 = store::get(&mut transaction, CURSOR)
        .await?
        .and_then(|value| value.parse().ok())
        .unwrap_or(0);
    let mut events = query!(Event, $id > cursor).all(&mut transaction).await?;
    if events.is_empty() {
        return Ok(());
    }
    events.sort_by_key(|event| event.id.expect("stored events have an ID"));

    let mut people = People::default();
    for event in &events {
        for (user_id, notice) in notices(&mut transaction, &mut people, event).await? {
            let mut stored = Notice {
                id: Auto::auto(),
                user: ForeignKey::PrimaryKey(Auto::fixed(user_id)),
                digest: None,
                at: event.at,
                body: serde_json::to_string(&notice).expect("notices always serialize"),
            };
            stored.insert(&mut transaction).await?;
        }
    }
    let last = events
        .last()
        .map(|event| event.id.expect("stored events have an ID"))
        .expect("there are events");
    store::set(&mut transaction, CURSOR, last.to_string()).await?;
    transaction.commit().await?;
    Ok(())
}

/// The people events name, looked up once each.
#[derive(Default)]
struct People(HashMap<i64, Option<api::Person>>);

impl People {
    async fn get<DB: DatabaseBackend>(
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

/// Who gets a notice about an event, and the notice.
async fn notices<DB: DatabaseBackend>(
    mut db: DB,
    people: &mut People,
    event: &Event,
) -> cot::Result<Vec<(i64, api::Notice)>> {
    if event.entity != "task" {
        return Ok(Vec::new());
    }
    let parse = |json: &Option<String>| {
        json.as_deref()
            .and_then(|json| serde_json::from_str::<api::Task>(json).ok())
    };
    let before = parse(&event.before);
    let Some(after) = parse(&event.after) else {
        return Ok(Vec::new());
    };
    let category_id = after.category_id;
    let Some(category) = query!(Category, $id == category_id).get(&mut db).await? else {
        return Ok(Vec::new());
    };
    let sharing = Sharing::around(&mut db, &category).await?;
    let shared = sharing.is_shared(category_id);
    let task = api::NoticeTask {
        id: after.id,
        title: after.title.clone(),
        category_id,
        category: category.name.clone(),
        up_for_grabs: shared && after.assignee_id.is_none(),
    };
    let mut viewers: Vec<i64> = sharing.owner(category_id).into_iter().collect();
    viewers.extend(
        sharing
            .members(category_id)
            .iter()
            .map(|membership| foreign_key_id(&membership.user)),
    );

    let mut out = Vec::new();
    let actor = event.actor;
    let assigned_now = after
        .assignee_id
        .filter(|&id| {
            before
                .as_ref()
                .is_none_or(|before| before.assignee_id != Some(id))
        })
        .filter(|&id| Some(id) != actor);
    match event.action.as_str() {
        "task.deadline_moved" => {
            let (Some(before), Some(deadline)) = (&before, after.deadline) else {
                return Ok(out);
            };
            let Some(was_due) = before.due else {
                return Ok(out);
            };
            let notice = api::Notice::DeadlineMoved {
                task: task.clone(),
                was_due,
                deadline,
            };
            // the task's holder, or everyone who can claim it
            let holders: Vec<i64> = match (shared, after.assignee_id) {
                (true, Some(assignee)) => vec![assignee],
                (true, None) => viewers.clone(),
                (false, _) => sharing.owner(category_id).into_iter().collect(),
            };
            for user_id in holders {
                let choices = choices(&mut db, user_id, &sharing, category_id).await?;
                if !choices.muted && (!task.up_for_grabs || choices.up_for_grabs) {
                    out.push((user_id, notice.clone()));
                }
            }
            return Ok(out);
        }
        _ if !shared => return Ok(out),
        _ => {}
    }

    let by = people.get(&mut db, actor).await?;
    for user_id in viewers {
        if Some(user_id) == actor {
            continue;
        }
        let choices = choices(&mut db, user_id, &sharing, category_id).await?;
        if choices.muted {
            continue;
        }
        let task = task.clone();
        let by = by.clone();
        let notice = if assigned_now == Some(user_id) {
            choices
                .assigned
                .then_some(api::Notice::Assigned { task, by })
        } else {
            match event.action.as_str() {
                "task.created" if choices.new_task => Some(api::Notice::NewTask { task, by }),
                "task.completed" if choices.completed => Some(api::Notice::Completed { task, by }),
                _ => None,
            }
        };
        out.extend(notice.map(|notice| (user_id, notice)));
    }
    Ok(out)
}

/// The choices of `user_id` that apply in `category_id`.
async fn choices<DB: DatabaseBackend>(
    db: DB,
    user_id: i64,
    sharing: &Sharing,
    category_id: i64,
) -> cot::Result<api::NotificationChoices> {
    Ok(Choices::load(db, user_id).await?.of(sharing, category_id).0)
}
