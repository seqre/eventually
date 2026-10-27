//! Tasks: creating, editing, moving, closing and deleting them, with their effort, deadlines and
//! start dates (T1–T5, T8, T9, T16, K1, K4, K6), and quick-add (A5).

use cot::auth::Auth;
use cot::auth::db::DatabaseUser;
use cot::db::{Auto, Database, DatabaseBackend, ForeignKey, LimitedString, Model, query};
use cot::json::Json;
use cot::request::extractors::{Path, State, UrlQuery};
use eventually_api as api;
use eventually_core::deadline::{Deadline, SoftWindow};
use eventually_core::effort::{Effort, hours_from_minutes, minutes_from_hours};
use eventually_core::quick_add;
use jiff::Timestamp;
use jiff::civil::Date;

use super::responses::{Created, NoContent};
use super::{ClockState, categories, user_id};
use crate::access::{self, foreign_key_id};
use crate::accounts;
use crate::api::error::ApiError;
use crate::events::{self, Change};
use crate::models::{Category, CheckIn, Task};
use crate::queries;

/// The API representation of a task, with its time spent in minutes.
pub(crate) fn view(task: &Task, time_spent: i64) -> api::Task {
    let state = match (task.completed, task.rejected) {
        (Some(_), _) => api::TaskState::Completed,
        (None, Some(_)) => api::TaskState::Rejected,
        (None, None) => api::TaskState::Open,
    };
    let deadline = deadline(task);
    let effort = effort(task);
    api::Task {
        id: task.id.expect("stored tasks have an ID"),
        title: task.title.clone(),
        category_id: foreign_key_id(&task.category),
        deadline: deadline.map(deadline_view),
        due: deadline.map(Deadline::due),
        start_date: task.start_date,
        effort: effort.estimate().map(hours_from_minutes),
        remaining_effort: effort.remaining().map(hours_from_minutes),
        time_spent: hours_from_minutes(time_spent),
        state,
        created: task.created,
        closed: task.completed.or(task.rejected),
    }
}

/// The API representation of a task, with its time spent read from its check-ins.
pub(crate) async fn load_view<DB: DatabaseBackend>(db: DB, task: &Task) -> cot::Result<api::Task> {
    Ok(view(task, time_spent(db, task).await?))
}

/// The time spent on a task in minutes: the sum of its check-ins (T5).
pub(crate) async fn time_spent<DB: DatabaseBackend>(db: DB, task: &Task) -> cot::Result<i64> {
    let key = ForeignKey::from(task);
    let check_ins = query!(CheckIn, $task == key).all(db).await?;
    Ok(check_ins
        .iter()
        .filter_map(|check_in| check_in.minutes)
        .sum())
}

/// A task's estimate and remaining effort.
pub(crate) fn effort(task: &Task) -> Effort {
    Effort::from_stored(task.effort, task.remaining_effort)
}

/// Stores the effort on the task.
pub(crate) fn set_effort(task: &mut Task, effort: Effort) {
    task.effort = effort.estimate();
    task.remaining_effort = effort.remaining();
}

/// Lists the tasks of a category: the open ones whose start date has come, unless asked
/// otherwise (T8, K4).
pub(super) async fn list(
    auth: Auth,
    db: Database,
    State(clock): ClockState,
    Path(category_id): Path<i64>,
    UrlQuery(query): UrlQuery<api::TaskListQuery>,
) -> cot::Result<Json<Vec<api::Task>>> {
    let user_id = user_id(&auth)?;
    let category = access::category(&db, user_id, category_id).await?;
    let (_, profile) = accounts::get(&db, user_id).await?;
    let today = accounts::today(&profile, clock.as_ref());
    let time_spent = queries::time_spent_in_category(&db, category_id).await?;

    let key = ForeignKey::from(&category);
    let mut tasks: Vec<api::Task> = query!(Task, $category == key)
        .all(&db)
        .await?
        .iter()
        .map(|task| {
            let id = task.id.expect("stored tasks have an ID");
            view(task, time_spent.get(&id).copied().unwrap_or(0))
        })
        .filter(|task| {
            let open = task.state == api::TaskState::Open;
            let started = task.start_date.is_none_or(|start| start <= today);
            match query.state.unwrap_or(api::TaskStateFilter::Open) {
                api::TaskStateFilter::Open => open && started,
                api::TaskStateFilter::Upcoming => open && !started,
                api::TaskStateFilter::Closed => !open,
                api::TaskStateFilter::All => true,
            }
        })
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
    Ok(Json(load_view(&db, &task).await?))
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
    let effort = match request.effort {
        Some(hours) => Effort::estimated(estimate(hours)?),
        None => Effort::default(),
    };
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
        deadline: None,
        deadline_window: None,
        start_date: request.start_date,
        effort: None,
        remaining_effort: None,
        assignee: Some(ForeignKey::<DatabaseUser>::PrimaryKey(Auto::fixed(user_id))),
        created: now,
        completed: None,
        rejected: None,
    };
    set_deadline(&mut task, request.deadline.as_ref())?;
    set_effort(&mut task, effort);
    check_dates(&task)?;
    task.insert(&mut transaction).await?;
    let view = view(&task, 0);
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

/// Edits a task or moves it to another category (T16).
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
    let time_spent = time_spent(&mut transaction, &task).await?;
    let before = view(&task, time_spent);

    if let Some(new_title) = &request.title {
        task.title = title(new_title)?;
    }
    match &request.deadline {
        api::Update::Set(deadline) => set_deadline(&mut task, Some(deadline))?,
        api::Update::Clear => set_deadline(&mut task, None)?,
        api::Update::Keep => {}
    }
    match request.start_date {
        api::Update::Set(start) => task.start_date = Some(start),
        api::Update::Clear => task.start_date = None,
        api::Update::Keep => {}
    }
    let mut effort = effort(&task);
    match request.effort {
        api::Update::Set(hours) => effort.set_estimate(Some(estimate(hours)?)),
        api::Update::Clear => effort.set_estimate(None),
        api::Update::Keep => {}
    }
    if let Some(hours) = request.remaining_effort {
        effort
            .set_remaining(minutes(hours)?)
            .map_err(|error| ApiError::invalid(error.to_string()))?;
    }
    set_effort(&mut task, effort);
    check_dates(&task)?;
    if let Some(category_id) = request.category_id {
        let category = access::category(&mut transaction, user_id, category_id).await?;
        task.category = ForeignKey::from(&category);
    }
    task.update(&mut transaction).await?;

    let after = view(&task, time_spent);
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

/// Reads a line of quick-add text and returns the task it describes, ready to be created with
/// `POST /api/v1/tasks`, without creating it (A5). Relative dates are counted from today in the
/// user's time zone.
pub(super) async fn parse(
    auth: Auth,
    db: Database,
    State(clock): ClockState,
    Json(request): Json<api::QuickAdd>,
) -> cot::Result<Json<api::NewTask>> {
    let user_id = user_id(&auth)?;
    let (_, profile) = accounts::get(&db, user_id).await?;
    let today = accounts::today(&profile, clock.as_ref());
    let parsed = quick_add::parse(&request.text, today)
        .map_err(|error| ApiError::invalid(error.to_string()))?;

    let category_id = match (&parsed.category, request.category_id) {
        (Some(path), _) => Some(tagged_category(&db, user_id, path).await?),
        (None, Some(category_id)) => {
            access::category(&db, user_id, category_id).await?;
            Some(category_id)
        }
        (None, None) => None,
    };
    if let (Some(start), Some(deadline)) = (parsed.start, parsed.deadline) {
        check_start(start, deadline.due())?;
    }

    Ok(Json(api::NewTask {
        title: parsed.title,
        category_id,
        deadline: parsed.deadline.map(deadline_view),
        start_date: parsed.start,
        effort: parsed.effort.map(hours_from_minutes),
    }))
}

/// Finds the category a quick-add tag such as `university/course-x` refers to: the last segment
/// names the category, and the ones before it name its parents, nearest last.
async fn tagged_category(db: &Database, user_id: i64, path: &[String]) -> cot::Result<i64> {
    let categories = categories::owned(db, user_id).await?;
    let matches: Vec<&Category> = categories
        .iter()
        .filter(|category| {
            let names = ancestry(&categories, category);
            names.len() >= path.len()
                && path
                    .iter()
                    .rev()
                    .zip(&names)
                    .all(|(segment, name)| quick_add::tag_matches(name, segment))
        })
        .collect();

    let tag = format!("#{}", path.join("/"));
    match matches.as_slice() {
        [category] => Ok(category.id.expect("stored categories have an ID")),
        [] => Err(ApiError::invalid(format!("there's no category {tag}")).into()),
        several => {
            let names: Vec<String> = several
                .iter()
                .map(|category| {
                    let mut names = ancestry(&categories, category);
                    names.reverse();
                    names.join(" → ")
                })
                .collect();
            Err(ApiError::invalid(format!(
                "{tag} could be any of {}; add its parent, like #parent/name",
                names.join(", ")
            ))
            .into())
        }
    }
}

/// The names of a category and its parents, nearest first.
fn ancestry<'a>(categories: &'a [Category], category: &'a Category) -> Vec<&'a str> {
    let mut names = vec![category.name.as_str()];
    let mut parent = category.parent.as_ref().map(foreign_key_id);
    while let Some(found) = parent.and_then(|id| {
        categories
            .iter()
            .find(|category| category.id == Auto::fixed(id))
    }) {
        names.push(found.name.as_str());
        parent = found.parent.as_ref().map(foreign_key_id);
    }
    names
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
    let time_spent = time_spent(&mut transaction, &task).await?;
    let before = view(&task, time_spent);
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
    let after = view(&task, time_spent);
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

/// Deletes a task and records it, as part of a larger change. Its check-ins go with it.
pub(super) async fn delete_task<DB: DatabaseBackend>(
    mut db: DB,
    user_id: i64,
    now: Timestamp,
    task: Task,
) -> cot::Result<()> {
    let view = load_view(&mut db, &task).await?;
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
    let time_spent = time_spent(&mut db, &task).await?;
    let before = view(&task, time_spent);
    task.category = ForeignKey::from(target);
    task.update(&mut db).await?;
    events::record(
        &mut db,
        Some(user_id),
        now,
        Change::updated(
            "task.moved",
            "task",
            before.id,
            &before,
            &view(&task, time_spent),
        ),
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

/// Converts hours from a request into minutes.
pub(super) fn minutes(hours: f64) -> Result<i64, ApiError> {
    minutes_from_hours(hours)
        .ok_or_else(|| ApiError::invalid("effort is given in hours, from 0 to 10 000"))
}

/// Converts an estimate in hours into minutes; an estimate needs at least a minute.
fn estimate(hours: f64) -> Result<i64, ApiError> {
    match minutes(hours)? {
        0 => Err(ApiError::invalid(
            "an estimate needs at least a minute; leave it out for an unestimated task",
        )),
        minutes => Ok(minutes),
    }
}

/// The task's deadline (T9).
fn deadline(task: &Task) -> Option<Deadline> {
    let due = task.deadline?;
    let window = task
        .deadline_window
        .as_ref()
        .map(|name| SoftWindow::from_name(name.as_str()).expect("stored windows have known names"));
    Some(match window {
        Some(window) => Deadline::Soft {
            window,
            start: window.start(due),
        },
        None => Deadline::Hard(due),
    })
}

/// Sets or removes the task's deadline. A soft deadline is stored as its last day and its window.
fn set_deadline(task: &mut Task, deadline: Option<&api::Deadline>) -> Result<(), ApiError> {
    let (due, window) = match deadline {
        None => (None, None),
        Some(api::Deadline::Hard { date }) => (Some(*date), None),
        Some(api::Deadline::Soft { window, start }) => {
            let window = soft_window(*window);
            if !window.can_start_on(*start) {
                return Err(ApiError::invalid(
                    "a week starts on a Monday, and a month on its first day",
                ));
            }
            (Some(window.end(*start)), Some(window))
        }
    };
    task.deadline = due;
    task.deadline_window =
        window.map(|window| LimitedString::new(window.name()).expect("window names are short"));
    Ok(())
}

/// Checks that the task can start before it is due.
fn check_dates(task: &Task) -> Result<(), ApiError> {
    match (task.start_date, task.deadline) {
        (Some(start), Some(due)) => check_start(start, due),
        _ => Ok(()),
    }
}

fn check_start(start: Date, due: Date) -> Result<(), ApiError> {
    if start > due {
        Err(ApiError::invalid("the start date is after the deadline"))
    } else {
        Ok(())
    }
}

fn deadline_view(deadline: Deadline) -> api::Deadline {
    match deadline {
        Deadline::Hard(date) => api::Deadline::Hard { date },
        Deadline::Soft { window, start } => api::Deadline::Soft {
            window: match window {
                SoftWindow::Day => api::SoftWindow::Day,
                SoftWindow::ThreeDays => api::SoftWindow::ThreeDays,
                SoftWindow::Week => api::SoftWindow::Week,
                SoftWindow::Month => api::SoftWindow::Month,
            },
            start,
        },
    }
}

fn soft_window(window: api::SoftWindow) -> SoftWindow {
    match window {
        api::SoftWindow::Day => SoftWindow::Day,
        api::SoftWindow::ThreeDays => SoftWindow::ThreeDays,
        api::SoftWindow::Week => SoftWindow::Week,
        api::SoftWindow::Month => SoftWindow::Month,
    }
}
