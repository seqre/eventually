use std::collections::HashSet;

use eventually_api::{
    CheckIn, Deadline, NewRecurrence, NewTask, Task, TaskState, TaskStateFilter, Update, UpdateTask,
};
use jiff::civil::Date;
use leptos::ev::SubmitEvent;
use leptos::html::Button;
use leptos::prelude::Update as _;
use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos_router::NavigateOptions;
use leptos_router::hooks::{use_navigate, use_params_map, use_query_map};

use crate::api::{self, ApiError};
use crate::autosave::{Autosave, AutosaveForm};
use crate::components::check_in::{CheckInChooser, CheckInLogged, Logged, Work, log_work};
use crate::components::closed_line::{self, Closing};
use crate::components::{
    CategorySelect, DeadlineField, DescriptionField, DescriptionSection, EffortField, ErrorLine,
    History, HistoryPlace, Icon, IconName, PacingSection, PageHead, RepeatsField, ServerError,
    TimerActions, TimerMark, TimerStop, tidy_description,
};
use crate::effort;
use crate::format;
use crate::i18n::{t, t_string, use_i18n};
use crate::pages::NotFoundPage;
use crate::pages::task_family::{EffortSplit, Parent, PartOfField, PartOfLine, SubTasksSection};
use crate::state::{AppState, category_name, category_url, date_locale, use_app};
use crate::words::{self, DeadlineText};

/// The fields of the add and edit forms, as signals.
#[derive(Clone, Copy)]
struct Fields {
    title: RwSignal<String>,
    category: RwSignal<Option<i64>>,
    /// The estimate in minutes.
    estimate: RwSignal<Option<i64>>,
    estimate_touched: RwSignal<bool>,
    deadline: RwSignal<Option<Deadline>>,
    /// `YYYY-MM-DD`, or empty for none.
    start: RwSignal<String>,
    /// The task it is a sub-task of (T7).
    part_of: RwSignal<Option<Parent>>,
    /// Who it is assigned to, in a shared category (S6); `None` leaves it up for grabs.
    assignee: RwSignal<Option<i64>>,
    /// How it repeats (T12); `None` for a one-off task.
    recurrence: RwSignal<Option<NewRecurrence>>,
    /// Set while the Repeats field holds a number it can't read.
    recurrence_problem: RwSignal<bool>,
    /// The description, in Markdown (T17); only the add form has it as a field.
    description: RwSignal<String>,
}

impl Fields {
    fn new(task: Option<&Task>) -> Self {
        Self {
            title: RwSignal::new(task.map(|t| t.title.clone()).unwrap_or_default()),
            category: RwSignal::new(task.map(|t| t.category_id)),
            // a parent's own estimate, not its sub-tasks' total (T6)
            estimate: RwSignal::new(task.and_then(|t| t.own_effort).map(effort::minutes)),
            estimate_touched: RwSignal::new(false),
            deadline: RwSignal::new(task.and_then(|t| t.deadline)),
            start: RwSignal::new(
                task.and_then(|t| t.start_date)
                    .map(|date| date.to_string())
                    .unwrap_or_default(),
            ),
            part_of: RwSignal::new(None),
            assignee: RwSignal::new(task.and_then(|t| t.assignee_id)),
            recurrence: RwSignal::new(task.and_then(recurrence_of)),
            recurrence_problem: RwSignal::new(false),
            description: RwSignal::new(String::new()),
        }
    }

    /// Whether the form can't be sent as it is: the start date comes after the deadline, or the
    /// schedule can't be read.
    fn blocked(&self) -> bool {
        self.start_after_deadline().is_some() || self.recurrence_problem.get_untracked()
    }

    /// Whether the chosen category is shared, so the task can be assigned to someone in it.
    fn shared(&self, app: AppState) -> bool {
        self.category
            .get()
            .and_then(|id| app.category(id))
            .is_some_and(|category| category.shared)
    }

    fn start_date(&self) -> Option<Date> {
        self.start.get_untracked().parse().ok()
    }

    /// The day the deadline counts as due, when the start date comes after it.
    fn start_after_deadline(&self) -> Option<Date> {
        let start = self.start.get().parse::<Date>().ok()?;
        let due = due(self.deadline.get()?);
        (start > due).then_some(due)
    }
}

/// How a task recurs, as the form sends it back.
fn recurrence_of(task: &Task) -> Option<NewRecurrence> {
    task.recurrence.as_ref().map(|recurrence| NewRecurrence {
        schedule: recurrence.schedule.clone(),
        keep_assignee: recurrence.keep_assignee,
    })
}

fn due(deadline: Deadline) -> Date {
    match deadline {
        Deadline::Hard { date } => date,
        Deadline::Soft { window, start } => crate::deadline::end(window, start),
    }
}

/// Adding a task with all its fields, at `/tasks/new?category={id}`.
#[component]
pub(crate) fn NewTaskPage() -> impl IntoView {
    let i18n = use_i18n();
    let app = use_app();
    let query = use_query_map();
    let navigate = use_navigate();

    let fields = Fields::new(None);
    fields.category.set(
        query
            .read_untracked()
            .get("category")
            .and_then(|id| id.parse().ok()),
    );
    let error = RwSignal::new(None::<ApiError>);

    // the Inbox, once the categories are loaded, unless a category was given
    Effect::new(move || {
        if fields.category.get_untracked().is_none() {
            fields.category.set(app.inbox_id());
        }
    });

    let add = move |event: SubmitEvent| {
        event.prevent_default();
        if fields.blocked() {
            return;
        }
        let parent_id = fields.part_of.get_untracked().map(|parent| parent.id);
        let task = NewTask {
            title: fields.title.get_untracked().trim().to_owned(),
            description: tidy_description(&fields.description.get_untracked()),
            // a sub-task goes where its parent is
            category_id: fields
                .category
                .get_untracked()
                .filter(|_| parent_id.is_none()),
            parent_id,
            deadline: fields.deadline.get_untracked(),
            start_date: fields.start_date(),
            effort: fields.estimate.get_untracked().map(effort::hours),
            assignee_id: fields
                .assignee
                .get_untracked()
                .filter(|_| fields.shared(app)),
            recurrence: fields.recurrence.get_untracked(),
        };
        let navigate = navigate.clone();
        spawn_local(async move {
            match api::create_task(&task).await {
                Ok(task) => {
                    app.tasks_changed();
                    let url = app
                        .category(task.category_id)
                        .map_or_else(|| "/".to_owned(), |c| category_url(&c));
                    navigate(&url, NavigateOptions::default());
                }
                Err(failure) => error.set(Some(failure)),
            }
        });
    };

    let estimate_hint = Signal::derive(move || {
        Some(match fields.estimate.get() {
            None => t_string!(i18n, task_page.estimate_hint_none).to_owned(),
            Some(_) => t_string!(i18n, task_page.estimate_hint_first).to_owned(),
        })
    });

    view! {
        <PageHead title=Signal::derive(move || t_string!(i18n, task_page.new_title).to_owned())>
            {t!(i18n, task_page.new_lede)}
        </PageHead>
        <form class="form" on:submit=add>
            <TaskFields
                fields
                estimate_hint
                left=None
                excluded=HashSet::new()
                repeats=true
                description=true
            />
            <ErrorLine error />
            <p class="form-actions">
                <button type="submit" class="action">
                    <Icon name=IconName::Plus />
                    {t!(i18n, task_page.add)}
                </button>
            </p>
        </form>
    }
}

/// Editing, moving, closing and deleting a task, and logging work on it, at `/tasks/{id}`.
#[component]
pub(crate) fn TaskPage() -> impl IntoView {
    let params = use_params_map();
    let id = move || {
        params
            .read()
            .get("id")
            .and_then(|id| id.parse::<i64>().ok())
    };
    let task = LocalResource::new(move || {
        let id = id();
        async move {
            match id {
                Some(id) => api::task(id).await.map(Some),
                None => Ok(None),
            }
        }
    });

    move || match task.get() {
        None => None,
        Some(Ok(Some(task))) => Some(view! { <TaskEditor task /> }.into_any()),
        Some(Err(error)) if error.status == 0 => Some(
            view! {
                <PageHead title=Signal::stored(String::new())>
                    <ServerError />
                </PageHead>
            }
            .into_any(),
        ),
        Some(_) => Some(view! { <NotFoundPage /> }.into_any()),
    }
}

#[component]
fn TaskEditor(task: Task) -> impl IntoView {
    let i18n = use_i18n();
    let app = use_app();
    let navigate = use_navigate();
    let today = app.today();
    let locale = date_locale(i18n.get_locale_untracked());

    let id = task.id;
    // the task as last saved, which the form's changes are sent against
    let stored = StoredValue::new(task.clone());
    let saved = RwSignal::new(false);
    // the task as check-ins leave it; the form keeps what was loaded
    let live = RwSignal::new(task.clone());
    let fields = Fields::new(Some(&task));
    let left = RwSignal::new(task.remaining_effort.map(effort::minutes));
    let left_touched = RwSignal::new(false);
    let error = RwSignal::new(None::<ApiError>);
    let confirm_delete = RwSignal::new(false);
    // a task with open sub-tasks closes only with them: whether the question is about rejecting
    let asking = RwSignal::new(None::<bool>);

    // the task and its sub-tasks as the server has them now, after any change on the page
    let fresh = LocalResource::new(move || {
        app.track_tasks();
        api::task(id)
    });
    Effect::new(move || {
        if let Some(Ok(task)) = fresh.get() {
            live.set(task);
        }
    });
    let sub_task_list = LocalResource::new(move || {
        app.track_tasks();
        api::sub_tasks(id, TaskStateFilter::All)
    });
    let sub_tasks =
        Signal::derive(move || sub_task_list.get().and_then(Result::ok).unwrap_or_default());
    // it can't become a sub-task of itself or of one of its own
    let excluded = Signal::derive(move || {
        let mut ids: HashSet<i64> =
            sub_tasks.with(|tasks| tasks.iter().map(|task| task.id).collect());
        ids.insert(id);
        ids
    });
    // the parent, once its title is known
    let part_of_touched = RwSignal::new(false);
    let original_parent = task.parent_id;
    if let Some(parent_id) = original_parent {
        spawn_local(async move {
            if let Ok(parent) = api::task(parent_id).await
                && !part_of_touched.get_untracked()
            {
                fields.part_of.set(Some(Parent {
                    id: parent.id,
                    title: parent.title,
                }));
            }
        });
    }
    Effect::new(move |previous: Option<Option<Parent>>| {
        let now = fields.part_of.get();
        if previous.is_some_and(|previous| previous.is_some() || original_parent.is_none())
            && now.as_ref().map(|parent| parent.id) != original_parent
        {
            part_of_touched.set(true);
        }
        now
    });

    // the list a task is in, where the page goes back to once it is closed or deleted
    let list_url = move |category_id: i64| {
        app.category(category_id)
            .map_or_else(|| "/".to_owned(), |c| category_url(&c))
    };
    let back = {
        let navigate = navigate.clone();
        move |category_id: i64| navigate(&list_url(category_id), NavigateOptions::default())
    };

    // after a check-in or its undo: the figures, the log, and an untouched Left field follow
    let check_ins_version = RwSignal::new(0_u64);
    let refreshed = move |task: Task| {
        if !left_touched.get_untracked() {
            left.set(task.remaining_effort.map(effort::minutes));
        }
        live.set(task);
        check_ins_version.update(|version| *version += 1);
        app.tasks_changed();
    };

    let autosave = Autosave::new(
        move || {
            if fields.blocked() {
                return None;
            }
            let original = stored.get_value();
            let new_title = fields.title.get_untracked().trim().to_owned();
            let estimate = fields.estimate.get_untracked();
            let original_estimate = original.own_effort.map(effort::minutes);
            let deadline = fields.deadline.get_untracked();
            let start = fields.start_date();
            let update = UpdateTask {
                title: (new_title != original.title).then_some(new_title),
                // the description saves itself in its own section
                description: Update::Keep,
                // a sub-task goes where its parent is
                category_id: fields
                    .category
                    .get_untracked()
                    .filter(|c| *c != original.category_id)
                    .filter(|_| fields.part_of.with_untracked(Option::is_none)),
                parent_id: if part_of_touched.get_untracked() {
                    changed(
                        fields.part_of.get_untracked().map(|parent| parent.id),
                        original.parent_id,
                    )
                } else {
                    Update::Keep
                },
                deadline: changed(deadline, original.deadline),
                start_date: changed(start, original.start_date),
                effort: if fields.estimate_touched.get_untracked() {
                    match changed(estimate, original_estimate) {
                        Update::Set(minutes) => Update::Set(effort::hours(minutes)),
                        Update::Clear => Update::Clear,
                        Update::Keep => Update::Keep,
                    }
                } else {
                    Update::Keep
                },
                remaining_effort: left_touched
                    .get_untracked()
                    .then(|| estimate.and(left.get_untracked()))
                    .flatten()
                    .map(effort::hours),
                // only where the field is shown: in a shared category
                assignee_id: if fields.shared(app) {
                    match changed(fields.assignee.get_untracked(), original.assignee_id) {
                        Update::Clear if original.assignee_id.is_none() => Update::Keep,
                        update => update,
                    }
                } else {
                    Update::Keep
                },
                // a closed task keeps how it recurred
                recurrence: match fields.recurrence.get_untracked() {
                    _ if original.state != TaskState::Open => Update::Keep,
                    new if new == recurrence_of(&original) => Update::Keep,
                    Some(new) => Update::Set(new),
                    None => Update::Clear,
                },
            };
            (update != UpdateTask::default()).then_some(update)
        },
        move |update: UpdateTask| async move {
            match api::update_task(id, &update).await {
                Ok(task) => {
                    error.set(None);
                    stored.set_value(task.clone());
                    // what's left may have moved with the estimate
                    left_touched.set(false);
                    left.set(task.remaining_effort.map(effort::minutes));
                    // a new parent may have taken it to another category
                    fields.category.set(Some(task.category_id));
                    live.set(task);
                    saved.set(true);
                    app.tasks_changed();
                    true
                }
                Err(failure) => {
                    error.set(Some(failure));
                    false
                }
            }
        },
    );

    // a recurring task's page goes on to the occurrence that replaced it, which says when it is
    let after_close = {
        let navigate = navigate.clone();
        move |task: Task, closing: Closing, with_sub_tasks: bool| {
            app.tasks_changed();
            let path = page_after_close(app, &task);
            navigate(&path, NavigateOptions::default());
            spawn_local(closed_line::announce(
                app,
                task,
                closing,
                with_sub_tasks,
                path,
            ));
        }
    };

    let close = {
        let after_close = after_close.clone();
        move |reject: bool, with_sub_tasks: bool| {
            let after_close = after_close.clone();
            move |_| {
                // a task with open sub-tasks closes only with them, so the page asks first (K3)
                if live.with_untracked(|task| task.open_sub_tasks > 0) && !with_sub_tasks {
                    confirm_delete.set(false);
                    asking.set(Some(reject));
                    return;
                }
                let after_close = after_close.clone();
                spawn_local(async move {
                    let (closing, result) = if reject {
                        (Closing::Reject, api::reject_task(id, with_sub_tasks).await)
                    } else {
                        (
                            Closing::Complete,
                            api::complete_task(id, with_sub_tasks).await,
                        )
                    };
                    match result {
                        Ok(task) => after_close(task, closing, with_sub_tasks),
                        Err(failure) => error.set(Some(failure)),
                    }
                });
            }
        }
    };

    // skipping takes the open sub-tasks along, so there is nothing to ask (T12)
    let skip = move |_| {
        let after_close = after_close.clone();
        spawn_local(async move {
            match api::skip_task(id).await {
                Ok(task) => after_close(task, Closing::Skip, true),
                Err(failure) => error.set(Some(failure)),
            }
        });
    };

    let delete = {
        let category_id = task.category_id;
        move |_| {
            let back = back.clone();
            spawn_local(async move {
                let with_sub_tasks = live.with_untracked(|task| task.sub_tasks > 0);
                match api::delete_task(id, with_sub_tasks).await {
                    Ok(()) => {
                        app.tasks_changed();
                        back(category_id);
                    }
                    Err(failure) => error.set(Some(failure)),
                }
            });
        }
    };

    let is_open = task.state == TaskState::Open;
    let category_id = task.category_id;
    let category_line = move || {
        let category = app.category(category_id)?;
        let name = category_name(&category);
        Some(view! {
            {t!(i18n, task_page.in_category, <b> = <b />, name)}
            " "
        })
    };
    let added = format::date(app.date_of(task.created), today, locale);
    let closed_on = task
        .closed
        .map(|closed| format::date(app.date_of(closed), today, locale));
    let state_line = match (task.state, closed_on) {
        (TaskState::Completed, Some(on)) => t!(i18n, task_page.completed_on, on).into_any(),
        (TaskState::Rejected, Some(on)) => t!(i18n, task_page.rejected_on, on).into_any(),
        (TaskState::Skipped, Some(on)) => t!(i18n, task_page.skipped_on, on).into_any(),
        _ => t!(i18n, task_page.added_on, on = added).into_any(),
    };
    // how it repeats and which day this occurrence is for, or the occurrence that replaced it
    let repeats_line = task.recurrence.clone().map(|recurrence| {
        if task.state == TaskState::Open {
            let schedule = words::schedule(i18n, &recurrence.schedule);
            let date = format::date(recurrence.occurrence, today, locale);
            view! { {t!(i18n, task_page.repeats_line, <b> = <b />, schedule, date)} " " }.into_any()
        } else {
            view! { <NextOne next_id=recurrence.next_id /> }.into_any()
        }
    });
    let next_hint = task
        .recurrence
        .as_ref()
        .and_then(|recurrence| recurrence.next)
        .filter(|_| is_open)
        .map(|next| {
            let date = format::date(next, today, locale);
            view! { <p>{t!(i18n, task_page.recurring_hint, <b> = <b />, date)}</p> }
        });
    let recurs = task.recurrence.is_some();
    let occurrence = task
        .recurrence
        .as_ref()
        .map(|recurrence| recurrence.occurrence);
    // the deadline, after the reader's own date where their safety margin moves it (M8)
    let due_line = move || {
        let task = live.get();
        let deadline = task.deadline.filter(|_| task.state == TaskState::Open)?;
        let due = move || view! { <DeadlineText deadline today /> };
        Some(match (task.due, task.effective_due) {
            (Some(real), Some(effective)) if effective != real => {
                let date = format::date(effective, today, locale);
                view! { " " {t!(i18n, task_page.due_yours, <b> = <b />, due, date)} }.into_any()
            }
            _ => view! { " " {t!(i18n, task_page.due_line, <b> = <b />, due)} }.into_any(),
        })
    };
    let margin = Signal::derive(move || {
        live.with(|task| match (task.due, task.effective_due) {
            (Some(real), Some(effective)) if effective != real => {
                Some((effective, (real - effective).get_days()))
            }
            _ => None,
        })
    });
    let taken_out = move |task: Task| {
        live.set(task);
        part_of_touched.set(false);
        fields.part_of.set(None);
        app.tasks_changed();
    };

    let estimate_hint = Signal::derive(move || {
        let task = live.get();
        if task.sub_tasks > 0 {
            return Some(t_string!(i18n, sub_tasks.own_estimate_hint).to_owned());
        }
        match (fields.estimate.get(), task.effort, task.remaining_effort) {
            (None, _, _) => Some(t_string!(i18n, task_page.estimate_hint_none).to_owned()),
            (Some(_), None, _) => Some(t_string!(i18n, task_page.estimate_hint_first).to_owned()),
            (Some(new), Some(old), Some(remaining)) if new != effort::minutes(old) => {
                // as the server does it: what's left moves by as much as the estimate
                let moved = (effort::minutes(remaining) + new - effort::minutes(old)).max(0);
                let left = words::amount(i18n, effort::rounded(moved));
                Some(t_string!(i18n, task_page.estimate_hint_moves, left).to_string())
            }
            _ => None,
        }
    });
    // remaining effort only exists on an estimated task (T3)
    // a parent's remaining effort comes from its sub-tasks (T6)
    let left_field = Signal::derive(move || {
        let task = live.get();
        (task.effort.is_some() && task.sub_tasks == 0 && fields.estimate.get().is_some()).then_some(
            LeftField {
                value: left,
                touched: left_touched,
            },
        )
    });

    view! {
        <PageHead title=Signal::derive(move || live.with(|task| task.title.clone())) as_written=true>
            {category_line}
            <AssigneeLine live />
            {repeats_line}
            {state_line}
            {due_line}
        </PageHead>
        <Show when=move || live.with(|task| task.parent_id.is_some())>
            <PartOfLine task=live taken_out=Callback::new(taken_out) />
        </Show>
        <EffortFigures task=live />
        <EffortSplit task=live sub_tasks />
        <Show when=move || is_open && live.with(|task| task.sub_tasks == 0)>
            <WorkedOnIt live refreshed=Callback::new(refreshed) />
        </Show>
        <DescriptionSection
            live
            saved_task=Callback::new(move |task: Task| {
                live.set(task);
                app.tasks_changed();
            })
        />
        {move || {
            let task = live.get();
            view! { <PacingSection pacing=task.pacing due=task.due effective_due=task.effective_due /> }
        }}
        <SubTasksSection task=live sub_tasks />
        <AutosaveForm autosave on:input=move |_| saved.set(false)>
            <TaskFields
                fields
                estimate_hint
                left=Some(left_field)
                excluded
                margin=Some(margin)
                repeats=is_open
                occurrence
            />
            <ErrorLine error />
            <p class="form-message" role="status">
                {move || saved.get().then(|| t!(i18n, task_page.saved, <b> = <b />))}
            </p>
            <p class="form-actions">
                <a class="action" href=move || list_url(live.with(|task| task.category_id))>
                    {move || {
                        let category = live.with(|task| app.category(task.category_id));
                        let name = category.as_ref().map(category_name).unwrap_or_default();
                        t!(i18n, task_page.back, name)
                    }}
                </a>
            </p>
        </AutosaveForm>
        <CheckIns task_id=id version=check_ins_version refreshed=Callback::new(refreshed) />
        <section class="form-section">
            <h2 class="form-section-heading">
                {if is_open {
                    t!(i18n, task_page.close_heading).into_any()
                } else {
                    t!(i18n, task_page.delete_heading).into_any()
                }}
            </h2>
            <p class="form-actions">
                {is_open
                    .then(|| {
                        view! {
                            <button type="button" class="action" on:click=close(false, false)>
                                <Icon name=IconName::Check />
                                {t!(i18n, task_page.complete)}
                            </button>
                            {recurs
                                .then(|| {
                                    view! {
                                        <button type="button" class="action" on:click=skip.clone()>
                                            <Icon name=IconName::Skip />
                                            {t!(i18n, task_page.skip)}
                                        </button>
                                    }
                                })}
                            <button type="button" class="action" on:click=close(true, false)>
                                <Icon name=IconName::Reject />
                                {t!(i18n, task_page.reject)}
                            </button>
                        }
                    })}
                <button
                    type="button"
                    class="action"
                    aria-expanded=move || confirm_delete.get().to_string()
                    on:click=move |_| {
                        asking.set(None);
                        confirm_delete.set(!confirm_delete.get_untracked());
                    }
                >
                    {t!(i18n, task_page.delete)}
                </button>
            </p>
            {next_hint}
            {move || {
                asking
                    .get()
                    .map(|reject| {
                        let open = live.with(|task| task.open_sub_tasks);
                        let title = live.with(|task| task.title.clone());
                        view! {
                            <div class="form-confirm">
                                <p>
                                    {t!(i18n, sub_tasks.open_question, <b> = <b />, title, count = move || open)}
                                </p>
                                <p class="form-actions">
                                    <button type="button" class="action" on:click=close(reject, true)>
                                        {if reject {
                                            view! {
                                                <Icon name=IconName::Reject />
                                                {t!(i18n, sub_tasks.reject_too, count = move || open)}
                                            }
                                                .into_any()
                                        } else {
                                            view! {
                                                <Icon name=IconName::Check />
                                                {t!(i18n, sub_tasks.complete_too, count = move || open)}
                                            }
                                                .into_any()
                                        }}
                                    </button>
                                    <button
                                        type="button"
                                        class="action is-quiet"
                                        on:click=move |_| asking.set(None)
                                    >
                                        {t!(i18n, sub_tasks.cancel)}
                                    </button>
                                </p>
                            </div>
                        }
                    })
            }}
            <Show when=move || confirm_delete.get()>
                <div class="form-confirm">
                    <p>
                        {move || {
                            let count = sub_tasks.with(Vec::len);
                            if count > 0 {
                                t!(i18n, sub_tasks.delete_question, <b> = <b />, count = move || count).into_any()
                            } else {
                                t!(i18n, task_page.delete_question, <b> = <b />).into_any()
                            }
                        }}
                    </p>
                    <p class="form-actions">
                        <button type="button" class="action" on:click=delete.clone()>
                            {t!(i18n, task_page.delete_confirm)}
                        </button>
                        <button
                            type="button"
                            class="action"
                            on:click=move |_| confirm_delete.set(false)
                        >
                            {t!(i18n, task_page.keep)}
                        </button>
                    </p>
                </div>
            </Show>
        </section>
        <TaskHistory id live />
    }
}

/// What happened to the task, read again whenever it changes here (H2).
#[component]
fn TaskHistory(id: i64, live: RwSignal<Task>) -> impl IntoView {
    let i18n = use_i18n();
    let source = Signal::derive(move || {
        live.track();
        api::History::Task(id)
    });
    view! {
        <section class="form-section task-history">
            <h2 class="form-section-heading">{t!(i18n, history.task_heading)}</h2>
            <History source place=HistoryPlace::Task />
        </section>
    }
}

/// `Keep` when `new` is what the task already has.
fn changed<T: PartialEq + Copy>(new: Option<T>, old: Option<T>) -> Update<T> {
    match new {
        _ if new == old => Update::Keep,
        Some(value) => Update::Set(value),
        None => Update::Clear,
    }
}

/// The remaining effort field, offered only on an estimated task.
#[derive(Clone, Copy)]
struct LeftField {
    value: RwSignal<Option<i64>>,
    touched: RwSignal<bool>,
}

/// The task's effort at a glance: left, spent and estimated (T4, T5). Styles:
/// `style/components/effort.css`.
#[component]
fn EffortFigures(task: RwSignal<Task>) -> impl IntoView {
    let i18n = use_i18n();
    let figure = |value: String, unit: String| {
        view! {
            <div class="effort-figure">
                <span class="effort-figure-value">{value}</span>
                <span class="effort-figure-unit">{unit}</span>
            </div>
        }
    };
    move || {
        let task = task.get();
        let spent = figure(
            words::exact(i18n, task.time_spent),
            t_string!(i18n, task_page.figure_spent).to_owned(),
        );
        let figures = match (task.effort, task.remaining_effort) {
            (Some(estimate), Some(left)) => view! {
                {figure(words::rounded(i18n, left), t_string!(i18n, task_page.figure_left).to_owned())}
                {spent}
                {figure(words::rounded(i18n, estimate), t_string!(i18n, task_page.figure_estimated).to_owned())}
            }
            .into_any(),
            _ => view! {
                {spent}
                <div class="effort-figure is-unestimated">
                    <span class="effort-figure-value">
                        <span class="tag">{t!(i18n, effort.no_estimate)}</span>
                    </span>
                </div>
            }
            .into_any(),
        };
        view! { <div class="effort-figures">{figures}</div> }
    }
}

/// Where the task page goes once its task is closed: to the occurrence that replaced it, which
/// says when it is, or back to the list the task is in.
fn page_after_close(app: AppState, task: &Task) -> String {
    match task
        .recurrence
        .as_ref()
        .and_then(|recurrence| recurrence.next_id)
    {
        Some(next) => format!("/tasks/{next}"),
        None => app
            .category(task.category_id)
            .map_or_else(|| "/".to_owned(), |c| category_url(&c)),
    }
}

/// "Worked on it" on the task page, then how long, then what it did with Undo, and the timer
/// beside it, whose Stop opens the same chooser with what it measured (T5).
#[component]
fn WorkedOnIt(live: RwSignal<Task>, refreshed: Callback<Task>) -> impl IntoView {
    let i18n = use_i18n();
    let app = use_app();
    let choosing = RwSignal::new(false);
    let stopping = RwSignal::new(false);
    let busy = RwSignal::new(false);
    let logged = RwSignal::new(None::<Logged>);
    let error = RwSignal::new(None::<ApiError>);
    let id = live.get_untracked().id;

    let worked = NodeRef::<Button>::new();
    let refocus = StoredValue::new(false);
    Effect::new(move || {
        if let Some(button) = worked.get()
            && refocus.get_value()
        {
            refocus.set_value(false);
            let _ = button.focus();
        }
    });

    let log = Callback::new(move |work: Work| {
        busy.set(true);
        spawn_local(async move {
            match log_work(app, id, work).await {
                Ok(new) => {
                    error.set(None);
                    choosing.set(false);
                    stopping.set(false);
                    refreshed.run(new.task.clone());
                    logged.set(Some(new));
                }
                Err(failure) => error.set(Some(failure)),
            }
            busy.set(false);
        });
    });
    let cancel = Callback::new(move |()| {
        refocus.set_value(true);
        choosing.set(false);
        stopping.set(false);
    });
    // completed with the timer's work, the page goes where closing it goes
    let navigate = use_navigate();
    let completed = Callback::new(move |task: Task| {
        stopping.set(false);
        let path = page_after_close(app, &task);
        navigate(&path, NavigateOptions::default());
        path
    });
    let undo = Callback::new(move |()| {
        let Some(last) = logged.get_untracked() else {
            return;
        };
        spawn_local(async move {
            let result = match api::undo_check_in(id, last.check_in.id).await {
                Ok(()) => api::task(id).await,
                Err(failure) => Err(failure),
            };
            match result {
                Ok(task) => {
                    error.set(None);
                    refocus.set_value(true);
                    logged.set(None);
                    refreshed.run(task);
                }
                Err(failure) => error.set(Some(failure)),
            }
        });
    });
    // an undo from the log below makes this line out of date
    Effect::new(move || {
        let spent = live.with(|task| effort::minutes(task.time_spent));
        let stale = |l: &Logged| effort::minutes(l.task.time_spent) != spent;
        if logged.with_untracked(|l| l.as_ref().is_some_and(stale)) {
            logged.set(None);
        }
    });

    view! {
        <div class="effort-act">
            {move || {
                if stopping.get() {
                    view! { <TimerStop task_id=id on_log=log on_cancel=cancel on_completed=completed busy error /> }
                        .into_any()
                } else if choosing.get() {
                    view! { <CheckInChooser on_log=log on_cancel=cancel busy /> }.into_any()
                } else {
                    view! {
                        <p class="effort-actions">
                            <button
                                type="button"
                                class="action"
                                node_ref=worked
                                on:click=move |_| choosing.set(true)
                            >
                                <Icon name=IconName::Clock />
                                {t!(i18n, check_in.worked_on_it)}
                            </button>
                            <TimerActions
                                task_id=id
                                on_stop=Callback::new(move |()| stopping.set(true))
                                error
                            />
                            <TimerMark task_id=id />
                        </p>
                    }
                    .into_any()
                }
            }}
            {move || logged.get().map(|logged| view! { <CheckInLogged logged on_undo=undo /> })}
            <ErrorLine error />
        </div>
    }
}

/// The task's check-ins, newest first; only the latest can be undone (T5). Styles:
/// `style/components/check-ins.css`.
#[component]
fn CheckIns(task_id: i64, version: RwSignal<u64>, refreshed: Callback<Task>) -> impl IntoView {
    let i18n = use_i18n();
    let app = use_app();
    let today = app.today();
    let time_zone = app.time_zone();
    let locale = date_locale(i18n.get_locale_untracked());
    let error = RwSignal::new(None::<ApiError>);

    let check_ins = LocalResource::new(move || {
        version.track();
        api::check_ins(task_id)
    });
    let list = move || check_ins.get().and_then(Result::ok).unwrap_or_default();
    let undo = move |check_in: &CheckIn| {
        let id = check_in.id;
        move |_| {
            spawn_local(async move {
                let result = match api::undo_check_in(task_id, id).await {
                    Ok(()) => api::task(task_id).await,
                    Err(failure) => Err(failure),
                };
                match result {
                    Ok(task) => {
                        error.set(None);
                        refreshed.run(task);
                    }
                    Err(failure) => error.set(Some(failure)),
                }
            });
        }
    };

    let count = move || {
        let list = list();
        if list.is_empty() {
            return None;
        }
        let minutes: i64 = list
            .iter()
            .filter_map(|check_in| check_in.duration)
            .map(effort::minutes)
            .sum();
        let spent = words::amount(i18n, effort::exact(minutes));
        let count = list.len();
        Some(t!(
            i18n,
            task_page.check_ins_count,
            count = move || count,
            spent
        ))
    };
    let items = move || {
        let list = list();
        if list.is_empty() {
            return view! { <li class="check-ins-empty">{t!(i18n, task_page.check_ins_empty)}</li> }
                .into_any();
        }
        list.iter()
            .enumerate()
            .map(|(i, check_in)| {
                let when = format!(
                    "{}, {}",
                    format::date(app.date_of(check_in.at), today, locale),
                    format::time(check_in.at, &time_zone, locale)
                );
                let how_long = match check_in.duration {
                    Some(hours) => view! { <span class="how-long">{words::exact(i18n, hours)}</span> }
                        .into_any(),
                    None => view! {
                        <span class="how-long is-untimed">{t!(i18n, task_page.untimed)}</span>
                    }
                    .into_any(),
                };
                let undo_label = {
                    let when = when.clone();
                    t_string!(i18n, task_page.undo_label, when).to_string()
                };
                let latest = (i == 0).then(|| {
                    view! {
                        <button type="button" class="action" aria-label=undo_label on:click=undo(check_in)>
                            {t!(i18n, task_page.undo)}
                        </button>
                    }
                });
                view! {
                    <li class="check-ins-item">
                        <span class="when">{when}</span>
                        {how_long}
                        <span class="undo-slot">{latest}</span>
                    </li>
                }
            })
            .collect_view()
            .into_any()
    };

    view! {
        <section class="check-ins" aria-labelledby="check-ins-heading">
            <h2 class="check-ins-head">
                <span id="check-ins-heading">{t!(i18n, task_page.check_ins_heading)}</span>
                <span class="count">{count}</span>
            </h2>
            <ol>{items}</ol>
            <ErrorLine error />
        </section>
    }
}

/// The fields shared by adding and editing a task.
#[component]
fn TaskFields(
    fields: Fields,
    estimate_hint: Signal<Option<String>>,
    /// The remaining effort, on the edit form.
    left: Option<Signal<Option<LeftField>>>,
    /// The tasks it can't be a sub-task of: itself and its own sub-tasks.
    #[prop(into)]
    excluded: Signal<HashSet<i64>>,
    /// The reader's own date for the saved deadline and how many days earlier it is, where their
    /// safety margin moves it (M8).
    #[prop(default = None)]
    margin: Option<Signal<Option<(Date, i32)>>>,
    /// Whether the Repeats field is offered: not on a closed task.
    repeats: bool,
    /// The day of the task's current occurrence, for a task that already recurs.
    #[prop(default = None)]
    occurrence: Option<Date>,
    /// Whether the Description field is offered: on the add form, since the task page has a
    /// section of its own for it.
    #[prop(optional)]
    description: bool,
) -> impl IntoView {
    let i18n = use_i18n();
    let app = use_app();
    let today = app.today();
    let locale = date_locale(i18n.get_locale_untracked());
    let categories = Signal::derive(move || app.category_list());

    let left_field = left.map(|left| {
        move || {
            left.get().map(|field| {
                view! {
                    <div id="left">
                        <EffortField
                            name="left"
                            label=Signal::derive(move || t_string!(i18n, task_page.left_label).to_owned())
                            hours_label=Signal::derive(move || t_string!(i18n, task_page.left_hours_label).to_owned())
                            value=field.value
                            touched=field.touched
                            hint=Signal::derive(move || Some(t_string!(i18n, task_page.left_hint).to_owned()))
                        />
                    </div>
                }
            })
        }
    });
    let start_problem = move || {
        fields.start_after_deadline().map(|due| {
            let due = format::date(due, today, locale);
            view! {
                <p class="form-message" id="task-start-problem" role="alert">
                    {t!(i18n, task_page.start_after_deadline, <b> = <b />, due)}
                </p>
            }
        })
    };

    view! {
        <label class="form-field">
            <span class="form-label">{t!(i18n, task_page.title_label)}</span>
            <input class="form-input" type="text" required bind:value=fields.title />
        </label>
        {description.then(|| view! { <DescriptionField value=fields.description /> })}
        <PartOfField value=fields.part_of excluded />
        // a sub-task is always in its parent's category (T7)
        <Show
            when=move || fields.part_of.with(Option::is_none)
            fallback=move || {
                let title = fields.part_of.get().map(|parent| parent.title).unwrap_or_default();
                view! {
                    <p class="form-hint">{t!(i18n, sub_tasks.category_follows, <b> = <b />, title)}</p>
                }
            }
        >
            <div class="form-field">
                <label class="form-label" for="task-category">
                    {t!(i18n, task_page.category_label)}
                </label>
                <CategorySelect id="task-category" value=fields.category categories />
            </div>
        </Show>
        <Show when=move || fields.shared(app)>
            <AssigneeField fields />
        </Show>
        <EffortField
            name="estimate"
            label=Signal::derive(move || t_string!(i18n, task_page.estimate_label).to_owned())
            hours_label=Signal::derive(move || t_string!(i18n, task_page.estimate_hours_label).to_owned())
            value=fields.estimate
            touched=fields.estimate_touched
            allow_none=true
            hint=estimate_hint
        />
        {left_field}
        <div class="form-field">
            <DeadlineField deadline=fields.deadline today />
            {move || {
                margin.and_then(|margin| margin.get()).map(|(date, count)| {
                    let date = format::date(date, today, locale);
                    view! {
                        <span class="form-hint">
                            {t!(i18n, task_page.margin_hint, <b> = <b />, date, count = move || count)}
                        </span>
                    }
                })
            }}
        </div>
        <div class="form-field" class:is-problem=move || fields.start_after_deadline().is_some()>
            <label class="form-label" for="task-start">
                {t!(i18n, task_page.start_label)}
            </label>
            <div class="form-row">
                <input
                    class="form-input"
                    id="task-start"
                    type="date"
                    aria-invalid=move || fields.start_after_deadline().is_some().to_string()
                    aria-describedby="task-start-problem"
                    bind:value=fields.start
                />
                <Show when=move || !fields.start.get().is_empty()>
                    <button type="button" class="action" on:click=move |_| fields.start.set(String::new())>
                        {t!(i18n, task_page.no_start)}
                    </button>
                </Show>
            </div>
            <span class="form-hint">{t!(i18n, task_page.start_hint)}</span>
            {start_problem}
        </div>
        {repeats
            .then(|| {
                // the next occurrence can stay with its assignee only where there are others
                let shared = Signal::derive(move || {
                    fields
                        .shared(app)
                        .then(|| fields.category.get().and_then(|id| app.category(id)))
                        .flatten()
                        .map(|category| category_name(&category))
                });
                view! {
                    <RepeatsField
                        value=fields.recurrence
                        problem=fields.recurrence_problem
                        occurrence
                        start=Signal::derive(move || fields.start.get().parse().ok())
                        due=Signal::derive(move || fields.deadline.get().map(due))
                        shared
                        today
                    />
                }
            })}
    }
}

/// On a closed occurrence of a recurring task: the day of the one that replaced it, and the way to
/// it (T13).
#[component]
fn NextOne(next_id: Option<i64>) -> impl IntoView {
    let i18n = use_i18n();
    let app = use_app();
    let today = app.today();
    let locale = date_locale(i18n.get_locale_untracked());
    let next = LocalResource::new(move || async move {
        match next_id {
            Some(id) => api::task(id).await.ok(),
            None => None,
        }
    });
    move || {
        let task = next.get().flatten()?;
        let date = format::date(task.recurrence?.occurrence, today, locale);
        let href = format!("/tasks/{}", task.id);
        Some(view! {
            {t!(i18n, task_page.next_one, <b> = <b />, date)}
            " "
            <a class="action" href=href>{t!(i18n, task_page.show_next)}</a>
            " "
        })
    }
}

/// Who the task is assigned to, chosen from the members of its shared category (S6).
#[component]
fn AssigneeField(fields: Fields) -> impl IntoView {
    let i18n = use_i18n();
    let app = use_app();
    let members = LocalResource::new(move || {
        let category = fields.category.get();
        async move {
            match category {
                Some(id) => api::members(id).await.unwrap_or_default(),
                None => Vec::new(),
            }
        }
    });
    let options = move || {
        let me = app.user_id();
        members
            .get()
            .unwrap_or_default()
            .into_iter()
            .map(|member| {
                let id = member.user_id;
                let label = if Some(id) == me {
                    t_string!(i18n, assignee.you, name = member.display_name).to_string()
                } else {
                    member.display_name
                };
                view! {
                    <option value=id.to_string() selected=move || fields.assignee.get() == Some(id)>
                        {label}
                    </option>
                }
            })
            .collect_view()
    };
    let category = move || {
        fields
            .category
            .get()
            .and_then(|id| app.category(id))
            .map(|category| category_name(&category))
            .unwrap_or_default()
    };
    view! {
        <div class="form-field">
            <label class="form-label" for="task-assignee">{t!(i18n, assignee.label)}</label>
            <select
                class="form-input"
                id="task-assignee"
                on:change=move |event| fields.assignee.set(event_target_value(&event).parse().ok())
            >
                <option value="" selected=move || fields.assignee.get().is_none()>
                    {t!(i18n, assignee.nobody)}
                </option>
                {options}
            </select>
            <span class="form-hint">{move || t!(i18n, assignee.hint, category = category())}</span>
        </div>
    }
}

/// Under the title of a task in a shared category: who it is for, and the way to claim it while
/// nobody has (P11).
#[component]
fn AssigneeLine(live: RwSignal<Task>) -> impl IntoView {
    let i18n = use_i18n();
    let app = use_app();
    let claimed = RwSignal::new(false);
    let error = RwSignal::new(None::<ApiError>);
    let claim = move |_| {
        let id = live.with_untracked(|task| task.id);
        spawn_local(async move {
            match api::claim_task(id).await {
                Ok(task) => {
                    error.set(None);
                    claimed.set(true);
                    live.set(task);
                    app.tasks_changed();
                }
                Err(failure) => error.set(Some(failure)),
            }
        });
    };
    move || {
        let task = live.get();
        let shared = app.category(task.category_id)?.shared;
        if !shared || task.state != TaskState::Open {
            return None;
        }
        let line = match task.assignee_id {
            None => view! {
                {t!(i18n, assignee.line_nobody)}
                " "
                <button type="button" class="action" on:click=claim>{t!(i18n, assignee.claim)}</button>
            }
            .into_any(),
            Some(id) if Some(id) == app.user_id() && claimed.get() => {
                t!(i18n, assignee.claimed, <b> = <b />).into_any()
            }
            Some(id) if Some(id) == app.user_id() => t!(i18n, assignee.line_you, <b> = <b />).into_any(),
            Some(id) => {
                let name = app.person_name(id).unwrap_or_default();
                t!(i18n, assignee.line_person, <b> = <b />, name).into_any()
            }
        };
        // inside the line under the title, so not a paragraph of its own
        let problem = error.get().map(|error| {
            view! { " " <span role="alert">{error.detail.unwrap_or_default()}</span> }
        });
        Some(view! { {line} {problem} " " })
    }
}
