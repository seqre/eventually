//! The line after a task was closed: what happened to it, Undo (K8), and after completing it, how
//! long it took (T5). It belongs to the page it was closed for, stays in sight while the page
//! scrolls, and ends when the reader dismisses it or leaves the page. Styles:
//! `style/components/check-in.css`.

use eventually_api::{CheckIn, Task};
use jiff::civil::Date;
use leptos::html::Button;
use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos_router::NavigateOptions;
use leptos_router::hooks::{use_location, use_navigate};

use crate::api::{self, ApiError};
use crate::components::ErrorLine;
use crate::components::check_in::{CheckInChooser, log_work};
use crate::format;
use crate::i18n::{t, use_i18n};
use crate::state::{AppState, date_locale, use_app};
use crate::words;

/// How a task was closed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Closing {
    Complete,
    Reject,
    Skip,
}

/// A task just closed, as its line tells it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Closed {
    task: Task,
    closing: Closing,
    /// Whether its open sub-tasks closed with it (K3).
    with_sub_tasks: bool,
    /// The page the line belongs to.
    path: String,
    /// The occurrence that replaced it, and its day (T13).
    next: Option<(i64, Date)>,
    /// How long it took, once the reader said.
    logged: Option<CheckIn>,
    /// Whether closing it was taken back.
    undone: bool,
}

/// Starts the line about `task`, just closed, on the page at `path`.
pub(crate) async fn announce(
    app: AppState,
    task: Task,
    closing: Closing,
    with_sub_tasks: bool,
    path: String,
) {
    let next = match task
        .recurrence
        .as_ref()
        .and_then(|recurrence| recurrence.next_id)
    {
        Some(next) => api::task(next)
            .await
            .ok()
            .and_then(|task| Some((task.id, task.recurrence?.occurrence))),
        None => None,
    };
    app.closed.set(Some(Closed {
        task,
        closing,
        with_sub_tasks,
        path,
        next,
        logged: None,
        undone: false,
    }));
}

/// At the bottom of the main column, whichever page closed the task.
#[component]
pub(crate) fn ClosedLine() -> impl IntoView {
    let app = use_app();
    let location = use_location();
    let error = RwSignal::new(None::<ApiError>);

    // leaving the page ends the line
    Effect::new(move || {
        let path = location.pathname.get();
        if app
            .closed
            .with_untracked(|closed| closed.as_ref().is_some_and(|closed| closed.path != path))
        {
            app.closed.set(None);
            error.set(None);
        }
    });

    view! {
        <div class="closed-line" class:is-shown=move || app.closed.with(Option::is_some)>
            <p class="closed-line-news" role="status">
                <ClosedNews />
            </p>
            <ClosedActions error />
            <ErrorLine error />
        </div>
    }
}

/// What happened to the task, what came of it, and how long it took once the reader said.
#[component]
fn ClosedNews() -> impl IntoView {
    let i18n = use_i18n();
    let app = use_app();
    let today = app.today();
    let locale = date_locale(i18n.get_locale_untracked());
    move || {
        app.closed.get().map(|closed| {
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
            view! { {what} {logged} {next} }.into_any()
        })
    }
}

/// Reopens the task, takes what was logged in the line with it, and has the line say so. The task
/// page of a next occurrence is gone with it, so the page goes to the task itself then.
async fn take_back(
    app: AppState,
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
    let on_next = closed
        .next
        .is_some_and(|(next, _)| closed.path == format!("/tasks/{next}"));
    let path = if on_next {
        format!("/tasks/{id}")
    } else {
        closed.path
    };
    app.closed.update(|closed| {
        if let Some(closed) = closed {
            closed.undone = true;
            closed.logged = None;
            closed.path.clone_from(&path);
        }
    });
    app.tasks_changed();
    if on_next {
        navigate(&path, NavigateOptions::default());
    }
}

/// Undo, how long it took after completing it, and a way to dismiss the line.
#[component]
fn ClosedActions(error: RwSignal<Option<ApiError>>) -> impl IntoView {
    let i18n = use_i18n();
    let app = use_app();
    let navigate = use_navigate();
    let busy = RwSignal::new(false);

    let undo = move |_| {
        let Some(closed) = app.closed.get_untracked() else {
            return;
        };
        let navigate = navigate.clone();
        busy.set(true);
        spawn_local(async move {
            take_back(app, closed, error, navigate).await;
            busy.set(false);
        });
    };
    let log = Callback::new(move |minutes: Option<i64>| {
        let Some(id) = app
            .closed
            .with_untracked(|closed| closed.as_ref().map(|closed| closed.task.id))
        else {
            return;
        };
        busy.set(true);
        spawn_local(async move {
            match log_work(id, minutes).await {
                Ok(logged) => {
                    error.set(None);
                    app.closed.update(|closed| {
                        if let Some(closed) = closed {
                            closed.logged = Some(logged.check_in);
                            closed.task = logged.task;
                        }
                    });
                    app.tasks_changed();
                }
                Err(failure) => error.set(Some(failure)),
            }
            busy.set(false);
        });
    });
    let dismiss = move || {
        app.closed.set(None);
        error.set(None);
    };

    // the keyboard carries on from what closed the task, or from what took it back
    let first = NodeRef::<Button>::new();
    Effect::new(move || {
        if let Some(button) = first.get() {
            let _ = button.focus();
        }
    });
    move || {
        let undo = undo.clone();
        app.closed.get().map(move |closed| {
            if closed.undone {
                return view! {
                    <button
                        type="button"
                        class="action is-quiet"
                        node_ref=first
                        on:click=move |_| dismiss()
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
            view! {
                <button type="button" class="action" node_ref=first disabled=busy on:click=undo>
                    {t!(i18n, closed_line.undo)}
                </button>
                {asks
                    .then(|| {
                        view! {
                            <CheckInChooser
                                on_log=log
                                on_cancel=Callback::new(move |()| dismiss())
                                busy
                                after_closing=true
                            />
                        }
                    })}
                <button type="button" class="action is-quiet" on:click=move |_| dismiss()>
                    {t!(i18n, closed_line.dismiss)}
                </button>
            }
            .into_any()
        })
    }
}
