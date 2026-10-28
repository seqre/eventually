use eventually_api::{RankedListQuery, Task, Urgency, Why};
use leptos::prelude::*;
use leptos_router::NavigateOptions;
use leptos_router::hooks::{use_location, use_navigate, use_query_map};

use crate::api::{self, RankedList};
use crate::components::{ListView, PageHead, Ranking, ServerError, TaskList};
use crate::effort;
use crate::family::Family;
use crate::format;
use crate::i18n::{t, t_string, use_i18n};
use crate::ranking::{self, AVAILABLE};
use crate::state::{category_name, date_locale, use_app};
use crate::tree;
use crate::words;

/// Next up, at `/`: the user's tasks with a deadline across all categories, ranked by deadline
/// pressure, with Whenever beside them (P7).
#[component]
pub(crate) fn NextUpPage() -> impl IntoView {
    view! { <ListPage ranking=Ranking::NextUp /> }
}

/// Whenever, at `/whenever`: the user's tasks without a deadline, the categories' orders merged
/// (P8).
#[component]
pub(crate) fn WheneverPage() -> impl IntoView {
    view! { <ListPage ranking=Ranking::Whenever /> }
}

/// Quick wins, at `/quick-wins`: the user's tasks with a small first estimate (P12).
#[component]
pub(crate) fn QuickWinsPage() -> impl IntoView {
    view! { <ListPage ranking=Ranking::QuickWins /> }
}

fn list_of(ranking: Ranking) -> RankedList {
    match ranking {
        Ranking::NextUp => RankedList::NextUp,
        Ranking::Whenever => RankedList::Whenever,
        Ranking::QuickWins => RankedList::QuickWins,
    }
}

/// What the filters ask for (P13), read from the page's query: `?available=15` minutes, and
/// `?category=` an ID, which includes its sub-categories.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
struct Filter {
    available: Option<i64>,
    category: Option<i64>,
}

impl Filter {
    fn query(self) -> RankedListQuery {
        RankedListQuery {
            available: self.available.map(effort::hours),
            category_id: self.category,
        }
    }

    /// The query string that keeps these filters, such as `?available=15&category=3`.
    fn search(self) -> String {
        let mut pairs = Vec::new();
        if let Some(available) = self.available {
            pairs.push(format!("available={available}"));
        }
        if let Some(category) = self.category {
            pairs.push(format!("category={category}"));
        }
        if pairs.is_empty() {
            String::new()
        } else {
            format!("?{}", pairs.join("&"))
        }
    }
}

/// A list across categories: its title, a line about it, the filters and the list.
#[component]
fn ListPage(ranking: Ranking) -> impl IntoView {
    let i18n = use_i18n();
    let app = use_app();
    let query = use_query_map();
    let filter = Memo::new(move |_| {
        let query = query.read();
        Filter {
            available: ranking::available(query.get("available").as_deref()),
            category: query.get("category").and_then(|id| id.parse().ok()),
        }
    });
    let tasks = LocalResource::new(move || {
        app.track_tasks();
        let query = filter.get().query();
        async move { api::ranked_list(list_of(ranking), &query).await }
    });
    let task_list = Signal::derive(move || tasks.get().and_then(Result::ok).unwrap_or_default());
    let loaded = move || tasks.get().is_some_and(|tasks| tasks.is_ok());
    let unreachable = move || matches!(tasks.get(), Some(Err(error)) if error.status == 0);

    let title = Signal::derive(move || {
        match ranking {
            Ranking::NextUp => t_string!(i18n, nav.next_up),
            Ranking::Whenever => t_string!(i18n, nav.whenever),
            Ranking::QuickWins => t_string!(i18n, nav.quick_wins),
        }
        .to_owned()
    });
    let filtered = move || filter.get() != Filter::default();
    // the way to Quick wins on a phone, whose tab bar has no room for it (P12)
    let quick_wins_link = move || {
        let on = app
            .user
            .with(|user| user.as_ref().is_some_and(|user| user.quick_wins));
        (on && ranking != Ranking::QuickWins).then(|| {
            view! {
                <a class="action" href=move || format!("/quick-wins{}", filter.get().search())>
                    {t!(i18n, lists.quick_wins_link)}
                </a>
            }
        })
    };
    let empty = move || loaded() && task_list.with(Vec::is_empty);

    let list = view! {
        <PageHead title>
            {move || loaded().then(|| view! { <Lede ranking tasks=task_list filter /> })}
            {move || unreachable().then(|| view! { <ServerError /> })}
        </PageHead>
        <div class="page-head-controls">
            <Filters filter />
            {quick_wins_link}
        </div>
        <TaskList tasks=task_list view=ListView::Ranked(ranking) />
        <Show when=move || empty() && filtered()>
            <p class="task-list-empty">{t!(i18n, lists.nothing_fits, <b> = <b />)}</p>
        </Show>
    };
    match ranking {
        Ranking::NextUp => view! {
            <div class="lists-page">
                <div>{list}</div>
                <WheneverRail filter />
            </div>
        }
        .into_any(),
        _ => view! {
            <div class="lists-page">
                <div>{list}</div>
            </div>
        }
        .into_any(),
    }
}

/// The line under the title: today and what's on the list, or what the filters narrowed it to.
#[component]
fn Lede(ranking: Ranking, tasks: Signal<Vec<Task>>, filter: Memo<Filter>) -> impl IntoView {
    let i18n = use_i18n();
    let app = use_app();
    let free_time = LocalResource::new(api::free_time);
    let today = move || {
        let locale = date_locale(i18n.get_locale_untracked());
        format::long_date(app.today(), locale)
    };
    let filters = move || {
        let filter = filter.get();
        let time = filter
            .available
            .map(|minutes| words::rounded(i18n, effort::hours(minutes)));
        let category = filter
            .category
            .and_then(|id| app.category(id))
            .map(|category| category_name(&category));
        match (time, category) {
            (Some(time), Some(category)) => {
                Some(t!(i18n, lists.showing_both, time, category).into_any())
            }
            (Some(time), None) => Some(t!(i18n, lists.showing_time, time).into_any()),
            (None, Some(category)) => Some(t!(i18n, lists.showing_category, category).into_any()),
            (None, None) => None,
        }
    };
    // the tasks the list ranks; sub-tasks follow their parent and aren't counted
    let tasks = Signal::derive(move || Family::of(tasks.get()).roots);
    let about = move || {
        tasks.with(|tasks| {
            let count = tasks.len();
            match ranking {
                Ranking::NextUp => next_up_lede(tasks),
                Ranking::Whenever if count == 0 => {
                    t!(i18n, lists.whenever_empty, <b> = <b />).into_any()
                }
                Ranking::Whenever => {
                    let waiting = tasks
                        .iter()
                        .filter(|task| matches!(task.why, Some(Why::Unranked { .. })))
                        .count();
                    let ordered = count - waiting;
                    if waiting == 0 {
                        t!(i18n, lists.whenever_none_waiting).into_any()
                    } else {
                        t!(i18n, lists.whenever_count, ordered, waiting).into_any()
                    }
                }
                Ranking::QuickWins => {
                    let limit = app
                        .user
                        .with(|user| user.as_ref().map(|user| user.quick_win_limit))
                        .unwrap_or(0.5);
                    let limit = words::rounded(i18n, limit);
                    if count == 0 {
                        t!(i18n, lists.quick_wins_empty, <b> = <b />, limit).into_any()
                    } else {
                        view! {
                            {t!(i18n, lists.quick_wins_lede, <b> = <b />, limit)}
                            " "
                            <a href="/settings#quick-wins">{t!(i18n, lists.quick_wins_limit)}</a>
                            "."
                        }
                        .into_any()
                    }
                }
            }
        })
    };
    // without free time, Next up counts calendar days, and says so
    let calendar = move || {
        let unset = free_time
            .get()
            .and_then(Result::ok)
            .is_some_and(|free_time| free_time.week.is_none());
        (ranking == Ranking::NextUp && unset && !tasks.with(Vec::is_empty)).then(|| {
            view! { " " {t!(i18n, lists.calendar, <a> = <a href="/settings#free-time" />)} }
        })
    };
    view! {
        {move || (ranking == Ranking::NextUp).then(|| format!("{}. ", today()))}
        {move || filters().unwrap_or_else(about)}
        {calendar}
    }
}

/// Next up's line: how many tasks there are, and the one that's overdue, if any.
fn next_up_lede(tasks: &[Task]) -> AnyView {
    let i18n = use_i18n();
    let count = tasks.len();
    if count == 0 {
        return t!(i18n, lists.nothing_due).into_any();
    }
    let overdue = tasks.first().and_then(|task| match task.why {
        Some(Why::Deadline {
            urgency: Urgency::Overdue { days },
            ..
        }) => Some((task.title.clone(), days)),
        _ => None,
    });
    match overdue {
        Some((title, 1)) => {
            t!(i18n, lists.next_up_overdue, <b> = <b />, title, count = move || count).into_any()
        }
        Some((title, days)) => {
            t!(i18n, lists.next_up_overdue_days, <b> = <b />, title, days, count = move || count)
                .into_any()
        }
        None => t!(i18n, lists.next_up_count, count = move || count).into_any(),
    }
}

/// "I have: any length, 15 min, 30 min, 1 h, 2 h" and the category, kept in the page's query.
#[component]
fn Filters(filter: Memo<Filter>) -> impl IntoView {
    let i18n = use_i18n();
    let app = use_app();
    let navigate = use_navigate();
    let location = use_location();
    let go = Callback::new(move |next: Filter| {
        let path = location.pathname.get_untracked();
        navigate(
            &format!("{path}{}", next.search()),
            NavigateOptions {
                replace: true,
                scroll: false,
                ..NavigateOptions::default()
            },
        );
    });
    let times = AVAILABLE
        .into_iter()
        .map(|available| {
            let label = move || match available {
                None => t_string!(i18n, lists.any_length).to_owned(),
                Some(minutes) => words::rounded(i18n, effort::hours(minutes)),
            };
            let aria = move || {
                available.map(|_| {
                    let time = label();
                    t_string!(i18n, lists.have_label, time).to_string()
                })
            };
            view! {
                <button
                    type="button"
                    class="filters-button"
                    aria-label=aria
                    aria-pressed=move || (filter.get().available == available).to_string()
                    on:click=move |_| go.run(Filter { available, ..filter.get_untracked() })
                >
                    {label}
                </button>
            }
        })
        .collect_view();
    let options = move || {
        tree::tree(&app.category_list())
            .into_iter()
            .map(|node| {
                let id = node.category.id;
                let indent = "\u{2003}".repeat(node.depth);
                view! {
                    <option value=id.to_string() selected=move || filter.get().category == Some(id)>
                        {indent}{category_name(&node.category)}
                    </option>
                }
            })
            .collect_view()
    };
    view! {
        <div class="filters" role="group" aria-label=move || t_string!(i18n, lists.filter)>
            <span class="filters-lead" aria-hidden="true">{t!(i18n, lists.have)}</span>
            {times}
            <label>
                <span class="sr-only">{t!(i18n, lists.category_label)}</span>
                <select
                    class="filters-select"
                    class:is-set=move || filter.get().category.is_some()
                    on:change=move |event| {
                        let category = event_target_value(&event).parse().ok();
                        go.run(Filter { category, ..filter.get_untracked() });
                    }
                >
                    <option value="" selected=move || filter.get().category.is_none()>
                        {t!(i18n, lists.all_categories)}
                    </option>
                    {options}
                </select>
            </label>
        </div>
    }
}

/// The top of Whenever beside Next up, with the same filters (P8).
#[component]
fn WheneverRail(filter: Memo<Filter>) -> impl IntoView {
    let i18n = use_i18n();
    let app = use_app();
    let tasks = LocalResource::new(move || {
        app.track_tasks();
        let query = filter.get().query();
        async move { api::ranked_list(RankedList::Whenever, &query).await }
    });
    // the rail shows the tasks the list ranks, without their sub-tasks
    let list = move || Family::of(tasks.get().and_then(Result::ok).unwrap_or_default()).roots;
    let items = move || {
        let tasks = list();
        let places = ranking::places(&tasks, false);
        tasks
            .into_iter()
            .filter(|task| places.contains_key(&task.id))
            .take(6)
            .map(|task| {
                let place = places[&task.id];
                let category = app
                    .category(task.category_id)
                    .map(|category| category_name(&category))
                    .unwrap_or_default();
                let left = match task.remaining_effort {
                    Some(left) => words::rounded(i18n, left).into_any(),
                    None => view! { <span class="tag">{t!(i18n, effort.no_estimate)}</span> }
                        .into_any(),
                };
                view! {
                    <li class="rail-item">
                        <span class="rail-rank">
                            {place.number}
                            {place.tied.then(|| view! {
                                "=" <span class="sr-only">" "{t!(i18n, order.tied)}</span>
                            })}
                        </span>
                        <span class="rail-text">
                            <a class="rail-title" href=format!("/tasks/{}", task.id)>{task.title}</a>
                            <span class="rail-meta">{category}</span>
                        </span>
                        <span class="rail-num">{left}</span>
                    </li>
                }
            })
            .collect_view()
    };
    let count = move || list().len();
    let waiting = move || {
        list()
            .iter()
            .filter(|task| matches!(task.why, Some(Why::Unranked { .. })))
            .count()
    };
    let all_href = move || format!("/whenever{}", filter.get().search());
    view! {
        <aside class="rail" aria-labelledby="whenever-rail">
            <section>
                <h2 class="rail-heading" id="whenever-rail">
                    {t!(i18n, lists.whenever_rail)}
                    <span>{move || t!(i18n, lists.rail_count, count = count)}</span>
                </h2>
                <ol class="rail-list">{items}</ol>
                <p class="rail-more">
                    <a class="action" href=all_href>{move || t!(i18n, lists.show_all, count = count)}</a>
                    {move || {
                        let count = waiting();
                        (count > 0).then(|| view! {
                            <a class="action" href=move || format!("{}#unranked", all_href())>
                                {t!(i18n, lists.waiting, count = move || count)}
                            </a>
                        })
                    }}
                </p>
            </section>
        </aside>
    }
}
