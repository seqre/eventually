//! "Worked on it" check-ins: logging work on a task, what its timer measured included, and
//! undoing the latest one (T5).

use cot::auth::Auth;
use cot::db::{Auto, Database, ForeignKey, Model, query};
use cot::json::Json;
use cot::request::extractors::{Path, State};
use eventually_api as api;
use eventually_core::effort::hours_from_minutes;

use super::responses::{Created, NoContent};
use super::tasks::{self, minutes};
use super::timer;
use super::{ClockState, user_id};
use crate::access::{self, foreign_key_id};
use crate::accounts;
use crate::api::error::ApiError;
use crate::events::{self, Change};
use crate::models::{CheckIn, Task};

/// The API representation of a check-in.
fn view(check_in: &CheckIn) -> api::CheckIn {
    api::CheckIn {
        id: check_in.id.expect("stored check-ins have an ID"),
        task_id: foreign_key_id(&check_in.task),
        at: check_in.at,
        duration: check_in.minutes.map(hours_from_minutes),
    }
}

/// Lists a task's check-ins, the latest first.
pub(super) async fn list(
    auth: Auth,
    db: Database,
    Path(task_id): Path<i64>,
) -> cot::Result<Json<Vec<api::CheckIn>>> {
    let (task, _) = access::task(&db, user_id(&auth)?, task_id).await?;
    let mut check_ins = of_task(&db, &task).await?;
    check_ins.reverse();
    Ok(Json(check_ins.iter().map(view).collect()))
}

/// Logs work on an open task, or on a completed one, for how long it took, on the day it was done.
/// A duration is added to the time spent and taken off the remaining effort, down to zero (T5).
pub(super) async fn create(
    auth: Auth,
    db: Database,
    State(clock): ClockState,
    Path(task_id): Path<i64>,
    Json(request): Json<api::NewCheckIn>,
) -> cot::Result<Created<api::CheckIn>> {
    let user_id = user_id(&auth)?;
    let duration = match request.duration {
        Some(hours) => match minutes(hours)? {
            0 => {
                return Err(ApiError::invalid(
                    "a duration needs at least a minute; leave it out to only log that you worked on the task",
                )
                .into());
            }
            minutes => Some(minutes),
        },
        None => None,
    };
    let now = clock.now();

    let mut transaction = db.begin().await?;
    let at = match request.on {
        Some(day) => {
            let (_, profile) = accounts::get(&mut transaction, user_id).await?;
            accounts::moment_on(&profile, clock.as_ref(), day)?
        }
        None => now,
    };
    let (mut task, _) = access::task(&mut transaction, user_id, task_id).await?;
    check_not_rejected(&task)?;
    let before = tasks::load_view(&mut transaction, &task).await?;
    if before.sub_tasks > 0 {
        return Err(ApiError::conflict(
            "a task with sub-tasks gets its progress from them; check in on a sub-task",
        )
        .into());
    }

    if request.ends_timer {
        if duration.is_none() {
            return Err(
                ApiError::invalid("a check-in that ends the timer needs its duration").into(),
            );
        }
        timer::end_for_check_in(&mut transaction, user_id, &task).await?;
    }

    let mut effort = tasks::effort(&task);
    let remaining_taken = duration.and_then(|minutes| effort.check_in(minutes));
    tasks::set_effort(&mut task, effort);
    task.update(&mut transaction).await?;
    let mut check_in = CheckIn {
        id: Auto::auto(),
        task: ForeignKey::from(&task),
        user: Some(ForeignKey::PrimaryKey(Auto::fixed(user_id))),
        at,
        minutes: duration,
        remaining_taken,
    };
    check_in.insert(&mut transaction).await?;

    let after = tasks::load_view(&mut transaction, &task).await?;
    events::record(
        &mut transaction,
        Some(user_id),
        now,
        Change::updated("task.checked_in", "task", task_id, &before, &after),
    )
    .await?;
    transaction.commit().await?;

    Ok(Created(view(&check_in)))
}

/// Undoes a task's latest check-in: its duration leaves the time spent, and what it took off the
/// remaining effort is given back. Older check-ins can't be undone, since the remaining effort
/// may have been set directly since then.
pub(super) async fn delete(
    auth: Auth,
    db: Database,
    State(clock): ClockState,
    Path((task_id, check_in_id)): Path<(i64, i64)>,
) -> cot::Result<NoContent> {
    let user_id = user_id(&auth)?;
    let now = clock.now();

    let mut transaction = db.begin().await?;
    let (mut task, _) = access::task(&mut transaction, user_id, task_id).await?;
    let check_ins = of_task(&mut transaction, &task).await?;
    let Some(latest) = check_ins.last() else {
        return Err(ApiError::NotFound("check-in").into());
    };
    if latest.id != Auto::fixed(check_in_id) {
        if check_ins
            .iter()
            .any(|check_in| check_in.id == Auto::fixed(check_in_id))
        {
            return Err(ApiError::conflict("only the latest check-in can be undone").into());
        }
        return Err(ApiError::NotFound("check-in").into());
    }
    check_not_rejected(&task)?;
    let before = tasks::load_view(&mut transaction, &task).await?;

    let mut effort = tasks::effort(&task);
    effort.undo_check_in(latest.remaining_taken);
    tasks::set_effort(&mut task, effort);
    task.update(&mut transaction).await?;
    query!(CheckIn, $id == check_in_id)
        .delete(&mut transaction)
        .await?;

    let after = tasks::load_view(&mut transaction, &task).await?;
    events::record(
        &mut transaction,
        Some(user_id),
        now,
        Change::updated("task.check_in_undone", "task", task_id, &before, &after),
    )
    .await?;
    transaction.commit().await?;

    Ok(NoContent)
}

/// The task's check-ins, oldest first.
async fn of_task<DB: cot::db::DatabaseBackend>(db: DB, task: &Task) -> cot::Result<Vec<CheckIn>> {
    let key = ForeignKey::from(task);
    let mut check_ins = query!(CheckIn, $task == key).all(db).await?;
    check_ins.sort_by_key(|check_in| check_in.id.expect("stored check-ins have an ID"));
    Ok(check_ins)
}

fn check_not_rejected(task: &Task) -> Result<(), ApiError> {
    if task.rejected.is_some() {
        Err(ApiError::conflict("the task was rejected or skipped"))
    } else {
        Ok(())
    }
}
