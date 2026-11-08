use eventually_api::{Category, Role, Task, TaskStateFilter};
use leptos::prelude::*;
use leptos_router::NavigateOptions;
use leptos_router::hooks::{use_location, use_navigate, use_params_map, use_query_map};

use crate::api;
use crate::components::{
    Gantt, Layout, LayoutSwitch, ListView, PageHead, QuickAdd, ServerError, TaskList, TaskTable,
    use_layout,
};
use crate::family::Family;
use crate::i18n::{t, t_string, use_i18n};
use crate::pages::NotFoundPage;
use crate::state::{category_name, use_app};
use crate::tree;
use crate::words;

/// The Inbox, at `/inbox`.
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

/// The tasks of one category, with a field to add more, and under them the ones that haven't
/// started yet (T8). `?show=closed` shows the closed ones, `?show=upcoming` only the ones that
/// haven't started, and `?show=subtree` a parent category's open tasks merged with those of its
/// sub-categories (C5). `?view=table` and `?view=gantt` show them as a table or a Gantt chart,
/// which bring in the open tasks that haven't started yet too (V1–V3).
#[component]
fn CategoryView(#[prop(into)] id: Signal<Option<i64>>) -> impl IntoView {
    let i18n = use_i18n();
    let app = use_app();
    let query = use_query_map();
    let navigate = use_navigate();
    let location = use_location();

    let view_kind = Signal::derive(move || match query.read().get("show").as_deref() {
        Some("closed") => ListView::Closed,
        Some("upcoming") => ListView::Upcoming,
        Some("subtree") => ListView::Merged,
        _ => ListView::Open,
    });
    let layout = use_layout();
    let category = Memo::new(move |_| id.get().and_then(|id| app.category(id)));
    Effect::new(move || app.current_category.set(id.get()));
    on_cleanup(move || app.current_category.set(None));

    let fetch = move |state: TaskStateFilter, subtree: bool, upcoming: bool| {
        app.track_tasks();
        let id = id.get();
        async move {
            match id {
                Some(id) => api::category_tasks(id, state, subtree, upcoming)
                    .await
                    .map(Some),
                None => Ok(None),
            }
        }
    };
    let tasks = LocalResource::new(move || {
        let upcoming = layout.get().with_upcoming();
        match view_kind.get() {
            ListView::Upcoming => fetch(TaskStateFilter::Upcoming, false, false),
            ListView::Closed => fetch(TaskStateFilter::Closed, false, false),
            ListView::Merged => fetch(TaskStateFilter::Open, true, upcoming),
            ListView::Open | ListView::Ranked(_) => fetch(TaskStateFilter::Open, false, upcoming),
        }
    });
    // the section under the open tasks, and the way to them on their own
    let upcoming = LocalResource::new(move || fetch(TaskStateFilter::Upcoming, false, false));
    // only a parent category has a subtree to merge
    let has_children = move || {
        id.get()
            .is_some_and(|id| app.category_list().iter().any(|c| c.parent_id == Some(id)))
    };
    let task_list = Signal::derive(move || {
        tasks
            .get()
            .and_then(Result::ok)
            .flatten()
            .unwrap_or_default()
    });
    let upcoming_list = Signal::derive(move || {
        upcoming
            .get()
            .and_then(Result::ok)
            .flatten()
            .unwrap_or_default()
    });
    let has_upcoming = move || upcoming_list.with(|tasks| !tasks.is_empty());
    // one task selected across the open list and the section under it
    let selected = RwSignal::new(None::<i64>);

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
        let mut tasks = tasks.get().and_then(Result::ok).flatten()?;
        // the table and the Gantt chart bring in what hasn't started, which the line leaves out
        if view_kind.get() != ListView::Upcoming {
            let today = app.today();
            tasks.retain(|task| task.start_date.is_none_or(|start| start <= today));
        }
        // sub-tasks follow their parent and aren't counted on their own
        let count = Family::of(tasks.clone()).roots.len();
        let is_inbox = category.get().is_some_and(|c| c.is_inbox);
        Some(match (view_kind.get(), count) {
            (ListView::Closed, 0) => t!(i18n, category_page.none_closed).into_any(),
            (ListView::Closed, _) => {
                t!(i18n, category_page.closed_count, count = move || count).into_any()
            }
            (ListView::Upcoming, 0) => t!(i18n, category_page.none_upcoming).into_any(),
            (ListView::Upcoming, _) => {
                t!(i18n, category_page.upcoming_count, count = move || count).into_any()
            }
            (ListView::Open, 0) if is_inbox => {
                t!(i18n, category_page.inbox_empty, <b> = <b />).into_any()
            }
            (ListView::Open | ListView::Merged | ListView::Ranked(_), 0) => {
                t!(i18n, category_page.empty, <b> = <b />).into_any()
            }
            (ListView::Open | ListView::Merged | ListView::Ranked(_), _) => view! {
                {t!(i18n, category_page.open_count, count = move || count)}
                <WorkLeft tasks />
            }
            .into_any(),
        })
    };
    let unreachable = move || matches!(tasks.get(), Some(Err(error)) if error.status == 0);

    let url = move |show: ListView| {
        let path = location.pathname.get();
        match show {
            ListView::Open | ListView::Ranked(_) => path,
            ListView::Upcoming => format!("{path}?show=upcoming"),
            ListView::Closed => format!("{path}?show=closed"),
            ListView::Merged => format!("{path}?show=subtree"),
        }
    };
    let show = move |show: ListView| {
        let navigate = navigate.clone();
        move |_| {
            navigate(
                &url(show),
                NavigateOptions {
                    replace: true,
                    scroll: false,
                    ..NavigateOptions::default()
                },
            );
        }
    };
    let show_merged = Callback::new(show(ListView::Merged));
    let show_upcoming = Callback::new(show(ListView::Upcoming));
    let add_label = Signal::derive(move || {
        let name = name.get();
        t_string!(i18n, category_page.add_to, name)
    });
    let edit_link = move || {
        let category = category.get()?;
        let history = view! {
            <a class="action" href=format!("/categories/{}/history", category.id)>
                {t!(i18n, history.link)}
            </a>
        };
        if category.is_inbox {
            return Some(history.into_any());
        }
        Some(
            view! {
                {history}
                <a class="action" href=format!("/categories/{}/sharing", category.id)>
                    {t!(i18n, category_page.sharing)}
                </a>
                <a class="action" href=format!("/categories/{}/edit", category.id)>
                    {t!(i18n, category_page.edit)}
                </a>
            }
            .into_any(),
        )
    };
    // under the list: the tasks that haven't started, or the way back from them
    let more = move || match view_kind.get() {
        // the table and the Gantt chart show them already
        ListView::Open if layout.get() != Layout::List => None,
        ListView::Open => Some(
            view! {
                <Show when=has_upcoming>
                    <TaskList tasks=upcoming_list view=ListView::Upcoming selected section=true />
                </Show>
            }
            .into_any(),
        ),
        ListView::Upcoming => Some(
            view! {
                <p class="task-list-more">
                    <a class="action" href=url(ListView::Open)>
                        {t!(i18n, category_page.back_to_open)}
                    </a>
                </p>
            }
            .into_any(),
        ),
        ListView::Closed | ListView::Merged | ListView::Ranked(_) => None,
    };

    // a category that doesn't exist, once the categories are loaded
    let missing = move || {
        app.categories.get().is_some_and(|loaded| loaded.is_ok()) && category.get().is_none()
    };

    view! {
        <Show when=move || !missing() fallback=NotFoundPage>
            <PageHead title=name>
                {move || category.get().map(|category| view! { <SharedWith category /> })}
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
                        aria-pressed=move || (view_kind.get() == ListView::Open).to_string()
                        on:click=show(ListView::Open)
                    >
                        {t!(i18n, category_page.open)}
                    </button>
                    <Show when=has_children>
                        <button
                            type="button"
                            class="filters-button"
                            aria-pressed=move || (view_kind.get() == ListView::Merged).to_string()
                            on:click=move |event| show_merged.run(event)
                        >
                            {t!(i18n, category_page.subtree)}
                        </button>
                    </Show>
                    <Show when=move || view_kind.get() == ListView::Upcoming || has_upcoming()>
                        <button
                            type="button"
                            class="filters-button"
                            aria-pressed=move || (view_kind.get() == ListView::Upcoming).to_string()
                            on:click=move |event| show_upcoming.run(event)
                        >
                            {t!(i18n, category_page.upcoming)}
                        </button>
                    </Show>
                    <button
                        type="button"
                        class="filters-button"
                        aria-pressed=move || (view_kind.get() == ListView::Closed).to_string()
                        on:click=show(ListView::Closed)
                    >
                        {t!(i18n, category_page.closed)}
                    </button>
                </div>
                <LayoutSwitch layout />
                {edit_link}
            </div>
            <Show when=move || view_kind.get() != ListView::Closed>
                <div class="category-add">
                    <QuickAdd category=id label=add_label />
                </div>
            </Show>
            {move || match layout.get() {
                Layout::List => view! { <TaskList tasks=task_list view=view_kind selected /> }.into_any(),
                Layout::Table => view! {
                    <TaskTable tasks=task_list across=view_kind.get() == ListView::Merged />
                }
                .into_any(),
                Layout::Gantt => view! {
                    <Gantt tasks=task_list across=view_kind.get() == ListView::Merged />
                }
                .into_any(),
            }}
            {more}
        </Show>
    }
}

/// How much work the open tasks add up to, and how many have no estimate to add (T3).
#[component]
fn WorkLeft(tasks: Vec<Task>) -> impl IntoView {
    let i18n = use_i18n();
    // a parent's remaining effort already holds its sub-tasks' (T6)
    let tasks = Family::of(tasks).roots;
    let left: f64 = tasks.iter().filter_map(|task| task.remaining_effort).sum();
    let estimated = tasks.iter().any(|task| task.effort.is_some());
    let unestimated = tasks.iter().filter(|task| task.effort.is_none()).count();
    let left = estimated.then(|| {
        let left = words::rounded(i18n, left);
        view! { " " {t!(i18n, category_page.left_sum, left)} }
    });
    let unestimated = (unestimated > 0).then(|| {
        view! { " " {t!(i18n, category_page.unestimated, count = move || unestimated)} }
    });
    view! { {left} {unestimated} }
}

/// Who a shared category is shared with, for the line under its title (S4).
#[component]
fn SharedWith(category: Category) -> impl IntoView {
    let i18n = use_i18n();
    let app = use_app();
    let id = category.id;
    let members = LocalResource::new(move || async move {
        if category.shared {
            api::members(id).await.unwrap_or_default()
        } else {
            Vec::new()
        }
    });
    move || {
        if !category.shared {
            return None;
        }
        let me = app.user_id();
        let members = members.get()?;
        Some(if category.role == Role::Owner {
            let names: Vec<String> = members
                .into_iter()
                .filter(|member| member.role == Role::Editor && Some(member.user_id) != me)
                .map(|member| member.display_name)
                .collect();
            let names = words::people(i18n, &names);
            view! { {t!(i18n, category_page.shared_with, <b> = <b />, names)} " " }.into_any()
        } else {
            let name = app.person_name(category.owner_id).unwrap_or_default();
            view! { {t!(i18n, category_page.shared_by, <b> = <b />, name)} " " }.into_any()
        })
    }
}
