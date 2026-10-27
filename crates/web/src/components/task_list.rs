use eventually_api::{Task, TaskState};
use leptos::html::Button;
use leptos::prelude::*;
use leptos::task::spawn_local;

use crate::api::{self, ApiError};
use crate::components::check_in::{CheckInChooser, CheckInLogged, Logged, log_work};
use crate::components::{ErrorLine, Icon, IconName};
use crate::format;
use crate::i18n::{t, t_string, use_i18n};
use crate::state::{date_locale, use_app};
use crate::words::{self, DeadlineText};

/// Which tasks a list shows; the columns and actions follow from it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ListView {
    /// Open tasks that have started: due date and remaining effort, and every action.
    Open,
    /// Open tasks before their start date (T8): when they start instead of when they're due.
    Upcoming,
    /// Completed and rejected tasks: when they were closed and the time spent.
    Closed,
}

/// What the last action on the list did, announced under it.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Done {
    Completed(String),
    Rejected(String),
}

/// The state rows share: which is selected, which is asking how long, and the last check-in.
#[derive(Clone, Copy)]
struct Rows {
    view: Signal<ListView>,
    selected: RwSignal<Option<i64>>,
    choosing: RwSignal<Option<i64>>,
    logged: RwSignal<Option<Logged>>,
    busy: RwSignal<bool>,
    done: RwSignal<Option<Done>>,
    error: RwSignal<Option<ApiError>>,
}

/// The tasks of one category as a list (V1). Selecting a row opens its note with the actions,
/// as in the Next up sheet; "Worked on it" asks how long right there (T5). Styles:
/// `style/components/task-list.css` and `style/components/check-in.css`.
#[component]
pub(crate) fn TaskList(
    #[prop(into)] tasks: Signal<Vec<Task>>,
    #[prop(into)] view: Signal<ListView>,
) -> impl IntoView {
    let i18n = use_i18n();
    let rows = Rows {
        view,
        selected: RwSignal::new(None),
        choosing: RwSignal::new(None),
        logged: RwSignal::new(None),
        busy: RwSignal::new(false),
        done: RwSignal::new(None),
        error: RwSignal::new(None),
    };

    let list = move || {
        tasks
            .get()
            .into_iter()
            .map(|task| view! { <TaskRow task rows /> })
            .collect_view()
    };
    let announcement = move || {
        rows.done.get().map(|done| match done {
            Done::Completed(title) => {
                t!(i18n, tasks.completed_status, <b> = <b />, title).into_any()
            }
            Done::Rejected(title) => t!(i18n, tasks.rejected_status, <b> = <b />, title).into_any(),
        })
    };
    let when_column = move || match view.get() {
        ListView::Open => t!(i18n, tasks.column_due).into_any(),
        ListView::Upcoming => t!(i18n, tasks.column_starts).into_any(),
        ListView::Closed => t!(i18n, tasks.column_closed).into_any(),
    };
    let effort_column = move || match view.get() {
        ListView::Closed => t!(i18n, tasks.column_spent).into_any(),
        _ => t!(i18n, tasks.column_left).into_any(),
    };

    view! {
        <section class="task-list" aria-label=move || t_string!(i18n, tasks.label)>
            <div class="task-list-head" aria-hidden="true">
                <span>{t!(i18n, tasks.column_task)}</span>
                <span>{when_column}</span>
                <span class="is-num">{effort_column}</span>
            </div>
            <ol>{list}</ol>
            <p class="task-list-status" role="status">{announcement}</p>
            <ErrorLine error=rows.error />
        </section>
    }
}

#[component]
fn TaskRow(task: Task, rows: Rows) -> impl IntoView {
    let i18n = use_i18n();
    let app = use_app();
    let today = app.today();
    let time_zone = app.time_zone();
    let locale = date_locale(i18n.get_locale_untracked());
    let id = task.id;
    let view_kind = rows.view.get_untracked();
    let is_open = task.state == TaskState::Open;

    let closed_on = task
        .closed
        .map(|closed| format::date(format::date_in(closed, &time_zone), today, locale));
    let when = match (view_kind, task.state, closed_on) {
        (_, TaskState::Completed, Some(on)) => Some(t!(i18n, tasks.completed_on, on).into_any()),
        (_, TaskState::Rejected, Some(on)) => Some(t!(i18n, tasks.rejected_on, on).into_any()),
        (ListView::Upcoming, _, _) => task.start_date.map(|date| {
            view! {
                <span class="task-list-due-label">{t!(i18n, tasks.starts)}" "</span>
                {format::date(date, today, locale)}
            }
            .into_any()
        }),
        _ => task.deadline.map(|deadline| {
            view! {
                <span class="task-list-due-label">{t!(i18n, tasks.due)}" "</span>
                <DeadlineText deadline today />
            }
            .into_any()
        }),
    };
    let effort = match (view_kind, task.remaining_effort) {
        (ListView::Closed, _) => (task.time_spent > 0.0).then(|| {
            view! {
                <span class="sr-only">{t!(i18n, tasks.spent_label)}" "</span>
                {words::exact(i18n, task.time_spent)}
            }
            .into_any()
        }),
        (_, Some(left)) => Some(
            view! {
                <span class="sr-only">{t!(i18n, tasks.left_label)}" "</span>
                {words::rounded(i18n, left)}
            }
            .into_any(),
        ),
        (_, None) => Some(
            view! {
                <span class="sr-only">{t!(i18n, tasks.no_estimate_label)}</span>
                <span aria-hidden="true">"—"</span>
            }
            .into_any(),
        ),
    };
    let unestimated_tag = (task.effort.is_none() && is_open)
        .then(|| view! { <span class="tag">{t!(i18n, effort.no_estimate)}</span> });

    let (estimate, remaining, time_spent, deadline) = (
        task.effort,
        task.remaining_effort,
        task.time_spent,
        task.deadline,
    );
    let facts = move || {
        let spent = (time_spent > 0.0).then(|| words::exact(i18n, time_spent));
        let effort = match (estimate, remaining, spent) {
            (Some(estimate), Some(left), Some(spent)) => {
                let estimate = words::rounded(i18n, estimate);
                let left = words::rounded(i18n, left);
                t!(i18n, tasks.left_of, <b> = <b />, left, estimate, spent).into_any()
            }
            (Some(estimate), Some(left), None) => {
                let estimate = words::rounded(i18n, estimate);
                let left = words::rounded(i18n, left);
                t!(i18n, tasks.left_of_nothing_logged, <b> = <b />, left, estimate).into_any()
            }
            (_, _, Some(spent)) => t!(i18n, tasks.unestimated_spent, <b> = <b />, spent).into_any(),
            (_, _, None) => t!(i18n, tasks.unestimated, <b> = <b />).into_any(),
        };
        let due = deadline
            .filter(|_| view_kind == ListView::Upcoming)
            .map(|deadline| {
                view! { " " {t!(i18n, tasks.due_on, due = move || view! { <DeadlineText deadline today /> })} }
            });
        view! { <p class="task-list-facts">{effort}{due}</p> }
    };

    let title = task.title.clone();
    let close = move |reject: bool| {
        let title = title.clone();
        move |_| {
            let title = title.clone();
            spawn_local(async move {
                let result = if reject {
                    api::reject_task(id).await
                } else {
                    api::complete_task(id).await
                };
                match result {
                    Ok(_) => {
                        rows.error.set(None);
                        rows.done.set(Some(if reject {
                            Done::Rejected(title)
                        } else {
                            Done::Completed(title)
                        }));
                        rows.selected.set(None);
                        rows.logged.set(None);
                        app.tasks_changed();
                    }
                    Err(failure) => rows.error.set(Some(failure)),
                }
            });
        }
    };

    let log = Callback::new(move |minutes: Option<i64>| {
        rows.busy.set(true);
        spawn_local(async move {
            match log_work(id, minutes).await {
                Ok(logged) => {
                    rows.error.set(None);
                    rows.logged.set(Some(logged));
                    rows.choosing.set(None);
                    app.tasks_changed();
                }
                Err(failure) => rows.error.set(Some(failure)),
            }
            rows.busy.set(false);
        });
    });
    // after Cancel, the focus goes back to "Worked on it"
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
    let cancel = Callback::new(move |()| {
        refocus.set_value(true);
        rows.choosing.set(None);
    });
    let undo = Callback::new(move |()| {
        let Some(logged) = rows.logged.get_untracked() else {
            return;
        };
        spawn_local(async move {
            match api::undo_check_in(id, logged.check_in.id).await {
                Ok(()) => {
                    rows.error.set(None);
                    refocus.set_value(true);
                    rows.logged.set(None);
                    app.tasks_changed();
                }
                Err(failure) => rows.error.set(Some(failure)),
            }
        });
    });

    let can_log = is_open && view_kind == ListView::Open;
    let edit_label = edit_label(i18n, &task.title);
    let actions = move || {
        if rows.choosing.get() == Some(id) {
            return view! { <CheckInChooser on_log=log on_cancel=cancel busy=rows.busy /> }
                .into_any();
        }
        let close = close.clone();
        view! {
            <p class="task-list-actions">
                {can_log
                    .then(|| {
                        view! {
                            <button
                                type="button"
                                class="action"
                                node_ref=worked
                                on:click=move |_| rows.choosing.set(Some(id))
                            >
                                <Icon name=IconName::Clock />
                                {t!(i18n, check_in.worked_on_it)}
                            </button>
                            <button type="button" class="action" on:click=close(false)>
                                <Icon name=IconName::Check />
                                {t!(i18n, tasks.complete)}
                            </button>
                            <button type="button" class="action" on:click=close(true)>
                                <Icon name=IconName::Reject />
                                {t!(i18n, tasks.reject)}
                            </button>
                        }
                    })}
                <a class="action" href=format!("/tasks/{id}") aria-label=edit_label.clone()>
                    {t!(i18n, tasks.edit)}
                </a>
            </p>
        }
        .into_any()
    };
    let note_text = move || match rows.logged.get() {
        Some(logged) if logged.task.id == id => view! {
            <CheckInLogged logged on_undo=undo set_left_href=format!("/tasks/{id}") />
        }
        .into_any(),
        _ => facts().into_any(),
    };

    let select_label = {
        let title = task.title.clone();
        move || t_string!(i18n, tasks.select, title = title.clone())
    };
    view! {
        <li
            class="task-list-row"
            class:is-closed=!is_open
            class:is-rejected=task.state == TaskState::Rejected
            class:is-upcoming=view_kind == ListView::Upcoming
            class:is-selected=move || rows.selected.get() == Some(id)
        >
            <input
                type="radio"
                name="task-list"
                aria-label=select_label
                prop:checked=move || rows.selected.get() == Some(id)
                on:change=move |_| {
                    rows.selected.set(Some(id));
                    rows.choosing.set(None);
                    rows.logged.set(None);
                }
            />
            <span class="task-list-title">{task.title.clone()}{unestimated_tag}</span>
            <span class="task-list-due">{when}</span>
            <span class="task-list-left">{effort}</span>
            <div class="task-list-note">
                {note_text}
                {actions}
            </div>
        </li>
    }
}

fn edit_label(i18n: leptos_i18n::I18nContext<crate::i18n::Locale>, title: &str) -> String {
    let title = title.to_owned();
    t_string!(i18n, tasks.edit_named, title).to_string()
}
