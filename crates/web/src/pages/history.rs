//! The history (H2): everything the user can read at `/history`, narrowed down by category,
//! person and kind of change; a category's at `/categories/:id/history`; and the user's own
//! settings' at `/settings/history`. A task's is a section of its page. Styles:
//! `style/components/history.css`.

use eventually_api::{HistoryFilter, Person};
use leptos::prelude::*;
use leptos_router::NavigateOptions;
use leptos_router::hooks::{use_navigate, use_params_map, use_query_map};

use crate::api::{self, History as Source};
use crate::components::{History, HistoryPlace, PageHead};
use crate::i18n::{t, t_string, use_i18n};
use crate::pages::NotFoundPage;
use crate::state::{category_name, category_url, use_app};
use crate::tree;

/// The kinds of change the feed can be narrowed to, as the API's `action`, in its select.
const TASK_ACTIONS: &[&str] = &[
    "task.*",
    "task.created",
    "task.completed",
    "task.rejected",
    "task.moved",
    "task.checked_in",
    "task.deleted",
];
const CATEGORY_ACTIONS: &[&str] = &["category.*", "category.member_added", "category.renamed"];

#[component]
pub(crate) fn HistoryPage() -> impl IntoView {
    let i18n = use_i18n();
    let app = use_app();
    let query = use_query_map();
    let filter = Memo::new(move |_| {
        let query = query.read();
        HistoryFilter {
            category: query.get("category").and_then(|id| id.parse().ok()),
            actor: query.get("by").and_then(|id| id.parse().ok()),
            action: query.get("what").filter(|action| !action.is_empty()),
            ..HistoryFilter::default()
        }
    });
    let source = Signal::derive(move || Source::All(filter.get()));
    let lede = move || {
        if app.is_admin() {
            t!(i18n, history.lede_admin).into_any()
        } else {
            t!(i18n, history.lede).into_any()
        }
    };

    view! {
        <PageHead title=Signal::derive(move || t_string!(i18n, history.title).to_owned())>
            {lede}
        </PageHead>
        <Filters filter />
        <History source place=HistoryPlace::Feed />
    }
}

/// What, where and by whom, kept in the page's query.
#[component]
fn Filters(filter: Memo<HistoryFilter>) -> impl IntoView {
    let i18n = use_i18n();
    let app = use_app();
    let navigate = use_navigate();
    let go = move |filter: HistoryFilter| {
        let mut query = Vec::new();
        if let Some(action) = filter.action {
            query.push(format!("what={action}"));
        }
        if let Some(category) = filter.category {
            query.push(format!("category={category}"));
        }
        if let Some(actor) = filter.actor {
            query.push(format!("by={actor}"));
        }
        let search = if query.is_empty() {
            String::new()
        } else {
            format!("?{}", query.join("&"))
        };
        navigate(
            &format!("/history{search}"),
            NavigateOptions {
                replace: true,
                scroll: false,
                ..NavigateOptions::default()
            },
        );
    };
    let go = Callback::new(go);
    // an admin reads everyone's changes, so can narrow them down to anyone's
    let people = LocalResource::new(move || async move {
        if app.is_admin() {
            api::accounts().await.map(|accounts| {
                accounts
                    .into_iter()
                    .map(|account| Person {
                        id: account.id,
                        username: account.username,
                        display_name: account.display_name,
                    })
                    .collect()
            })
        } else {
            api::people().await
        }
    });

    let action_option = move |action: &'static str| {
        let label = match action {
            "task.*" => t_string!(i18n, history.every_task_change),
            "task.created" => t_string!(i18n, history.added),
            "task.completed" => t_string!(i18n, history.completed),
            "task.rejected" => t_string!(i18n, history.rejected),
            "task.moved" => t_string!(i18n, history.moved),
            "task.checked_in" => t_string!(i18n, history.worked_on),
            "task.deleted" => t_string!(i18n, history.deleted),
            "category.*" => t_string!(i18n, history.every_category_change),
            "category.member_added" => t_string!(i18n, history.shared),
            _ => t_string!(i18n, history.renamed),
        };
        view! {
            <option value=action selected=move || filter.get().action.as_deref() == Some(action)>
                {label}
            </option>
        }
    };
    let categories = move || {
        tree::tree(&app.category_list())
            .into_iter()
            .map(|node| {
                let id = node.category.id;
                let indent = "\u{2003}".repeat(node.depth);
                let name = category_name(&node.category);
                view! {
                    <option value=id.to_string() selected=move || filter.get().category == Some(id)>
                        {indent}{t!(i18n, history.in_category, name)}
                    </option>
                }
            })
            .collect_view()
    };
    let me = app.user_id();
    let people_options = move || {
        let people = people.get().and_then(Result::ok).unwrap_or_default();
        people
            .into_iter()
            .map(|person| {
                let id = person.id;
                let name = person.display_name;
                let label = if Some(id) == me {
                    t_string!(i18n, history.by_you).to_owned()
                } else {
                    t_string!(i18n, history.by_person, name).to_string()
                };
                view! {
                    <option value=id.to_string() selected=move || filter.get().actor == Some(id)>
                        {label}
                    </option>
                }
            })
            .collect_view()
    };

    view! {
        <div class="filters history-filters" role="group" aria-label=move || t_string!(i18n, history.show)>
            <span class="filters-lead" aria-hidden="true">{t!(i18n, history.show)}</span>
            <label>
                <span class="sr-only">{t!(i18n, history.what_label)}</span>
                <select
                    class="filters-select"
                    class:is-set=move || filter.get().action.is_some()
                    on:change=move |event| {
                        let value = event_target_value(&event);
                        let action = (!value.is_empty()).then_some(value);
                        go.run(HistoryFilter { action, ..filter.get_untracked() });
                    }
                >
                    <option value="" selected=move || filter.get().action.is_none()>
                        {t!(i18n, history.every_change)}
                    </option>
                    <optgroup label=move || t_string!(i18n, history.tasks_group)>
                        {TASK_ACTIONS.iter().map(|&action| action_option(action)).collect_view()}
                    </optgroup>
                    <optgroup label=move || t_string!(i18n, history.categories_group)>
                        {CATEGORY_ACTIONS.iter().map(|&action| action_option(action)).collect_view()}
                    </optgroup>
                </select>
            </label>
            <label>
                <span class="sr-only">{t!(i18n, history.in_label)}</span>
                <select
                    class="filters-select"
                    class:is-set=move || filter.get().category.is_some()
                    on:change=move |event| {
                        let category = event_target_value(&event).parse().ok();
                        go.run(HistoryFilter { category, ..filter.get_untracked() });
                    }
                >
                    <option value="" selected=move || filter.get().category.is_none()>
                        {t!(i18n, history.everywhere)}
                    </option>
                    {categories}
                </select>
            </label>
            <label>
                <span class="sr-only">{t!(i18n, history.by_label)}</span>
                <select
                    class="filters-select"
                    class:is-set=move || filter.get().actor.is_some()
                    on:change=move |event| {
                        let actor = event_target_value(&event).parse().ok();
                        go.run(HistoryFilter { actor, ..filter.get_untracked() });
                    }
                >
                    <option value="" selected=move || filter.get().actor.is_none()>
                        {t!(i18n, history.anyone)}
                    </option>
                    {people_options}
                </select>
            </label>
        </div>
    }
}

/// A category's history, and the categories' in it.
#[component]
pub(crate) fn CategoryHistoryPage() -> impl IntoView {
    let i18n = use_i18n();
    let app = use_app();
    let params = use_params_map();
    let id = Memo::new(move |_| {
        params
            .read()
            .get("id")
            .and_then(|id| id.parse::<i64>().ok())
    });
    let category = Memo::new(move |_| id.get().and_then(|id| app.category(id)));
    let name = Signal::derive(move || {
        category
            .get()
            .map(|category| category_name(&category))
            .unwrap_or_default()
    });
    let source = Signal::derive(move || Source::Category(id.get().unwrap_or_default()));
    let missing = move || {
        app.categories.get().is_some_and(|loaded| loaded.is_ok()) && category.get().is_none()
    };
    let back = move || {
        category
            .get()
            .map(|category| category_url(&category))
            .unwrap_or_default()
    };

    view! {
        <Show when=move || !missing() fallback=NotFoundPage>
            <PageHead title=name>
                {move || {
                    let name = name.get();
                    t!(i18n, history.category_lede, <b> = <b />, <a> = <a class="action" href=back() />, name)
                }}
            </PageHead>
            <Show when=move || category.get().is_some()>
                <History source place=HistoryPlace::Category />
            </Show>
        </Show>
    }
}

/// The user's own settings' and account's history.
#[component]
pub(crate) fn MyHistoryPage() -> impl IntoView {
    let i18n = use_i18n();
    view! {
        <PageHead title=Signal::derive(move || t_string!(i18n, history.mine_title).to_owned())>
            {t!(i18n, history.mine_lede, <a> = <a class="action" href="/settings" />)}
        </PageHead>
        <History source=Signal::stored(Source::Mine) place=HistoryPlace::Feed />
    }
}
