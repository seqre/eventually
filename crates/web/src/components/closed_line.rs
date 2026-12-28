//! The notices after a task was closed, stacked at the bottom of the main column. The task's line
//! says what happened to it, with Undo (K8), the day it was really closed (K9) and, after
//! completing it, how long it took (T5). Under it, after closing the last open sub-task of a task,
//! a notice of its own asks whether to close that one too (K10); closing it from there puts that
//! task's line in its place. Each is dismissed on its own. They belong to the page the task was
//! closed for, stay in sight while the page scrolls, and end when the page is left. Styles:
//! `style/components/check-in.css`.

use std::sync::atomic::{AtomicU64, Ordering as Atomic};

use eventually_api::{CheckIn, ClosedOn, Task, TaskState};
use jiff::civil::Date;
use leptos::html::Button;
use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos_router::NavigateOptions;
use leptos_router::hooks::{use_location, use_navigate};

use crate::api::{self, ApiError};
use crate::components::check_in::{CheckInChooser, DayRow, Measured, Work, counts_for, log_work};
use crate::components::{ErrorLine, Icon, IconName};
use crate::effort;
use crate::format;
use crate::i18n::{t, t_string, use_i18n};
use crate::state::{AppState, category_url, date_locale, use_app};
use crate::words;

/// How a task was closed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Closing {
    Complete,
    Reject,
    Skip,
}

/// The notices after closing a task, top to bottom, and the page they belong to.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Notices {
    path: String,
    list: Vec<Notice>,
}

impl Notices {
    fn line(&self, key: u64) -> Option<&Closed> {
        self.list.iter().find_map(|notice| match &notice.kind {
            Kind::Line(closed) if notice.key == key => Some(closed),
            _ => None,
        })
    }

    fn line_mut(&mut self, key: u64) -> Option<&mut Closed> {
        self.list
            .iter_mut()
            .find_map(|notice| match &mut notice.kind {
                Kind::Line(closed) if notice.key == key => Some(closed),
                _ => None,
            })
    }

    fn parent(&self, key: u64) -> Option<&Task> {
        self.list.iter().find_map(|notice| match &notice.kind {
            Kind::Parent { parent, .. } if notice.key == key => Some(parent),
            _ => None,
        })
    }
}

/// One of the notices, told apart from the others by its key.
#[derive(Debug, Clone, PartialEq)]
struct Notice {
    key: u64,
    kind: Kind,
}

#[derive(Debug, Clone, PartialEq)]
enum Kind {
    /// The line about a task just closed.
    Line(Closed),
    /// The open task that the task `of`, just closed, was the last open sub-task of (K10).
    Parent { parent: Task, of: i64 },
}

impl Notice {
    fn new(kind: Kind) -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        Self {
            key: NEXT.fetch_add(1, Atomic::Relaxed),
            kind,
        }
    }
}

/// A task just closed, as its line tells it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Closed {
    task: Task,
    closing: Closing,
    /// Whether its open sub-tasks closed with it (K3).
    with_sub_tasks: bool,
    /// The occurrence that replaced it, and its day (T13).
    next: Option<(i64, Date)>,
    /// The day it was closed on, today unless the reader moved it (K9).
    on: Date,
    /// How long it took, once the reader said.
    logged: Option<CheckIn>,
    /// Whether closing it was taken back.
    undone: bool,
}

/// The line about `task`, just closed, and the question about the task it was the last open
/// sub-task of, if it was.
async fn notices_for(
    task: Task,
    closing: Closing,
    with_sub_tasks: bool,
    on: Date,
    logged: Option<CheckIn>,
) -> Vec<Notice> {
    let next = next_of(&task).await;
    let parent = parent_left_open(&task).await;
    let of = task.id;
    let line = Notice::new(Kind::Line(Closed {
        task,
        closing,
        with_sub_tasks,
        next,
        on,
        logged,
        undone: false,
    }));
    let parent = parent.map(|parent| Notice::new(Kind::Parent { parent, of }));
    [Some(line), parent].into_iter().flatten().collect()
}

/// Starts the notices about `task`, just closed, on the page at `path`, in place of any before.
pub(crate) async fn announce(
    app: AppState,
    task: Task,
    closing: Closing,
    with_sub_tasks: bool,
    path: String,
) {
    let list = notices_for(task, closing, with_sub_tasks, app.today(), None).await;
    app.closed.set(Notices { path, list });
}

/// Starts the notices about `task`, just completed on the day `on` with the work in `logged`, on
/// the page at `path`. Undo takes the work back with it.
pub(crate) async fn announce_logged(
    app: AppState,
    task: Task,
    on: Date,
    logged: Option<CheckIn>,
    path: String,
) {
    let list = notices_for(task, Closing::Complete, false, on, logged).await;
    app.closed.set(Notices { path, list });
}

/// The occurrence that closing `task` made, and its day (T13).
async fn next_of(task: &Task) -> Option<(i64, Date)> {
    let next = task.recurrence.as_ref()?.next_id?;
    let next = api::task(next).await.ok()?;
    Some((next.id, next.recurrence?.occurrence))
}

/// The open task that closing `task` left without open sub-tasks, if `task` was the last of them
/// (K10). Skipping an occurrence brings the next one in its place, so that leaves none.
async fn parent_left_open(task: &Task) -> Option<Task> {
    let parent = api::task(task.parent_id?).await.ok()?;
    (parent.state == TaskState::Open && parent.open_sub_tasks == 0).then_some(parent)
}

/// Where a task's page goes once its task is closed: to the occurrence that replaced it, which
/// says when it is, or back to the list the task is in.
pub(crate) fn page_after_close(app: AppState, task: &Task) -> String {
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

/// Changes the line with `key`, if it is still there.
fn update_line(app: AppState, key: u64, change: impl FnOnce(&mut Closed)) {
    app.closed.update(|notices| {
        if let Some(closed) = notices.line_mut(key) {
            change(closed);
        }
    });
}

/// Takes the notice with `key` away, and leaves the others.
fn dismiss(app: AppState, key: u64) {
    app.closed
        .update(|notices| notices.list.retain(|notice| notice.key != key));
}

/// At the bottom of the main column, whichever page closed the task.
#[component]
pub(crate) fn ClosedLine() -> impl IntoView {
    let app = use_app();
    let location = use_location();

    // leaving the page ends the notices
    Effect::new(move || {
        let path = location.pathname.get();
        if app
            .closed
            .with_untracked(|notices| !notices.list.is_empty() && notices.path != path)
        {
            app.closed.set(Notices::default());
        }
    });

    let each = move || {
        app.closed.with(|notices| {
            notices
                .list
                .iter()
                .map(|notice| (notice.key, matches!(notice.kind, Kind::Parent { .. })))
                .collect::<Vec<_>>()
        })
    };
    view! {
        <div
            class="closed-notices"
            class:is-shown=move || app.closed.with(|notices| !notices.list.is_empty())
        >
            <For
                each
                key=|&(key, _)| key
                children=move |(key, asks)| {
                    if asks {
                        view! { <ParentNotice key /> }.into_any()
                    } else {
                        view! { <LineNotice key /> }.into_any()
                    }
                }
            />
        </div>
    }
}

/// The line about a task just closed.
#[component]
fn LineNotice(key: u64) -> impl IntoView {
    let app = use_app();
    let line = Memo::new(move |_| app.closed.with(|notices| notices.line(key).cloned()));
    let error = RwSignal::new(None::<ApiError>);

    view! {
        <div class="closed-notice closed-line">
            <p class="closed-line-news" role="status">
                <ClosedNews line />
            </p>
            <ClosedActions key line error />
            <ErrorLine error />
        </div>
    }
}

/// What happened to the task, what came of it, and how long it took once the reader said.
#[component]
fn ClosedNews(line: Memo<Option<Closed>>) -> impl IntoView {
    let i18n = use_i18n();
    let app = use_app();
    let today = app.today();
    let locale = date_locale(i18n.get_locale_untracked());
    move || {
        line.get().map(|closed| {
            let title = closed.task.title.clone();
            if closed.undone {
                return t!(i18n, closed_line.undone, <b> = <b />, title).into_any();
            }
            let what = match (closed.closing, closed.with_sub_tasks) {
                (Closing::Skip, _) => t!(i18n, tasks.skipped_status, <b> = <b />, title).into_any(),
                (Closing::Complete, false) => {
                    t!(i18n, tasks.completed_status, <b> = <b />, title).into_any()
                }
                (Closing::Reject, false) => {
                    t!(i18n, tasks.rejected_status, <b> = <b />, title).into_any()
                }
                (Closing::Complete, true) => {
                    t!(i18n, tasks.completed_all_status, <b> = <b />, title).into_any()
                }
                (Closing::Reject, true) => {
                    t!(i18n, tasks.rejected_all_status, <b> = <b />, title).into_any()
                }
            };
            let next = closed.next.map(|(id, date)| {
                let date = format::date(date, today, locale);
                view! {
                    " "
                    {t!(i18n, tasks.next_one, <b> = <b />, date)}
                    " "
                    <a class="action" href=format!("/tasks/{id}")>{t!(i18n, tasks.show_next)}</a>
                }
            });
            let logged = closed
                .logged
                .and_then(|check_in| check_in.duration)
                .map(|hours| {
                    let amount = words::exact(i18n, hours);
                    view! { " " {t!(i18n, closed_line.logged, <b> = <b />, amount)} }
                });
            let counts = counts_for(closed.on).map(|counts| view! { " " {counts} });
            view! { {what} {counts} {logged} {next} }.into_any()
        })
    }
}

/// Reopens the task of the line with `key`, takes what was logged in the line with it, and has
/// the line say so. The question about its parent goes, as the parent has an open sub-task again.
/// The task page of a next occurrence is gone with it, so the page goes to the task itself then.
async fn take_back(
    app: AppState,
    key: u64,
    closed: Closed,
    error: RwSignal<Option<ApiError>>,
    navigate: impl Fn(&str, NavigateOptions),
) {
    let id = closed.task.id;
    let mut result = api::reopen_task(id).await.map(|_| ());
    if let (Ok(()), Some(check_in)) = (&result, &closed.logged) {
        result = api::undo_check_in(id, check_in.id).await;
    }
    if let Err(failure) = result {
        error.set(Some(failure));
        return;
    }
    error.set(None);
    let on_next = closed.next.is_some_and(|(next, _)| {
        app.closed
            .with_untracked(|notices| notices.path == format!("/tasks/{next}"))
    });
    app.closed.update(|notices| {
        if on_next {
            notices.path = format!("/tasks/{id}");
        }
        notices
            .list
            .retain(|notice| !matches!(notice.kind, Kind::Parent { of, .. } if of == id));
        if let Some(closed) = notices.line_mut(key) {
            closed.undone = true;
            closed.logged = None;
        }
    });
    app.tasks_changed();
    if on_next {
        navigate(&format!("/tasks/{id}"), NavigateOptions::default());
    }
}

/// Closes `parent`, which a task just closed was the last open sub-task of, and puts its line in
/// place of the question with `key` (K10), with a question about its own parent under it if it
/// was the last open sub-task of one too. The line's Undo reopens only the parent. The parent's
/// own page goes on as closing it there would.
async fn close_parent(
    app: AppState,
    key: u64,
    parent: Task,
    closing: Closing,
    navigate: impl Fn(&str, NavigateOptions),
) -> Result<(), ApiError> {
    let id = parent.id;
    let task = match closing {
        Closing::Complete => api::complete_task(id, false).await?,
        Closing::Reject => api::reject_task(id, false).await?,
        Closing::Skip => api::skip_task(id).await?,
    };
    app.tasks_changed();
    let on_parent = app
        .closed
        .with_untracked(|notices| notices.path == format!("/tasks/{id}"));
    let path = on_parent.then(|| page_after_close(app, &task));
    let list = notices_for(task, closing, false, app.today(), None).await;
    app.closed.update(|notices| {
        if let Some(path) = &path {
            notices.path.clone_from(path);
        }
        if let Some(at) = notices.list.iter().position(|notice| notice.key == key) {
            notices.list.splice(at..=at, list);
        }
    });
    if let Some(path) = path {
        navigate(&path, NavigateOptions::default());
    }
    Ok(())
}

/// Moves the day the task of the line with `key` was closed to `on`, and the time logged in the
/// line with it, then has the line say so.
async fn move_closed_day(
    app: AppState,
    key: u64,
    closed: Closed,
    on: Date,
) -> Result<(), ApiError> {
    let id = closed.task.id;
    let task = api::move_closed_day(id, &ClosedOn { on }).await?;
    let next = next_of(&task).await;
    update_line(app, key, |closed| {
        closed.task = task;
        closed.next = next;
        closed.on = on;
    });
    app.tasks_changed();
    let Some(check_in) = closed.logged else {
        return Ok(());
    };
    api::undo_check_in(id, check_in.id).await?;
    update_line(app, key, |closed| closed.logged = None);
    let work = Work {
        minutes: check_in.duration.map(effort::minutes),
        on: Some(on).filter(|&on| on != app.today()),
        ends_timer: false,
    };
    let logged = log_work(app, id, work).await?;
    update_line(app, key, |closed| {
        closed.logged = Some(logged.check_in);
        closed.task = logged.task;
    });
    app.tasks_changed();
    Ok(())
}

/// Undo, the day it was closed, how long it took after completing it, and a way to dismiss the
/// line.
#[component]
fn ClosedActions(
    key: u64,
    line: Memo<Option<Closed>>,
    error: RwSignal<Option<ApiError>>,
) -> impl IntoView {
    let i18n = use_i18n();
    let app = use_app();
    let navigate = use_navigate();
    let busy = RwSignal::new(false);

    let undo = move |_| {
        let Some(closed) = line.get_untracked() else {
            return;
        };
        let navigate = navigate.clone();
        busy.set(true);
        spawn_local(async move {
            take_back(app, key, closed, error, navigate).await;
            busy.set(false);
        });
    };
    let log = Callback::new(move |work: Work| {
        let Some((id, on)) =
            line.with_untracked(|closed| closed.as_ref().map(|closed| (closed.task.id, closed.on)))
        else {
            return;
        };
        // it took that long on the day it was closed
        let work = Work {
            on: Some(on).filter(|&on| on != app.today()),
            ..work
        };
        busy.set(true);
        spawn_local(async move {
            match log_work(app, id, work).await {
                Ok(logged) => {
                    error.set(None);
                    update_line(app, key, |closed| {
                        closed.logged = Some(logged.check_in);
                        closed.task = logged.task;
                    });
                    app.tasks_changed();
                }
                Err(failure) => error.set(Some(failure)),
            }
            busy.set(false);
        });
    });
    let move_day = Callback::new(move |on: Date| {
        let Some(closed) = line.get_untracked() else {
            return;
        };
        busy.set(true);
        spawn_local(async move {
            match move_closed_day(app, key, closed, on).await {
                Ok(()) => error.set(None),
                Err(failure) => error.set(Some(failure)),
            }
            busy.set(false);
        });
    });

    // the keyboard carries on from what closed the task, or from what took it back
    let first = NodeRef::<Button>::new();
    Effect::new(move || {
        if let Some(button) = first.get() {
            let _ = button.focus();
        }
    });
    move || {
        let undo = undo.clone();
        line.get().map(move |closed| {
            if closed.undone {
                return view! {
                    <button
                        type="button"
                        class="action is-quiet"
                        node_ref=first
                        on:click=move |_| dismiss(app, key)
                    >
                        {t!(i18n, closed_line.dismiss)}
                    </button>
                }
                .into_any();
            }
            // a parent's time comes from its sub-tasks (T6)
            let asks = closed.closing == Closing::Complete
                && closed.task.sub_tasks == 0
                && closed.logged.is_none();
            // the timer on it stopped with it, and what it measured is offered (T5)
            let measured = untrack(|| Measured::on(app, closed.task.id));
            view! {
                <button type="button" class="action" node_ref=first disabled=busy on:click=undo>
                    {t!(i18n, closed_line.undo)}
                </button>
                <DayRow
                    day=Signal::derive(move || {
                        line.with(|closed| closed.as_ref().map_or(app.today(), |closed| closed.on))
                    })
                    on_pick=move_day
                    lead=t_string!(i18n, closed_line.earlier)
                    label=t_string!(i18n, closed_line.day_label)
                    earlier=true
                    busy
                />
                {asks
                    .then(|| {
                        view! {
                            <CheckInChooser
                                on_log=log
                                on_cancel=Callback::new(move |()| dismiss(app, key))
                                busy
                                after_closing=true
                                measured
                            />
                        }
                    })}
                <button type="button" class="action is-quiet" on:click=move |_| dismiss(app, key)>
                    {t!(i18n, closed_line.dismiss)}
                </button>
            }
            .into_any()
        })
    }
}

/// "That was the last open sub-task of Thesis. Close it too?", then the ways to close it that its
/// page offers, and a way to dismiss the question (K10).
#[component]
fn ParentNotice(key: u64) -> impl IntoView {
    let i18n = use_i18n();
    let app = use_app();
    let navigate = use_navigate();
    let busy = RwSignal::new(false);
    let error = RwSignal::new(None::<ApiError>);
    let Some(parent) = app
        .closed
        .with_untracked(|notices| notices.parent(key).cloned())
    else {
        return ().into_any();
    };
    let recurs = parent.recurrence.is_some();
    let title = parent.title.clone();
    let label = {
        let title = title.clone();
        move |closing: Closing| {
            let title = title.clone();
            match closing {
                Closing::Complete => t_string!(i18n, closed_line.complete_parent_label, title),
                Closing::Skip => t_string!(i18n, closed_line.skip_parent_label, title),
                Closing::Reject => t_string!(i18n, closed_line.reject_parent_label, title),
            }
            .clone()
        }
    };
    let close = Callback::new(move |closing: Closing| {
        let parent = parent.clone();
        let navigate = navigate.clone();
        busy.set(true);
        spawn_local(async move {
            // once the parent closed, its line is in this notice's place and the notice is gone
            if let Err(failure) = close_parent(app, key, parent, closing, navigate).await {
                error.try_set(Some(failure));
            }
            busy.try_set(false);
        });
    });

    view! {
        <div
            class="closed-notice closed-ask"
            role="group"
            aria-label=t_string!(i18n, closed_line.parent_label)
        >
            <p class="closed-ask-question" role="status">
                {t!(i18n, closed_line.last_sub_task, <b> = <b />, title)}
            </p>
            <button
                type="button"
                class="action"
                aria-label=label(Closing::Complete)
                disabled=busy
                on:click=move |_| close.run(Closing::Complete)
            >
                <Icon name=IconName::Check />
                {t!(i18n, closed_line.complete_parent)}
            </button>
            {recurs
                .then(|| {
                    view! {
                        <button
                            type="button"
                            class="action"
                            aria-label=label(Closing::Skip)
                            disabled=busy
                            on:click=move |_| close.run(Closing::Skip)
                        >
                            <Icon name=IconName::Skip />
                            {t!(i18n, closed_line.skip_parent)}
                        </button>
                    }
                })}
            <button
                type="button"
                class="action"
                aria-label=label(Closing::Reject)
                disabled=busy
                on:click=move |_| close.run(Closing::Reject)
            >
                <Icon name=IconName::Reject />
                {t!(i18n, closed_line.reject_parent)}
            </button>
            <button
                type="button"
                class="action is-quiet"
                disabled=busy
                on:click=move |_| dismiss(app, key)
            >
                {t!(i18n, closed_line.dismiss)}
            </button>
            <ErrorLine error />
        </div>
    }
    .into_any()
}
