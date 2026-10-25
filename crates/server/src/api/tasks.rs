//! Tasks: creating, editing, moving, closing and deleting them (T10, T17, K1, K4, K6).

use cot::auth::Auth;
use cot::auth::db::DatabaseUser;
use cot::db::{Auto, Database, DatabaseBackend, ForeignKey, Model, query};
use cot::json::Json;
use cot::request::extractors::{Path, State, UrlQuery};
use eventually_api as api;
use jiff::Timestamp;

use super::responses::{Created, NoContent};
use super::{ClockState, categories, user_id};
use crate::access::{self, foreign_key_id};
use crate::api::error::ApiError;
use crate::events::{self, Change};
use crate::models::{Category, Task};

/// The API representation of a task.
pub(crate) fn view(task: &Task) -> api::Task {
    let state = match (task.completed, task.rejected) {
        (Some(_), _) => api::TaskState::Completed,
        (None, Some(_)) => api::TaskState::Rejected,
        (None, None) => api::TaskState::Open,
    };
    api::Task {
        id: task.id.expect("stored tasks have an ID"),
        title: task.title.clone(),
        category_id: foreign_key_id(&task.category),
        deadline: task.deadline.map(|date| api::Deadline::Hard { date }),
        state,
        created: task.created,
        closed: task.completed.or(task.rejected),
    }
}

/// Lists the tasks of a category: the open ones unless asked otherwise (K4).
pub(super) async fn list(
    auth: Auth,
    db: Database,
    Path(category_id): Path<i64>,
    UrlQuery(query): UrlQuery<api::TaskListQuery>,
) -> cot::Result<Json<Vec<api::Task>>> {
    let category = access::category(&db, user_id(&auth)?, category_id).await?;
    let key = ForeignKey::from(&category);
    let mut tasks: Vec<api::Task> = query!(Task, $category == key)
        .all(&db)
        .await?
        .iter()
        .map(view)
        .filter(
            |task| match query.state.unwrap_or(api::TaskStateFilter::Open) {
                api::TaskStateFilter::Open => task.state == api::TaskState::Open,
                api::TaskStateFilter::Closed => task.state != api::TaskState::Open,
                api::TaskStateFilter::All => true,
            },
        )
        .collect();
    tasks.sort_by_key(|task| task.id);
    Ok(Json(tasks))
}

/// Returns a task, open or closed.
pub(super) async fn get(
    auth: Auth,
    db: Database,
    Path(task_id): Path<i64>,
) -> cot::Result<Json<api::Task>> {
    let (task, _) = access::task(&db, user_id(&auth)?, task_id).await?;
    Ok(Json(view(&task)))
}

/// Creates a task, in the Inbox unless a category is given (C2).
pub(super) async fn create(
    auth: Auth,
    db: Database,
    State(clock): ClockState,
    Json(request): Json<api::NewTask>,
) -> cot::Result<Created<api::Task>> {
    let user_id = user_id(&auth)?;
    let title = title(&request.title)?;
    let now = clock.now();

    let mut transaction = db.begin().await?;
    let category = match request.category_id {
        Some(category_id) => access::category(&mut transaction, user_id, category_id).await?,
        None => categories::inbox(&mut transaction, user_id).await?,
    };
    let mut task = Task {
        id: Auto::auto(),
        category: ForeignKey::from(&category),
        title,
        deadline: request.deadline.as_ref().map(hard_date),
        assignee: Some(ForeignKey::<DatabaseUser>::PrimaryKey(Auto::fixed(user_id))),
        created: now,
        completed: None,
        rejected: None,
    };
    task.insert(&mut transaction).await?;
    let view = view(&task);
    events::record(
        &mut transaction,
        Some(user_id),
        now,
        Change::created("task.created", "task", view.id, &view),
    )
    .await?;
    transaction.commit().await?;

    Ok(Created(view))
}

/// Edits a task or moves it to another category (T17).
pub(super) async fn update(
    auth: Auth,
    db: Database,
    State(clock): ClockState,
    Path(task_id): Path<i64>,
    Json(request): Json<api::UpdateTask>,
) -> cot::Result<Json<api::Task>> {
    let user_id = user_id(&auth)?;
    let now = clock.now();

    let mut transaction = db.begin().await?;
    let (mut task, _) = access::task(&mut transaction, user_id, task_id).await?;
    let before = view(&task);

    if let Some(new_title) = &request.title {
        task.title = title(new_title)?;
    }
    match request.deadline {
        api::Update::Set(deadline) => task.deadline = Some(hard_date(&deadline)),
        api::Update::Clear => task.deadline = None,
        api::Update::Keep => {}
    }
    if let Some(category_id) = request.category_id {
        let category = access::category(&mut transaction, user_id, category_id).await?;
        task.category = ForeignKey::from(&category);
    }
    task.update(&mut transaction).await?;

    let after = view(&task);
    if after != before {
        let action = if after.category_id == before.category_id {
            "task.updated"
        } else {
            "task.moved"
        };
        events::record(
            &mut transaction,
            Some(user_id),
            now,
            Change::updated(action, "task", task_id, &before, &after),
        )
        .await?;
    }
    transaction.commit().await?;

    Ok(Json(after))
}

/// Completes an open task (K1).
pub(super) async fn complete(
    auth: Auth,
    db: Database,
    State(clock): ClockState,
    Path(task_id): Path<i64>,
) -> cot::Result<Json<api::Task>> {
    close(
        &db,
        user_id(&auth)?,
        clock.now(),
        task_id,
        Closing::Complete,
    )
    .await
}

/// Rejects an open task: it won't be done, but it keeps its history (K1).
pub(super) async fn reject(
    auth: Auth,
    db: Database,
    State(clock): ClockState,
    Path(task_id): Path<i64>,
) -> cot::Result<Json<api::Task>> {
    close(&db, user_id(&auth)?, clock.now(), task_id, Closing::Reject).await
}

/// Deletes a task (K6).
pub(super) async fn delete(
    auth: Auth,
    db: Database,
    State(clock): ClockState,
    Path(task_id): Path<i64>,
) -> cot::Result<NoContent> {
    let user_id = user_id(&auth)?;

    let mut transaction = db.begin().await?;
    let (task, _) = access::task(&mut transaction, user_id, task_id).await?;
    delete_task(&mut transaction, user_id, clock.now(), task).await?;
    transaction.commit().await?;

    Ok(NoContent)
}

#[derive(Debug, Clone, Copy)]
enum Closing {
    Complete,
    Reject,
}

async fn close(
    db: &Database,
    user_id: i64,
    now: Timestamp,
    task_id: i64,
    closing: Closing,
) -> cot::Result<Json<api::Task>> {
    let mut transaction = db.begin().await?;
    let (mut task, _) = access::task(&mut transaction, user_id, task_id).await?;
    let before = view(&task);
    if before.state != api::TaskState::Open {
        return Err(ApiError::conflict("the task is already closed").into());
    }

    let action = match closing {
        Closing::Complete => {
            task.completed = Some(now);
            "task.completed"
        }
        Closing::Reject => {
            task.rejected = Some(now);
            "task.rejected"
        }
    };
    task.update(&mut transaction).await?;
    let after = view(&task);
    events::record(
        &mut transaction,
        Some(user_id),
        now,
        Change::updated(action, "task", task_id, &before, &after),
    )
    .await?;
    transaction.commit().await?;

    Ok(Json(after))
}

/// Deletes a task and records it, as part of a larger change.
pub(super) async fn delete_task<DB: DatabaseBackend>(
    mut db: DB,
    user_id: i64,
    now: Timestamp,
    task: Task,
) -> cot::Result<()> {
    let view = view(&task);
    let id = view.id;
    query!(Task, $id == id).delete(&mut db).await?;
    events::record(
        &mut db,
        Some(user_id),
        now,
        Change::deleted("task.deleted", "task", id, &view),
    )
    .await
}

/// Moves a task to another category and records it, as part of a larger change.
pub(super) async fn move_task<DB: DatabaseBackend>(
    mut db: DB,
    user_id: i64,
    now: Timestamp,
    mut task: Task,
    target: &Category,
) -> cot::Result<()> {
    let before = view(&task);
    task.category = ForeignKey::from(target);
    task.update(&mut db).await?;
    events::record(
        &mut db,
        Some(user_id),
        now,
        Change::updated("task.moved", "task", before.id, &before, &view(&task)),
    )
    .await
}

fn title(title: &str) -> Result<String, ApiError> {
    let title = title.trim();
    if title.is_empty() {
        Err(ApiError::invalid("the title can't be empty"))
    } else {
        Ok(title.to_owned())
    }
}

fn hard_date(deadline: &api::Deadline) -> jiff::civil::Date {
    match deadline {
        api::Deadline::Hard { date } => *date,
    }
}
