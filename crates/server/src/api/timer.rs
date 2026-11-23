//! The timer for the work on a task (T5): one per user, started on an open task without
//! sub-tasks, paused and resumed, and ended by the check-in that logs what it measured
//! (`check_ins::create` with `ends_timer`) or by discarding it.
//!
//! A timer is the user's own: it isn't a change to the task, so it isn't in the history (H1),
//! and no one else sees it.

use cot::auth::Auth;
use cot::db::{Auto, DatabaseBackend, ForeignKey, Model, RowsNum, query};
use cot::json::Json;
use cot::request::extractors::State;
use eventually_api as api;
use eventually_core::timer;
use jiff::Timestamp;

use super::responses::NoContent;
use super::{ClockState, tasks, user_id};
use crate::access::{self, foreign_key_id};
use crate::api::error::ApiError;
use crate::models::{Task, Timer};
use crate::notifications::user_key;

/// The user's timer, or `null` when none is on. A timer on a task the user can no longer see,
/// since it moved or a category stopped being shared with them, is dropped.
pub(super) async fn get(
    auth: Auth,
    db: cot::db::Database,
    State(clock): ClockState,
) -> cot::Result<Json<Option<api::Timer>>> {
    let user_id = user_id(&auth)?;
    let mut transaction = db.begin().await?;
    let Some(timer) = of_user(&mut transaction, user_id).await? else {
        return Ok(Json(None));
    };
    let task_id = foreign_key_id(&timer.task);
    let view = if let Ok((task, _)) = access::task(&mut transaction, user_id, task_id).await {
        Some(view(&timer, &task, clock.now()))
    } else {
        remove(&mut transaction, &timer).await?;
        None
    };
    transaction.commit().await?;
    Ok(Json(view))
}

/// Starts the user's timer on an open task without sub-tasks. With the timer already on that
/// task it stays as it is; on another task it has to be logged or discarded first, so what it
/// measured isn't lost.
pub(super) async fn start(
    auth: Auth,
    db: cot::db::Database,
    State(clock): ClockState,
    Json(request): Json<api::StartTimer>,
) -> cot::Result<Json<api::Timer>> {
    let user_id = user_id(&auth)?;
    let now = clock.now();
    let mut transaction = db.begin().await?;
    let (task, _) = access::task(&mut transaction, user_id, request.task_id).await?;
    if let Some(timer) = of_user(&mut transaction, user_id).await? {
        if foreign_key_id(&timer.task) == request.task_id {
            return Ok(Json(view(&timer, &task, now)));
        }
        return Err(ApiError::conflict(
            "the timer is on another task: log what it measured or discard it first",
        )
        .into());
    }
    if task.completed.is_some() || task.rejected.is_some() {
        return Err(ApiError::conflict("the task is closed").into());
    }
    if tasks::load_view(&mut transaction, &task).await?.sub_tasks > 0 {
        return Err(ApiError::conflict(
            "a task with sub-tasks gets its progress from them; start the timer on a sub-task",
        )
        .into());
    }
    let mut timer = Timer {
        id: Auto::auto(),
        user: user_key(user_id),
        task: ForeignKey::from(&task),
        started: now,
        banked_seconds: 0,
        running_since: Some(now),
    };
    timer.insert(&mut transaction).await?;
    transaction.commit().await?;
    Ok(Json(view(&timer, &task, now)))
}

/// Pauses or resumes the user's timer.
pub(super) async fn update(
    auth: Auth,
    db: cot::db::Database,
    State(clock): ClockState,
    Json(request): Json<api::UpdateTimer>,
) -> cot::Result<Json<api::Timer>> {
    let user_id = user_id(&auth)?;
    let now = clock.now();
    let mut transaction = db.begin().await?;
    let Some(mut timer) = of_user(&mut transaction, user_id).await? else {
        return Err(ApiError::NotFound("timer").into());
    };
    let (task, _) = access::task(&mut transaction, user_id, foreign_key_id(&timer.task)).await?;
    if request.running && (task.completed.is_some() || task.rejected.is_some()) {
        return Err(ApiError::conflict("the task is closed: log what the timer measured").into());
    }
    let mut measure = measure(&timer);
    if request.running {
        measure.resume(now);
    } else {
        measure.pause(now);
    }
    set_measure(&mut timer, measure);
    timer.update(&mut transaction).await?;
    transaction.commit().await?;
    Ok(Json(view(&timer, &task, now)))
}

/// Discards the user's timer, logging nothing.
pub(super) async fn discard(auth: Auth, db: cot::db::Database) -> cot::Result<NoContent> {
    let user_id = user_id(&auth)?;
    let deleted = query!(Timer, $user == user_key(user_id))
        .delete(&db)
        .await?;
    if deleted.rows_affected() == RowsNum(0) {
        return Err(ApiError::NotFound("timer").into());
    }
    Ok(NoContent)
}

/// Ends the user's timer on the task for the check-in that logs it. Refused when the timer isn't
/// on the task, as when it was already logged from another device.
pub(super) async fn end_for_check_in<DB: DatabaseBackend>(
    mut db: DB,
    user_id: i64,
    task: &Task,
) -> cot::Result<()> {
    let task_key = ForeignKey::from(task);
    let deleted = query!(Timer, $user == user_key(user_id) && $task == task_key)
        .delete(&mut db)
        .await?;
    if deleted.rows_affected() == RowsNum(0) {
        return Err(ApiError::conflict(
            "the timer isn't on this task; it may have been logged or discarded already",
        )
        .into());
    }
    Ok(())
}

/// What closing tasks does to the timers on them, anyone's: completing pauses them, since the
/// work is done but its time can still be logged on the completed task (T5); rejecting or
/// skipping discards them, since nothing can be logged on such a task.
pub(super) async fn on_close<DB: DatabaseBackend>(
    mut db: DB,
    task_ids: &[i64],
    completed: bool,
    now: Timestamp,
) -> cot::Result<()> {
    for &task_id in task_ids {
        let task_key = ForeignKey::<Task>::PrimaryKey(Auto::fixed(task_id));
        if completed {
            for mut timer in query!(Timer, $task == task_key).all(&mut db).await? {
                let mut measure = measure(&timer);
                measure.pause(now);
                set_measure(&mut timer, measure);
                timer.update(&mut db).await?;
            }
        } else {
            query!(Timer, $task == task_key).delete(&mut db).await?;
        }
    }
    Ok(())
}

async fn of_user<DB: DatabaseBackend>(db: DB, user_id: i64) -> cot::Result<Option<Timer>> {
    Ok(query!(Timer, $user == user_key(user_id)).get(db).await?)
}

async fn remove<DB: DatabaseBackend>(db: DB, timer: &Timer) -> cot::Result<()> {
    let id = timer.id.expect("stored timers have an ID");
    query!(Timer, $id == id).delete(db).await?;
    Ok(())
}

fn measure(timer: &Timer) -> timer::Timer {
    timer::Timer {
        banked: timer.banked_seconds,
        running_since: timer.running_since,
    }
}

fn set_measure(timer: &mut Timer, measure: timer::Timer) {
    timer.banked_seconds = measure.banked;
    timer.running_since = measure.running_since;
}

fn view(timer: &Timer, task: &Task, now: Timestamp) -> api::Timer {
    let measure = measure(timer);
    api::Timer {
        task_id: foreign_key_id(&timer.task),
        task_title: task.title.clone(),
        task_open: task.completed.is_none() && task.rejected.is_none(),
        started: timer.started,
        running: measure.is_running(),
        elapsed_seconds: measure.elapsed(now),
    }
}
