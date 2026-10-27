use eventually_api::TaskStateFilter;
use leptos::prelude::*;
use leptos_router::NavigateOptions;
use leptos_router::hooks::{use_location, use_navigate, use_params_map, use_query_map};

use crate::api;
use crate::components::{PageHead, QuickAdd, ServerError, TaskList};
use crate::i18n::{t, t_string, use_i18n};
use crate::pages::NotFoundPage;
use crate::state::{category_name, use_app};
use crate::tree;

/// The Inbox, at `/`.
#[component]
pub(crate) fn InboxPage() -> impl IntoView {
    let app = use_app();
    view! { <CategoryView id=Signal::derive(move || app.inbox_id()) /> }
}

/// A category's list, at `/categories/{id}`.
#[component]
pub(crate) fn CategoryPage() -> impl IntoView {
    let params = use_params_map();
    let id = Signal::derive(move || params.read().get("id").and_then(|id| id.parse().ok()));
    view! { <CategoryView id /> }
}

/// The open or closed tasks of one category, with a field to add more. `?show=closed` shows the
/// closed ones.
#[component]
fn CategoryView(#[prop(into)] id: Signal<Option<i64>>) -> impl IntoView {
    let i18n = use_i18n();
    let app = use_app();
    let query = use_query_map();
    let navigate = use_navigate();
    let location = use_location();

    let closed = Signal::derive(move || query.read().get("show").as_deref() == Some("closed"));
    let category = Memo::new(move |_| id.get().and_then(|id| app.category(id)));
    Effect::new(move || app.current_category.set(id.get()));
    on_cleanup(move || app.current_category.set(None));

    let tasks = LocalResource::new(move || {
        app.track_tasks();
        let id = id.get();
        let state = if closed.get() {
            TaskStateFilter::Closed
        } else {
            TaskStateFilter::Open
        };
        async move {
            match id {
                Some(id) => api::category_tasks(id, state).await.map(Some),
                None => Ok(None),
            }
        }
    });
    let task_list = Signal::derive(move || {
        tasks
            .get()
            .and_then(Result::ok)
            .flatten()
            .unwrap_or_default()
    });

    let name = Signal::derive(move || {
        category
            .get()
            .map(|c| category_name(&c))
            .unwrap_or_default()
    });
    let parent = move || {
        let category = category.get()?;
        let parent_id = category.parent_id?;
        let path = tree::path(&app.category_list(), parent_id).join(" / ");
        Some(t!(i18n, category_page.inside, <b> = <b />, parent = path))
    };
    let count = move || {
        let count = tasks.get().and_then(Result::ok).flatten()?.len();
        let is_inbox = category.get().is_some_and(|c| c.is_inbox);
        Some(match (closed.get(), count) {
            (true, 0) => t!(i18n, category_page.none_closed).into_any(),
            (true, _) => t!(i18n, category_page.closed_count, count = move || count).into_any(),
            (false, 0) if is_inbox => t!(i18n, category_page.inbox_empty, <b> = <b />).into_any(),
            (false, 0) => t!(i18n, category_page.empty, <b> = <b />).into_any(),
            (false, _) => t!(i18n, category_page.open_count, count = move || count).into_any(),
        })
    };
    let unreachable = move || matches!(tasks.get(), Some(Err(error)) if error.status == 0);

    let show = move |show_closed: bool| {
        let navigate = navigate.clone();
        move |_| {
            let path = location.pathname.get_untracked();
            let url = if show_closed {
                format!("{path}?show=closed")
            } else {
                path
            };
            navigate(
                &url,
                NavigateOptions {
                    replace: true,
                    scroll: false,
                    ..NavigateOptions::default()
                },
            );
        }
    };
    let add_label = Signal::derive(move || {
        let name = name.get();
        t_string!(i18n, category_page.add_to, name)
    });
    let edit_link = move || {
        let category = category.get().filter(|c| !c.is_inbox)?;
        Some(view! {
            <a class="action" href=format!("/categories/{}/edit", category.id)>
                {t!(i18n, category_page.edit)}
            </a>
        })
    };

    // a category that doesn't exist, once the categories are loaded
    let missing = move || {
        app.categories.get().is_some_and(|loaded| loaded.is_ok()) && category.get().is_none()
    };

    view! {
        <Show when=move || !missing() fallback=NotFoundPage>
            <PageHead title=name>
                {parent}
                " "
                {count}
                {move || unreachable().then(|| view! { <ServerError /> })}
            </PageHead>
            <div class="page-head-controls">
                <div class="filters" role="group" aria-label=move || t_string!(i18n, category_page.filter)>
                    <button
                        type="button"
                        class="filters-button"
                        aria-pressed=move || (!closed.get()).to_string()
                        on:click=show(false)
                    >
                        {t!(i18n, category_page.open)}
                    </button>
                    <button
                        type="button"
                        class="filters-button"
                        aria-pressed=move || closed.get().to_string()
                        on:click=show(true)
                    >
                        {t!(i18n, category_page.closed)}
                    </button>
                </div>
                {edit_link}
            </div>
            <Show when=move || !closed.get()>
                <div class="category-add">
                    <QuickAdd category=id label=add_label />
                </div>
            </Show>
            <TaskList tasks=task_list closed />
        </Show>
    }
}
