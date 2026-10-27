use eventually_api::{Deadline, Task, TaskState};
use leptos::prelude::*;
use leptos::task::spawn_local;

use crate::api::{self, ApiError};
use crate::components::{ErrorLine, Icon, IconName};
use crate::format;
use crate::i18n::{t, t_string, use_i18n};
use crate::state::{date_locale, use_app};

/// What the last action on the list did, announced under it.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Done {
    Completed(String),
    Rejected(String),
}

/// The tasks of one category as a list (V1). Selecting a row opens its note with the actions,
/// as in the Next up sheet. Styles: `style/components/task-list.css`.
#[component]
pub(crate) fn TaskList(
    #[prop(into)] tasks: Signal<Vec<Task>>,
    /// Whether these are closed tasks, which show when they were closed instead of a deadline.
    #[prop(into)]
    closed: Signal<bool>,
) -> impl IntoView {
    let i18n = use_i18n();
    let selected = RwSignal::new(None::<i64>);
    let done = RwSignal::new(None::<Done>);
    let error = RwSignal::new(None::<ApiError>);

    let rows = move || {
        tasks
            .get()
            .into_iter()
            .map(|task| view! { <TaskRow task selected done error /> })
            .collect_view()
    };
    let announcement = move || {
        done.get().map(|done| match done {
            Done::Completed(title) => {
                t!(i18n, tasks.completed_status, <b> = <b />, title).into_any()
            }
            Done::Rejected(title) => t!(i18n, tasks.rejected_status, <b> = <b />, title).into_any(),
        })
    };

    view! {
        <section class="task-list" aria-label=move || t_string!(i18n, tasks.label)>
            <div class="task-list-head" aria-hidden="true">
                <span>{t!(i18n, tasks.column_task)}</span>
                <span>
                    {move || {
                        if closed.get() {
                            t!(i18n, tasks.column_closed).into_any()
                        } else {
                            t!(i18n, tasks.column_due).into_any()
                        }
                    }}
                </span>
            </div>
            <ol>{rows}</ol>
            <p class="task-list-status" role="status">{announcement}</p>
            <ErrorLine error />
        </section>
    }
}

#[component]
fn TaskRow(
    task: Task,
    selected: RwSignal<Option<i64>>,
    done: RwSignal<Option<Done>>,
    error: RwSignal<Option<ApiError>>,
) -> impl IntoView {
    let i18n = use_i18n();
    let app = use_app();
    let today = app.today();
    let time_zone = app.time_zone();
    let locale = date_locale(i18n.get_locale_untracked());
    let id = task.id;

    let added = format::date(format::date_in(task.created, &time_zone), today, locale);
    let closed_on = task
        .closed
        .map(|closed| format::date(format::date_in(closed, &time_zone), today, locale));
    let deadline = task.deadline.as_ref().map(|deadline| match deadline {
        Deadline::Hard { date } => format::date(*date, today, locale),
    });

    let due = match (task.state, closed_on) {
        (TaskState::Completed, Some(on)) => Some(t!(i18n, tasks.completed_on, on).into_any()),
        (TaskState::Rejected, Some(on)) => Some(t!(i18n, tasks.rejected_on, on).into_any()),
        _ => deadline.map(|date| {
            view! {
                <span class="task-list-due-label">{t!(i18n, tasks.due)}" "</span>
                {date}
            }
            .into_any()
        }),
    };

    let close_title = task.title.clone();
    let close = move |reject: bool| {
        let title = close_title.clone();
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
                        error.set(None);
                        done.set(Some(if reject {
                            Done::Rejected(title)
                        } else {
                            Done::Completed(title)
                        }));
                        selected.set(None);
                        app.tasks_changed();
                    }
                    Err(failure) => error.set(Some(failure)),
                }
            });
        }
    };
    let is_open = task.state == TaskState::Open;
    let actions = is_open.then(|| {
        view! {
            <button type="button" class="action" on:click=close(false)>
                <Icon name=IconName::Check />
                {t!(i18n, tasks.complete)}
            </button>
            <button type="button" class="action" on:click=close(true)>
                <Icon name=IconName::Reject />
                {t!(i18n, tasks.reject)}
            </button>
        }
    });
    let title = task.title.clone();
    let edit_label = {
        let title = title.clone();
        move || t_string!(i18n, tasks.edit_named, title = title.clone())
    };
    let select_label = move || t_string!(i18n, tasks.select, title = title.clone());

    view! {
        <li
            class="task-list-row"
            class:is-closed=!is_open
            class:is-rejected=task.state == TaskState::Rejected
            class:is-selected=move || selected.get() == Some(id)
        >
            <input
                type="radio"
                name="task-list"
                aria-label=select_label
                prop:checked=move || selected.get() == Some(id)
                on:change=move |_| selected.set(Some(id))
            />
            <span class="task-list-title">{task.title}</span>
            <span class="task-list-due">{due}</span>
            <div class="task-list-note">
                <p>{t!(i18n, tasks.added_on, on = added)}</p>
                <p class="task-list-actions">
                    {actions}
                    <a class="action" href=format!("/tasks/{id}") aria-label=edit_label>
                        {t!(i18n, tasks.edit)}
                    </a>
                </p>
            </div>
        </li>
    }
}
