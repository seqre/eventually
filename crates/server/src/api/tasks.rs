//! Tasks: creating, editing, moving, closing, reopening and deleting them, with their effort,
//! deadlines and start dates (T1–T5, T8, T9, T16, K1, K4, K6, K8), their sub-tasks (T6, T7, K2, K3), their place in
//! the category's order (C4, O1, O2, O4), who they are assigned to (S6, P11), how they recur
//! (T12–T15), and quick-add (A5).

use std::collections::HashSet;

use cot::auth::Auth;
use cot::db::{Auto, Database, DatabaseBackend, ForeignKey, LimitedString, Model, query};
use cot::json::Json;
use cot::request::extractors::{Path, State, UrlQuery};
use eventually_api as api;
use eventually_core::Clock;
use eventually_core::deadline::{Deadline, SoftWindow};
use eventually_core::effort::{Effort, hours_from_minutes, minutes_from_hours};
use eventually_core::order::Placement;
use eventually_core::quick_add;
use jiff::Timestamp;
use jiff::civil::Date;

use super::responses::{Created, NoContent};
use super::{ClockState, categories, user_id};
use crate::access::{self, Sharing, foreign_key_id};
use crate::accounts;
use crate::api::error::ApiError;
use crate::assignment;
use crate::events::{self, Change};
use crate::models::{Category, Event, Task};
use crate::ranking;
use crate::recurrence;
use crate::tree::{self, Tree};
use crate::viewer::Viewer;

/// The API representation of a task, with its effort and time spent rolled up from its
/// sub-tasks and its rank among its siblings (T6, O1).
pub(crate) async fn load_view<DB: DatabaseBackend>(db: DB, task: &Task) -> cot::Result<api::Task> {
    Ok(Tree::around(db, task).await?.view(id_of(task)))
}

/// The task as the user `user_id` sees it, with their effective deadline and pacing (M8, F4):
/// what a response about a single task sends.
pub(crate) async fn personal_view<DB: DatabaseBackend>(
    mut db: DB,
    user_id: i64,
    clock: &dyn Clock,
    task: &Task,
) -> cot::Result<api::Task> {
    let viewer = Viewer::load(&mut db, user_id, clock).await?;
    let tree = Tree::around(&mut db, task).await?;
    Ok(viewer.view(&tree, id_of(task)))
}

fn id_of(task: &Task) -> i64 {
    task.id.expect("stored tasks have an ID")
}

/// A task's own estimate and remaining effort, without its sub-tasks'.
pub(crate) fn effort(task: &Task) -> Effort {
    Effort::from_stored(task.effort, task.remaining_effort)
}

/// Stores the effort on the task.
pub(crate) fn set_effort(task: &mut Task, effort: Effort) {
    task.effort = effort.estimate();
    task.remaining_effort = effort.remaining();
}

/// Whether a list asking for `state` includes the task, on the day `today` (T8, K4); with
/// `upcoming`, open tasks whose start date is still to come are let in too.
fn in_state(
    state: Option<api::TaskStateFilter>,
    upcoming: bool,
    tree: &Tree,
    id: i64,
    today: Date,
) -> bool {
    let open = tree.is_open(id);
    let started = tree.has_started(id, today);
    if upcoming && open && !started {
        return true;
    }
    match state.unwrap_or(api::TaskStateFilter::Open) {
        api::TaskStateFilter::Open => open && started,
        api::TaskStateFilter::Upcoming => open && !started,
        api::TaskStateFilter::Closed => !open,
        api::TaskStateFilter::All => true,
    }
}

/// Lists the tasks of a category, or of its whole subtree (C5): the open ones whose start date
/// has come, unless asked otherwise (T8, K4, V1). Open tasks come in the list's sections (C4): those
/// ranked by a deadline by deadline pressure for the reader (P3), then the ones without, in
/// their category's order and Unranked last, merged across sub-categories as in Whenever (P8).
/// Each is followed by its sub-tasks, ordered among their siblings the same way (T6). Closed
/// tasks follow in the order they were created. Every open task says why it is where it is (P6).
pub(super) async fn list(
    auth: Auth,
    db: Database,
    State(clock): ClockState,
    Path(category_id): Path<i64>,
    UrlQuery(query): UrlQuery<api::TaskListQuery>,
) -> cot::Result<Json<Vec<api::Task>>> {
    let user_id = user_id(&auth)?;
    access::category(&db, user_id, category_id).await?;
    let viewer = Viewer::load(&db, user_id, clock.as_ref()).await?;
    let today = viewer.today();
    let (_, categories) = categories::visible(&db, user_id).await?;
    let ids = if query.subtree {
        categories::subtree(&categories, category_id)
    } else {
        vec![category_id]
    };

    let trees = ranking::trees(&db, &ids).await?;
    let arranged = ranking::arrange(
        &trees,
        |tree, id| in_state(query.state, query.upcoming, tree, id, today),
        &ranking::tree_order(&categories),
        &viewer,
    );
    Ok(Json(arranged.into_list()))
}

/// Lists a task's sub-tasks at any depth (T7), as the task's category lists its tasks: open ones
/// whose start date has come unless asked otherwise, ordered among their siblings, each followed
/// by its own sub-tasks, and closed ones after them, oldest first.
pub(super) async fn sub_tasks(
    auth: Auth,
    db: Database,
    State(clock): ClockState,
    Path(task_id): Path<i64>,
    UrlQuery(query): UrlQuery<api::SubTaskListQuery>,
) -> cot::Result<Json<Vec<api::Task>>> {
    let user_id = user_id(&auth)?;
    let (task, _) = access::task(&db, user_id, task_id).await?;
    let viewer = Viewer::load(&db, user_id, clock.as_ref()).await?;
    let today = viewer.today();

    let trees = ranking::trees(&db, &[foreign_key_id(&task.category)]).await?;
    let below: HashSet<i64> = trees[0].subtree(task_id).into_iter().skip(1).collect();
    let arranged = ranking::arrange(
        &trees,
        |tree, id| below.contains(&id) && in_state(query.state, false, tree, id, today),
        &[],
        &viewer,
    );
    Ok(Json(arranged.into_list()))
}

/// Returns a task, open or closed.
pub(super) async fn get(
    auth: Auth,
    db: Database,
    State(clock): ClockState,
    Path(task_id): Path<i64>,
) -> cot::Result<Json<api::Task>> {
    let user_id = user_id(&auth)?;
    let (task, _) = access::task(&db, user_id, task_id).await?;
    Ok(Json(
        personal_view(&db, user_id, clock.as_ref(), &task).await?,
    ))
}

/// Creates a task, in the Inbox unless a category is given (C2), or as a sub-task of an open task
/// in its category (T7). In a shared category it is unassigned unless a member is given (S6). A
/// recurring task is the first occurrence of its routine (T12).
pub(super) async fn create(
    auth: Auth,
    db: Database,
    State(clock): ClockState,
    Json(request): Json<api::NewTask>,
) -> cot::Result<Created<api::Task>> {
    let user_id = user_id(&auth)?;
    let title = title(&request.title)?;
    let description = description(request.description.as_deref().unwrap_or_default())?;
    let effort = match request.effort {
        Some(hours) => Effort::estimated(estimate(hours)?),
        None => Effort::default(),
    };
    let now = clock.now();

    let mut transaction = db.begin().await?;
    let (_, profile) = accounts::get(&mut transaction, user_id).await?;
    let today = accounts::today(&profile, clock.as_ref());
    let (category, parent) = match (request.parent_id, request.category_id) {
        (Some(parent_id), category_id) => {
            let (parent, category) = access::task(&mut transaction, user_id, parent_id).await?;
            check_parent(&parent, category_id)?;
            (category, Some(ForeignKey::from(&parent)))
        }
        (None, Some(category_id)) => (
            access::category(&mut transaction, user_id, category_id).await?,
            None,
        ),
        (None, None) => (categories::inbox(&mut transaction, user_id).await?, None),
    };
    let sharing = Sharing::around(&mut transaction, &category).await?;
    let assignee = assignment::checked(
        &sharing,
        category.id.expect("stored categories have an ID"),
        request.assignee_id,
    )?;
    let mut task = Task {
        id: Auto::auto(),
        category: ForeignKey::from(&category),
        parent,
        title,
        description,
        deadline: None,
        deadline_window: None,
        start_date: request.start_date,
        effort: None,
        remaining_effort: None,
        position: None,
        unranked_since: None,
        assignee: assignment::user_key(assignee),
        created: now,
        completed: None,
        rejected: None,
        skipped: false,
        recurrence: None,
        occurrence: None,
        keep_assignee: false,
        previous: None,
    };
    set_deadline(&mut task, request.deadline.as_ref())?;
    set_effort(&mut task, effort);
    if let Some(repeat) = &request.recurrence {
        recurrence::set(&mut task, Some(repeat), today)?;
    }
    check_dates(&task)?;
    task.insert(&mut transaction).await?;
    let view = load_view(&mut transaction, &task).await?;
    events::record(
        &mut transaction,
        Some(user_id),
        now,
        Change::created("task.created", "task", view.id, &view),
    )
    .await?;
    let view = personal_view(&mut transaction, user_id, clock.as_ref(), &task).await?;
    transaction.commit().await?;

    Ok(Created(view))
}

/// Checks that a task can become a sub-task of `parent`: it has to be open, and a sub-task is
/// always in its parent's category (T7).
fn check_parent(parent: &Task, category_id: Option<i64>) -> Result<(), ApiError> {
    if !tree::is_open(parent) {
        return Err(ApiError::conflict("the parent task is closed"));
    }
    if category_id.is_some_and(|id| id != foreign_key_id(&parent.category)) {
        return Err(ApiError::invalid(
            "a sub-task is always in its parent's category; leave `category_id` out",
        ));
    }
    Ok(())
}

/// Edits a task, assigns it (S6), makes it a sub-task of another or a top-level task, or moves it
/// to another category with its sub-tasks (T7, T16). A task moved keeps its assignee if they are
/// a member of the new category, and is unassigned otherwise; in a private category it is the
/// owner's.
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
    let tree = Tree::around(&mut transaction, &task).await?;
    let before = tree.view(task_id);
    let (_, profile) = accounts::get(&mut transaction, user_id).await?;
    let today = accounts::today(&profile, clock.as_ref());

    if let Some(new_title) = &request.title {
        task.title = title(new_title)?;
    }
    match &request.description {
        api::Update::Set(text) => task.description = description(text)?,
        api::Update::Clear => task.description = String::new(),
        api::Update::Keep => {}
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
        if before.sub_tasks > 0 {
            return Err(ApiError::conflict(
                "a task with sub-tasks gets its remaining effort from them; set it on a sub-task",
            )
            .into());
        }
        effort
            .set_remaining(minutes(hours)?)
            .map_err(|error| ApiError::invalid(error.to_string()))?;
    }
    set_effort(&mut task, effort);
    match &request.recurrence {
        api::Update::Keep => {}
        _ if !tree::is_open(&task) => {
            return Err(ApiError::conflict("the task is closed, so it can't recur").into());
        }
        api::Update::Set(repeat) => recurrence::set(&mut task, Some(repeat), today)?,
        api::Update::Clear => recurrence::set(&mut task, None, today)?,
    }
    check_dates(&task)?;

    let category = relocate(&mut transaction, user_id, &tree, &mut task, &request).await?;
    let moved = foreign_key_id(&category) != before.category_id;
    let reparented = task.parent.as_ref().map(foreign_key_id) != before.parent_id;
    task.category = category;
    settle_order(
        &mut task,
        before.deadline.is_some(),
        moved || reparented,
        now,
    );
    assign(&mut transaction, &mut task, &request.assignee_id).await?;
    task.update(&mut transaction).await?;
    if moved {
        move_sub_tasks(&mut transaction, user_id, now, &tree, &task).await?;
        let category_id = foreign_key_id(&task.category);
        assignment::settle(&mut transaction, user_id, now, &[category_id]).await?;
        task = query!(Task, $id == task_id)
            .get(&mut transaction)
            .await?
            .expect("the task was just stored");
    }

    let after = load_view(&mut transaction, &task).await?;
    if after != before {
        let action = if moved { "task.moved" } else { "task.updated" };
        events::record(
            &mut transaction,
            Some(user_id),
            now,
            Change::updated(action, "task", task_id, &before, &after),
        )
        .await?;
    }
    let after = personal_view(&mut transaction, user_id, clock.as_ref(), &task).await?;
    transaction.commit().await?;

    Ok(Json(after))
}

/// Assigns the task as the request asks (S6), checking that the assignee can be assigned the
/// tasks of the category the task is going to be in. When the task moves and the request doesn't
/// say, the assignee is settled after the move instead (`assignment::settle`).
async fn assign<DB: DatabaseBackend>(
    mut db: DB,
    task: &mut Task,
    request: &api::Update<i64>,
) -> cot::Result<()> {
    let wanted = match request {
        api::Update::Keep => return Ok(()),
        api::Update::Clear => None,
        api::Update::Set(user_id) => Some(*user_id),
    };
    let category_id = foreign_key_id(&task.category);
    let category = query!(Category, $id == category_id)
        .get(&mut db)
        .await?
        .expect("the task's category exists");
    let sharing = Sharing::around(&mut db, &category).await?;
    if wanted.is_none() && !sharing.is_shared(category_id) {
        return Err(ApiError::conflict(
            "a task in a private category is its owner's; it can be unassigned only in a shared \
             category",
        )
        .into());
    }
    task.assignee = assignment::user_key(assignment::checked(&sharing, category_id, wanted)?);
    Ok(())
}

/// Sets the parent the request asks for on the task (T7), and returns the category the task is
/// going to be in: its new parent's, the one asked for, or its own.
async fn relocate<DB: DatabaseBackend>(
    mut db: DB,
    user_id: i64,
    tree: &Tree,
    task: &mut Task,
    request: &api::UpdateTask,
) -> cot::Result<ForeignKey<Category>> {
    let task_id = id_of(task);
    Ok(match request.parent_id {
        api::Update::Set(parent_id) => {
            if tree.subtree(task_id).contains(&parent_id) {
                return Err(ApiError::invalid(
                    "a task can't be a sub-task of itself or of one of its sub-tasks",
                )
                .into());
            }
            let (parent, _) = access::task(&mut db, user_id, parent_id).await?;
            check_parent(&parent, request.category_id)?;
            task.parent = Some(ForeignKey::from(&parent));
            parent.category
        }
        api::Update::Clear => {
            task.parent = None;
            match request.category_id {
                Some(id) => ForeignKey::from(&access::category(&mut db, user_id, id).await?),
                None => task.category.clone(),
            }
        }
        api::Update::Keep => match request.category_id {
            Some(id) => {
                let category = access::category(&mut db, user_id, id).await?;
                if task.parent.is_some() && id != foreign_key_id(&task.category) {
                    return Err(ApiError::invalid(
                        "a sub-task moves with its parent; to move it on its own, take it out \
                         of its parent with `parent_id: null`",
                    )
                    .into());
                }
                ForeignKey::from(&category)
            }
            None => task.category.clone(),
        },
    })
}

/// Completes an open task (K1). A task with open sub-tasks can be completed only together with
/// them (K2, K3). Completing a recurring task makes its next occurrence (T13, T14).
pub(super) async fn complete(
    auth: Auth,
    db: Database,
    State(clock): ClockState,
    Path(task_id): Path<i64>,
    UrlQuery(query): UrlQuery<api::SubTasksQuery>,
) -> cot::Result<Json<api::Task>> {
    let closing = Closing::Complete;
    close(
        &db,
        user_id(&auth)?,
        clock.as_ref(),
        task_id,
        closing,
        query,
    )
    .await
}

/// Rejects an open task: it won't be done, but it keeps its history (K1). A task with open
/// sub-tasks can be rejected only together with them (K3). Rejecting a recurring task ends its
/// routine: no next occurrence comes (T12).
pub(super) async fn reject(
    auth: Auth,
    db: Database,
    State(clock): ClockState,
    Path(task_id): Path<i64>,
    UrlQuery(query): UrlQuery<api::SubTasksQuery>,
) -> cot::Result<Json<api::Task>> {
    let closing = Closing::Reject;
    close(
        &db,
        user_id(&auth)?,
        clock.as_ref(),
        task_id,
        closing,
        query,
    )
    .await
}

/// Skips the open occurrence of a recurring task with its open sub-tasks, even one that hasn't
/// appeared yet: it isn't done, and the next occurrence comes as if it had been (T12, T14).
pub(super) async fn skip(
    auth: Auth,
    db: Database,
    State(clock): ClockState,
    Path(task_id): Path<i64>,
) -> cot::Result<Json<api::Task>> {
    let query = api::SubTasksQuery {
        with_sub_tasks: true,
    };
    close(
        &db,
        user_id(&auth)?,
        clock.as_ref(),
        task_id,
        Closing::Skip,
        query,
    )
    .await
}

/// Takes back closing a task (K8): it is open again, with the sub-tasks that closed together with
/// it, and the next occurrence that closing it made is gone. Sub-tasks closed before it stay
/// closed. A sub-task of a closed task can't be reopened on its own, and neither can an occurrence
/// whose next one has changed since, as that would lose the change.
pub(super) async fn reopen(
    auth: Auth,
    db: Database,
    State(clock): ClockState,
    Path(task_id): Path<i64>,
) -> cot::Result<Json<api::Task>> {
    let user_id = user_id(&auth)?;
    let now = clock.now();
    let mut transaction = db.begin().await?;
    let (task, category) = access::task(&mut transaction, user_id, task_id).await?;
    let before = Tree::around(&mut transaction, &task).await?;
    if before.is_open(task_id) {
        return Err(ApiError::conflict("the task is already open").into());
    }
    if task
        .parent
        .as_ref()
        .is_some_and(|parent| !before.is_open(foreign_key_id(parent)))
    {
        return Err(ApiError::conflict("the task's parent is closed: reopen that first").into());
    }
    remove_next_occurrence(&mut transaction, user_id, now, &task).await?;

    let reopened = closed_with(&before, &task);
    for &id in &reopened {
        let mut task = before.task(id).clone();
        task.completed = None;
        task.rejected = None;
        task.skipped = false;
        task.update(&mut transaction).await?;
    }
    let after = Tree::around(&mut transaction, &task).await?;
    for &id in &reopened {
        events::record(
            &mut transaction,
            Some(user_id),
            now,
            Change::updated(
                "task.reopened",
                "task",
                id,
                &before.view(id),
                &after.view(id),
            ),
        )
        .await?;
    }
    // whoever it was assigned to may have left the category since
    let category_id = category.id.expect("stored categories have an ID");
    assignment::settle(&mut transaction, user_id, now, &[category_id]).await?;
    let task = query!(Task, $id == task_id)
        .get(&mut transaction)
        .await?
        .expect("the task was just stored");
    let view = personal_view(&mut transaction, user_id, clock.as_ref(), &task).await?;
    transaction.commit().await?;

    Ok(Json(view))
}

/// The closed `task` and the sub-tasks that closed together with it, parents first.
fn closed_with(tree: &Tree, task: &Task) -> Vec<i64> {
    let mut closed = vec![id_of(task)];
    for id in tree.subtree(id_of(task)).into_iter().skip(1) {
        let below = tree.task(id);
        let closed_together = below.completed == task.completed && below.rejected == task.rejected;
        let parent = below.parent.as_ref().map(foreign_key_id);
        if closed_together && parent.is_some_and(|parent| closed.contains(&parent)) {
            closed.push(id);
        }
    }
    closed
}

/// Moves the day a closed task was closed to an earlier one, or back to today, with the sub-tasks
/// that closed together with it (K9). A completed or skipped occurrence of a recurring task takes
/// its next occurrence along, which is made again for the new day unless it has changed since. A
/// sub-task of a closed task moves with its parent.
pub(super) async fn closed_on(
    auth: Auth,
    db: Database,
    State(clock): ClockState,
    Path(task_id): Path<i64>,
    Json(request): Json<api::ClosedOn>,
) -> cot::Result<Json<api::Task>> {
    let user_id = user_id(&auth)?;
    let now = clock.now();
    let mut transaction = db.begin().await?;
    let (_, profile) = accounts::get(&mut transaction, user_id).await?;
    let moment = accounts::moment_on(&profile, clock.as_ref(), request.on)?;
    let (task, category) = access::task(&mut transaction, user_id, task_id).await?;
    let before = Tree::around(&mut transaction, &task).await?;
    let Some(closed) = task.completed.or(task.rejected) else {
        return Err(ApiError::conflict("the task is open").into());
    };
    if task
        .parent
        .as_ref()
        .is_some_and(|parent| !before.is_open(foreign_key_id(parent)))
    {
        return Err(ApiError::conflict("the task's parent is closed: move that one's day").into());
    }
    if accounts::days_of(&profile).date_of(closed) == request.on {
        let view = personal_view(&mut transaction, user_id, clock.as_ref(), &task).await?;
        return Ok(Json(view));
    }

    let moved = closed_with(&before, &task);
    for &id in &moved {
        let mut task = before.task(id).clone();
        if task.completed.is_some() {
            task.completed = Some(moment);
        } else {
            task.rejected = Some(moment);
        }
        task.update(&mut transaction).await?;
    }
    let after = Tree::around(&mut transaction, &task).await?;
    for &id in &moved {
        events::record(
            &mut transaction,
            Some(user_id),
            now,
            Change::updated(
                "task.close_moved",
                "task",
                id,
                &before.view(id),
                &after.view(id),
            ),
        )
        .await?;
    }
    if task.recurrence.is_some() && (task.completed.is_some() || task.skipped) {
        let sharing = Sharing::around(&mut transaction, &category).await?;
        let day = request.on;
        move_next_occurrence(
            &mut transaction,
            user_id,
            now,
            &after,
            &sharing,
            task_id,
            day,
        )
        .await?;
    }
    let task = query!(Task, $id == task_id)
        .get(&mut transaction)
        .await?
        .expect("the task was just stored");
    let view = personal_view(&mut transaction, user_id, clock.as_ref(), &task).await?;
    transaction.commit().await?;

    Ok(Json(view))
}

/// Makes the next occurrence of the closed occurrence `id` again, for having been closed on `day`,
/// unless it would land on the same day as it does.
async fn move_next_occurrence<DB: DatabaseBackend>(
    mut db: DB,
    user_id: i64,
    now: Timestamp,
    tree: &Tree,
    sharing: &Sharing,
    id: i64,
    day: Date,
) -> cot::Result<()> {
    let task = tree.task(id);
    let schedule = recurrence::schedule(task).expect("only recurring tasks recur");
    let occurrence = task.occurrence.expect("recurring tasks have an occurrence");
    let previous = Some(ForeignKey::from(task));
    let next = query!(Task, $previous == previous).get(&mut db).await?;
    if next.is_some_and(|next| next.occurrence == Some(schedule.next(occurrence, day))) {
        return Ok(());
    }
    remove_next_occurrence(&mut db, user_id, now, task).await?;
    recurrence::next_occurrence(&mut db, user_id, now, day, tree, id, sharing).await?;
    Ok(())
}

/// Deletes the occurrence that closing `task` made, if it did, as part of reopening it, unless
/// the occurrence or a sub-task of it has changed since it was made.
async fn remove_next_occurrence<DB: DatabaseBackend>(
    mut db: DB,
    user_id: i64,
    now: Timestamp,
    task: &Task,
) -> cot::Result<()> {
    let previous = Some(ForeignKey::from(task));
    let Some(next) = query!(Task, $previous == previous).get(&mut db).await? else {
        return Ok(());
    };
    let tree = Tree::around(&mut db, &next).await?;
    for id in tree.subtree(id_of(&next)) {
        let events = query!(Event, $entity_id == id).all(&mut db).await?;
        if events
            .iter()
            .any(|event| event.entity == "task" && event.action != "task.recurred")
        {
            return Err(ApiError::conflict(
                "the next occurrence has changed since, so this one can't be reopened",
            )
            .into());
        }
    }
    delete_task(&mut db, user_id, now, next).await
}

/// Claims an open, unassigned task of a shared category: assigns it to the user (P11).
pub(super) async fn claim(
    auth: Auth,
    db: Database,
    State(clock): ClockState,
    Path(task_id): Path<i64>,
) -> cot::Result<Json<api::Task>> {
    let user_id = user_id(&auth)?;
    let now = clock.now();
    let mut transaction = db.begin().await?;
    let (mut task, category) = access::task(&mut transaction, user_id, task_id).await?;
    if !tree::is_open(&task) {
        return Err(ApiError::conflict("the task is closed").into());
    }
    let sharing = Sharing::around(&mut transaction, &category).await?;
    let category_id = foreign_key_id(&task.category);
    if !sharing.is_shared(category_id) {
        return Err(ApiError::conflict("only tasks of shared categories can be claimed").into());
    }
    match assignment::of(&task) {
        Some(assignee) if assignee == user_id => {}
        Some(_) => {
            return Err(ApiError::conflict("the task is already assigned to someone else").into());
        }
        None => {
            let before = load_view(&mut transaction, &task).await?;
            task.assignee = assignment::user_key(Some(user_id));
            task.update(&mut transaction).await?;
            let after = load_view(&mut transaction, &task).await?;
            events::record(
                &mut transaction,
                Some(user_id),
                now,
                Change::updated("task.claimed", "task", task_id, &before, &after),
            )
            .await?;
        }
    }
    let view = personal_view(&mut transaction, user_id, clock.as_ref(), &task).await?;
    transaction.commit().await?;
    Ok(Json(view))
}

/// Deletes a task (K6). A task with sub-tasks can be deleted only together with them.
pub(super) async fn delete(
    auth: Auth,
    db: Database,
    State(clock): ClockState,
    Path(task_id): Path<i64>,
    UrlQuery(query): UrlQuery<api::SubTasksQuery>,
) -> cot::Result<NoContent> {
    let user_id = user_id(&auth)?;

    let mut transaction = db.begin().await?;
    let (task, _) = access::task(&mut transaction, user_id, task_id).await?;
    let tree = Tree::of_category(&mut transaction, &task.category).await?;
    let sub_tasks = tree.subtree(task_id).len() - 1;
    if sub_tasks > 0 && !query.with_sub_tasks {
        return Err(ApiError::conflict(format!(
            "the task has {}: delete them with it with `with_sub_tasks=true`",
            count(sub_tasks, "sub-task")
        ))
        .into());
    }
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
    let assignee_id = match &parsed.assignee {
        Some(name) => Some(tagged_assignee(&db, user_id, category_id, name).await?),
        None => None,
    };

    Ok(Json(api::NewTask {
        title: parsed.title,
        description: None,
        category_id,
        deadline: parsed.deadline.map(deadline_view),
        parent_id: None,
        start_date: parsed.start,
        effort: parsed.effort.map(hours_from_minutes),
        assignee_id,
        recurrence: parsed.recurrence.map(|schedule| api::NewRecurrence {
            schedule: recurrence::view(schedule),
            keep_assignee: false,
        }),
    }))
}

/// Works out when a schedule's occurrences would land, for the user, before it is saved (T12,
/// T14).
pub(super) async fn preview_schedule(
    auth: Auth,
    db: Database,
    State(clock): ClockState,
    Json(request): Json<api::SchedulePreview>,
) -> cot::Result<Json<api::ScheduleDates>> {
    let user_id = user_id(&auth)?;
    let (_, profile) = accounts::get(&db, user_id).await?;
    let today = accounts::today(&profile, clock.as_ref());
    let schedule = recurrence::from_view(&request.schedule)?;
    let occurrence = request
        .occurrence
        .or(request.start_date)
        .unwrap_or_else(|| schedule.first_occurrence(today, request.due));
    let mut upcoming = Vec::new();
    let mut last = occurrence;
    for _ in 0..3 {
        last = schedule.next(last, last);
        upcoming.push(last);
    }
    Ok(Json(api::ScheduleDates {
        occurrence,
        next: schedule.next(occurrence, today),
        upcoming,
    }))
}

/// Finds who a quick-add `@name` refers to: `@me` is the user, and any other name the username,
/// regardless of case, of the owner or a member of the category the task goes to (S6).
async fn tagged_assignee(
    db: &Database,
    user_id: i64,
    category_id: Option<i64>,
    name: &str,
) -> cot::Result<i64> {
    let category = match category_id {
        Some(category_id) => access::category(db, user_id, category_id).await?,
        None => categories::inbox(db, user_id).await?,
    };
    if name.eq_ignore_ascii_case("me") {
        return Ok(user_id);
    }
    let id = category.id.expect("stored categories have an ID");
    let sharing = Sharing::around(db, &category).await?;
    let candidates = sharing.owner(id).into_iter().chain(
        sharing
            .members(id)
            .into_iter()
            .map(|membership| foreign_key_id(&membership.user)),
    );
    for candidate in candidates {
        let (user, _) = accounts::get(db, candidate).await?;
        if user.username().to_lowercase() == name.to_lowercase() {
            return Ok(candidate);
        }
    }
    let message = if sharing.is_shared(id) {
        format!("@{name} isn't a member of {}", category.name)
    } else {
        format!(
            "{} isn't shared, so its tasks are its owner's; share it to assign @{name}",
            category.name
        )
    };
    Err(ApiError::invalid(message).into())
}

/// Finds the category a quick-add tag such as `university/course-x` refers to: the last segment
/// names the category, and the ones before it name its parents, nearest last.
async fn tagged_category(db: &Database, user_id: i64, path: &[String]) -> cot::Result<i64> {
    let (_, categories) = categories::visible(db, user_id).await?;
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Closing {
    Complete,
    Reject,
    Skip,
}

/// Closes an open task, and its open sub-tasks the same way when asked to (K2, K3), the deepest
/// first. A recurring task that is completed or skipped makes its next occurrence (T13, T14).
async fn close(
    db: &Database,
    user_id: i64,
    clock: &dyn Clock,
    task_id: i64,
    closing: Closing,
    query: api::SubTasksQuery,
) -> cot::Result<Json<api::Task>> {
    let now = clock.now();
    let mut transaction = db.begin().await?;
    let (task, category) = access::task(&mut transaction, user_id, task_id).await?;
    let before = Tree::around(&mut transaction, &task).await?;
    if !before.is_open(task_id) {
        return Err(ApiError::conflict("the task is already closed").into());
    }
    let recurs = task.recurrence.is_some();
    if closing == Closing::Skip && !recurs {
        return Err(ApiError::conflict(
            "only an occurrence of a recurring task can be skipped; reject a one-off task instead",
        )
        .into());
    }
    let mut closed: Vec<i64> = before
        .subtree(task_id)
        .into_iter()
        .filter(|&id| before.is_open(id))
        .collect();
    let open_below = closed.len() - 1;
    if open_below > 0 && !query.with_sub_tasks {
        let open_below = count(open_below, "open sub-task");
        return Err(ApiError::conflict(match closing {
            Closing::Complete => format!(
                "the task has {open_below}, and it can be completed only once they are closed: \
                 close them first, or complete them with it with `with_sub_tasks=true`"
            ),
            Closing::Reject | Closing::Skip => {
                format!("the task has {open_below}: reject them with it with `with_sub_tasks=true`")
            }
        })
        .into());
    }

    // sub-tasks before their parents
    closed.reverse();
    for &id in &closed {
        let mut task = before.task(id).clone();
        match closing {
            Closing::Complete => task.completed = Some(now),
            Closing::Reject => task.rejected = Some(now),
            Closing::Skip => {
                task.rejected = Some(now);
                task.skipped = true;
            }
        }
        task.update(&mut transaction).await?;
    }
    super::timer::on_close(&mut transaction, &closed, closing == Closing::Complete, now).await?;
    let action = match closing {
        Closing::Complete => "task.completed",
        Closing::Reject => "task.rejected",
        Closing::Skip => "task.skipped",
    };
    let closed_tree = Tree::around(&mut transaction, &task).await?;
    for &id in &closed {
        events::record(
            &mut transaction,
            Some(user_id),
            now,
            Change::updated(action, "task", id, &before.view(id), &closed_tree.view(id)),
        )
        .await?;
    }
    let viewer = Viewer::load(&mut transaction, user_id, clock).await?;
    if recurs && closing != Closing::Reject {
        let sharing = Sharing::around(&mut transaction, &category).await?;
        recurrence::next_occurrence(
            &mut transaction,
            user_id,
            now,
            viewer.today(),
            &closed_tree,
            task_id,
            &sharing,
        )
        .await?;
    }
    let after = Tree::around(&mut transaction, &task).await?;
    transaction.commit().await?;

    Ok(Json(viewer.view(&after, task_id)))
}

/// Deletes a task with its sub-tasks at any depth and records it, as part of a larger change.
/// Their check-ins go with them.
pub(super) async fn delete_task<DB: DatabaseBackend>(
    mut db: DB,
    user_id: i64,
    now: Timestamp,
    task: Task,
) -> cot::Result<()> {
    let tree = Tree::around(&mut db, &task).await?;
    // sub-tasks before their parents
    for id in tree.subtree(id_of(&task)).into_iter().rev() {
        let view = tree.view(id);
        query!(Task, $id == id).delete(&mut db).await?;
        events::record(
            &mut db,
            Some(user_id),
            now,
            Change::deleted("task.deleted", "task", id, &view),
        )
        .await?;
    }
    Ok(())
}

/// Moves a task with its sub-tasks to another category and records it, as part of a larger
/// change (T16).
pub(super) async fn move_task<DB: DatabaseBackend>(
    mut db: DB,
    user_id: i64,
    now: Timestamp,
    mut task: Task,
    target: &Category,
) -> cot::Result<()> {
    let tree = Tree::around(&mut db, &task).await?;
    let id = id_of(&task);
    let before = tree.view(id);
    task.category = ForeignKey::from(target);
    settle_order(&mut task, before.deadline.is_some(), true, now);
    task.update(&mut db).await?;
    move_sub_tasks(&mut db, user_id, now, &tree, &task).await?;
    let after = load_view(&mut db, &task).await?;
    events::record(
        &mut db,
        Some(user_id),
        now,
        Change::updated("task.moved", "task", id, &before, &after),
    )
    .await?;
    assignment::settle(&mut db, user_id, now, &[target.id.expect("stored")]).await
}

/// Moves the sub-tasks of `task`, at any depth, into the category it was just moved to, and
/// records it (T7, T16). `before` is the tree the task was in. They keep their places among
/// their siblings.
async fn move_sub_tasks<DB: DatabaseBackend>(
    mut db: DB,
    user_id: i64,
    now: Timestamp,
    before: &Tree,
    task: &Task,
) -> cot::Result<()> {
    let below: Vec<i64> = before.subtree(id_of(task)).into_iter().skip(1).collect();
    for &id in &below {
        let mut sub_task = before.task(id).clone();
        sub_task.category = task.category.clone();
        sub_task.update(&mut db).await?;
    }
    let after = Tree::around(&mut db, task).await?;
    for &id in &below {
        events::record(
            &mut db,
            Some(user_id),
            now,
            Change::updated("task.moved", "task", id, &before.view(id), &after.view(id)),
        )
        .await?;
    }
    Ok(())
}

/// Places an open task without a deadline in its category's order, or a sub-task among its
/// parent's sub-tasks: first, before or after another task, tied with one, or back in Unranked
/// (O1, O2, O4).
pub(super) async fn place(
    auth: Auth,
    db: Database,
    State(clock): ClockState,
    Path(task_id): Path<i64>,
    Json(request): Json<api::Place>,
) -> cot::Result<Json<api::Task>> {
    let user_id = user_id(&auth)?;
    let now = clock.now();

    let mut transaction = db.begin().await?;
    let (mut task, _) = access::task(&mut transaction, user_id, task_id).await?;
    if !tree::is_open(&task) {
        return Err(ApiError::conflict("the task is closed").into());
    }
    if task.deadline.is_some() {
        return Err(ApiError::conflict(
            "a task with a deadline is ranked by its deadline; remove the deadline to place it",
        )
        .into());
    }
    let tree = Tree::around(&mut transaction, &task).await?;
    if tree.is_dated(task_id) {
        return Err(ApiError::conflict(
            "the task is ranked by the deadline of one of its sub-tasks, so it can't be placed \
             until that sub-task is closed or loses its deadline",
        )
        .into());
    }
    let before = tree.view(task_id);
    let parent = before.parent_id;
    // the order the task is placed into, without the task itself
    let rest = tree.order_without(parent, task_id);

    let other_id = match request {
        api::Place::Before { task_id: other }
        | api::Place::After { task_id: other }
        | api::Place::TieWith { task_id: other } => Some(other),
        api::Place::First | api::Place::Unranked => None,
    };
    let other = match other_id {
        Some(other_id) => {
            Some(placed_key(&mut transaction, user_id, &tree, task_id, other_id).await?)
        }
        None => None,
    };
    let current = task.position.as_deref();
    let position = match (request, other.as_deref()) {
        (api::Place::Unranked, _) => None,
        (api::Place::Before { .. }, Some(key)) => Some(rest.place(current, Placement::Before(key))),
        (api::Place::After { .. }, Some(key)) => Some(rest.place(current, Placement::After(key))),
        (api::Place::TieWith { .. }, Some(key)) => {
            Some(rest.place(current, Placement::TieWith(key)))
        }
        _ => Some(rest.place(current, Placement::First)),
    };
    if position == task.position {
        let viewer = Viewer::load(&mut transaction, user_id, clock.as_ref()).await?;
        return Ok(Json(viewer.view(&tree, task_id)));
    }

    task.position = position;
    if task.position.is_none() {
        task.unranked_since = Some(now);
    }
    task.update(&mut transaction).await?;
    let after = load_view(&mut transaction, &task).await?;
    events::record(
        &mut transaction,
        Some(user_id),
        now,
        Change::updated("task.placed", "task", task_id, &before, &after),
    )
    .await?;
    let after = personal_view(&mut transaction, user_id, clock.as_ref(), &task).await?;
    transaction.commit().await?;

    Ok(Json(after))
}

/// The key of the task a placement is relative to, which must be another task in the same
/// order: a top-level task of the same category, or a sub-task of the same parent.
async fn placed_key<DB: DatabaseBackend>(
    db: DB,
    user_id: i64,
    tree: &Tree,
    task_id: i64,
    other_id: i64,
) -> cot::Result<String> {
    if task_id == other_id {
        return Err(ApiError::invalid("a task can't be placed relative to itself").into());
    }
    let parent = tree.task(task_id).parent.as_ref().map(foreign_key_id);
    let key = tree
        .children(parent)
        .contains(&other_id)
        .then(|| tree.task(other_id))
        .filter(|other| tree::is_open(other) && !tree.is_dated(other_id))
        .and_then(|other| other.position.clone());
    if let Some(key) = key {
        return Ok(key);
    }
    // a task the user can't see is missing, not out of the order
    access::task(db, user_id, other_id).await?;
    let order = if parent.is_some() {
        "this task's parent's sub-tasks' order"
    } else {
        "this category's order"
    };
    Err(ApiError::invalid(format!("task {other_id} isn't in {order}")).into())
}

/// Keeps the task's place in the order right after its deadline or category changed (O4): a
/// task with a deadline leaves the order, one that loses its deadline goes into Unranked, and one
/// moved to another category starts in that category's Unranked.
fn settle_order(task: &mut Task, had_deadline: bool, moved: bool, now: Timestamp) {
    if task.deadline.is_some() || moved {
        task.position = None;
    }
    if task.deadline.is_none() && (had_deadline || moved) {
        task.unranked_since = Some(now);
    }
}

/// "1 sub-task", "2 sub-tasks".
fn count(count: usize, noun: &str) -> String {
    match count {
        1 => format!("1 {noun}"),
        count => format!("{count} {noun}s"),
    }
}

fn title(title: &str) -> Result<String, ApiError> {
    let title = title.trim();
    if title.is_empty() {
        Err(ApiError::invalid("the title can't be empty"))
    } else {
        Ok(title.to_owned())
    }
}

/// The most characters a task's description can have (T17).
const MAX_DESCRIPTION_LENGTH: usize = 20_000;

/// The notes of a task (T17): the Markdown as written, without the blank lines around it, which
/// keeps the indent of its first line; empty for none.
fn description(text: &str) -> Result<String, ApiError> {
    let text = text.trim_end();
    let blank_lines = text
        .split_inclusive('\n')
        .take_while(|line| line.trim().is_empty())
        .map(str::len)
        .sum::<usize>();
    let text = &text[blank_lines..];
    if text.chars().count() > MAX_DESCRIPTION_LENGTH {
        Err(ApiError::invalid(format!(
            "a description can be at most {MAX_DESCRIPTION_LENGTH} characters long"
        )))
    } else {
        Ok(text.to_owned())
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
pub(crate) fn deadline(task: &Task) -> Option<Deadline> {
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

/// Sets or removes the deadline a request asks for.
fn set_deadline(task: &mut Task, deadline: Option<&api::Deadline>) -> Result<(), ApiError> {
    let deadline = match deadline {
        None => None,
        Some(api::Deadline::Hard { date }) => Some(Deadline::Hard(*date)),
        Some(api::Deadline::Soft { window, start }) => {
            let window = soft_window(*window);
            if !window.can_start_on(*start) {
                return Err(ApiError::invalid(
                    "a week starts on a Monday, and a month on its first day",
                ));
            }
            Some(Deadline::Soft {
                window,
                start: *start,
            })
        }
    };
    set_deadline_to(task, deadline);
    Ok(())
}

/// Sets or removes the task's deadline. A soft deadline is stored as its last day and its window.
pub(crate) fn set_deadline_to(task: &mut Task, deadline: Option<Deadline>) {
    task.deadline = deadline.map(Deadline::due);
    task.deadline_window = deadline.and_then(|deadline| match deadline {
        Deadline::Hard(_) => None,
        Deadline::Soft { window, .. } => {
            Some(LimitedString::new(window.name()).expect("window names are short"))
        }
    });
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

pub(crate) fn deadline_view(deadline: Deadline) -> api::Deadline {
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
