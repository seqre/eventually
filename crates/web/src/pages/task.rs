use eventually_api::{Deadline, NewTask, Task, TaskState, Update, UpdateTask};
use jiff::civil::Date;
use leptos::ev::SubmitEvent;
use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos_router::NavigateOptions;
use leptos_router::hooks::{use_navigate, use_params_map, use_query_map};

use crate::api::{self, ApiError};
use crate::components::{CategorySelect, ErrorLine, Icon, IconName, PageHead, ServerError};
use crate::format;
use crate::i18n::{t, t_string, use_i18n};
use crate::pages::NotFoundPage;
use crate::state::{category_name, category_url, date_locale, use_app};

/// Adding a task with all its fields, at `/tasks/new?category={id}`.
#[component]
pub(crate) fn NewTaskPage() -> impl IntoView {
    let i18n = use_i18n();
    let app = use_app();
    let query = use_query_map();
    let navigate = use_navigate();

    let title = RwSignal::new(String::new());
    let category = RwSignal::new(
        query
            .read_untracked()
            .get("category")
            .and_then(|id| id.parse().ok()),
    );
    let deadline = RwSignal::new(String::new());
    let error = RwSignal::new(None::<ApiError>);

    // the Inbox, once the categories are loaded, unless a category was given
    Effect::new(move || {
        if category.get_untracked().is_none() {
            category.set(app.inbox_id());
        }
    });

    let add = move |event: SubmitEvent| {
        event.prevent_default();
        let task = NewTask {
            title: title.get_untracked().trim().to_owned(),
            category_id: category.get_untracked(),
            deadline: parse_deadline(&deadline.get_untracked()),
            start_date: None,
            effort: None,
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

    view! {
        <PageHead title=Signal::derive(move || t_string!(i18n, task_page.new_title).to_owned())>
            {t!(i18n, task_page.new_lede)}
        </PageHead>
        <form class="form" on:submit=add>
            <TaskFields title category deadline />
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

/// Editing, moving, closing and deleting a task, at `/tasks/{id}`.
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
    let original = task.clone();
    let title = RwSignal::new(task.title.clone());
    let category = RwSignal::new(Some(task.category_id));
    let original_deadline = task.due.map(|date| date.to_string()).unwrap_or_default();
    let deadline = RwSignal::new(original_deadline.clone());
    let error = RwSignal::new(None::<ApiError>);
    let confirm_delete = RwSignal::new(false);

    // back to the list the task is in once it is saved, closed or deleted
    let back = {
        let navigate = navigate.clone();
        move |category_id: i64| {
            let url = app
                .category(category_id)
                .map_or_else(|| "/".to_owned(), |c| category_url(&c));
            navigate(&url, NavigateOptions::default());
        }
    };

    let save = {
        let back = back.clone();
        move |event: SubmitEvent| {
            event.prevent_default();
            let new_title = title.get_untracked().trim().to_owned();
            let new_category = category.get_untracked();
            let deadline_field = deadline.get_untracked();
            let update = UpdateTask {
                title: (new_title != original.title).then_some(new_title),
                category_id: new_category.filter(|c| *c != original.category_id),
                // an untouched field keeps the deadline, soft ones included
                deadline: match parse_deadline(&deadline_field) {
                    _ if deadline_field == original_deadline => Update::Keep,
                    Some(deadline) => Update::Set(deadline),
                    None => Update::Clear,
                },
                ..UpdateTask::default()
            };
            let back = back.clone();
            spawn_local(async move {
                match api::update_task(id, &update).await {
                    Ok(task) => {
                        app.tasks_changed();
                        back(task.category_id);
                    }
                    Err(failure) => error.set(Some(failure)),
                }
            });
        }
    };

    let close = {
        let back = back.clone();
        move |reject: bool| {
            let back = back.clone();
            move |_| {
                let back = back.clone();
                spawn_local(async move {
                    let result = if reject {
                        api::reject_task(id).await
                    } else {
                        api::complete_task(id).await
                    };
                    match result {
                        Ok(task) => {
                            app.tasks_changed();
                            back(task.category_id);
                        }
                        Err(failure) => error.set(Some(failure)),
                    }
                });
            }
        }
    };

    let delete = {
        let category_id = task.category_id;
        move |_| {
            let back = back.clone();
            spawn_local(async move {
                match api::delete_task(id).await {
                    Ok(()) => {
                        app.tasks_changed();
                        back(category_id);
                    }
                    Err(failure) => error.set(Some(failure)),
                }
            });
        }
    };

    let category_id = task.category_id;
    let category_line = move || {
        let category = app.category(category_id)?;
        let name = category_name(&category);
        Some(view! {
            {t!(i18n, task_page.in_category, <b> = <b />, name)}
            " "
        })
    };
    let added = format::date(
        format::date_in(task.created, &app.time_zone()),
        today,
        locale,
    );
    let closed_on = task
        .closed
        .map(|closed| format::date(format::date_in(closed, &app.time_zone()), today, locale));
    let state_line = match (task.state, closed_on) {
        (TaskState::Completed, Some(on)) => t!(i18n, task_page.completed_on, on).into_any(),
        (TaskState::Rejected, Some(on)) => t!(i18n, task_page.rejected_on, on).into_any(),
        _ => t!(i18n, task_page.added_on, on = added).into_any(),
    };
    let is_open = task.state == TaskState::Open;

    view! {
        <PageHead title=Signal::derive(move || t_string!(i18n, task_page.edit_title).to_owned())>
            {category_line}
            {state_line}
        </PageHead>
        <form class="form" on:submit=save>
            <TaskFields title category deadline />
            <ErrorLine error />
            <p class="form-actions">
                <button type="submit" class="action">{t!(i18n, task_page.save)}</button>
            </p>
        </form>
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
                            <button type="button" class="action" on:click=close(false)>
                                <Icon name=IconName::Check />
                                {t!(i18n, task_page.complete)}
                            </button>
                            <button type="button" class="action" on:click=close(true)>
                                <Icon name=IconName::Reject />
                                {t!(i18n, task_page.reject)}
                            </button>
                        }
                    })}
                <button
                    type="button"
                    class="action"
                    aria-expanded=move || confirm_delete.get().to_string()
                    on:click=move |_| confirm_delete.set(!confirm_delete.get_untracked())
                >
                    {t!(i18n, task_page.delete)}
                </button>
            </p>
            <Show when=move || confirm_delete.get()>
                <div class="form-confirm">
                    <p>{t!(i18n, task_page.delete_question, <b> = <b />)}</p>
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
    }
}

/// The fields shared by adding and editing a task.
#[component]
fn TaskFields(
    title: RwSignal<String>,
    category: RwSignal<Option<i64>>,
    /// `YYYY-MM-DD`, or empty for no deadline.
    deadline: RwSignal<String>,
) -> impl IntoView {
    let i18n = use_i18n();
    let app = use_app();
    let categories = Signal::derive(move || app.category_list());

    view! {
        <label class="form-field">
            <span class="form-label">{t!(i18n, task_page.title_label)}</span>
            <input class="form-input" type="text" required bind:value=title />
        </label>
        <div class="form-field">
            <label class="form-label" for="task-category">
                {t!(i18n, task_page.category_label)}
            </label>
            <CategorySelect id="task-category" value=category categories />
        </div>
        <div class="form-field">
            <label class="form-label" for="task-deadline">
                {t!(i18n, task_page.deadline_label)}
            </label>
            <div class="form-row">
                <input class="form-input" id="task-deadline" type="date" bind:value=deadline />
                <Show when=move || !deadline.get().is_empty()>
                    <button type="button" class="action" on:click=move |_| deadline.set(String::new())>
                        {t!(i18n, task_page.no_deadline)}
                    </button>
                </Show>
            </div>
            <span class="form-hint">{t!(i18n, task_page.deadline_hint)}</span>
        </div>
    }
}

/// A date input's value as a hard deadline.
fn parse_deadline(value: &str) -> Option<Deadline> {
    value
        .parse::<Date>()
        .ok()
        .map(|date| Deadline::Hard { date })
}
