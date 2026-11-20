//! Statistics (R1–R9): how the work went over time, at `/statistics`, narrowed down by period,
//! week or month, category and whose tasks, kept in the page's query with the estimate the time
//! logged is set against. Styles: `style/components/statistics.css`.

use eventually_api::{
    Statistics, StatisticsBy, StatisticsPeriod, StatisticsQuery, StatisticsWhose,
};
use leptos::prelude::*;
use leptos_router::NavigateOptions;
use leptos_router::hooks::{use_navigate, use_query_map};

use crate::api;
use crate::components::{Against, PageHead, ServerError, StatisticsOutline, StatisticsSections};
use crate::i18n::{t, t_string, use_i18n};
use crate::state::{category_name, use_app};
use crate::tree;

/// The periods offered, in the order of their buttons.
const PERIODS: [StatisticsPeriod; 4] = [
    StatisticsPeriod::Weeks4,
    StatisticsPeriod::Months3,
    StatisticsPeriod::Year,
    StatisticsPeriod::All,
];

/// What the filters ask for, read from the page's query: `?period=4w|1y|all` (3 months without
/// it), `?by=month`, `?category=` an ID and `?whose=mine`, and `?estimate=current` for the time
/// logged against the current estimate rather than the first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
struct Filter {
    period: StatisticsPeriod,
    by: StatisticsBy,
    category: Option<i64>,
    whose: StatisticsWhose,
    against: Against,
}

fn period_code(period: StatisticsPeriod) -> &'static str {
    match period {
        StatisticsPeriod::Weeks4 => "4w",
        StatisticsPeriod::Months3 => "3m",
        StatisticsPeriod::Year => "1y",
        StatisticsPeriod::All => "all",
    }
}

impl Filter {
    fn query(self) -> StatisticsQuery {
        StatisticsQuery {
            period: self.period,
            by: self.by,
            category_id: self.category,
            whose: self.whose,
        }
    }

    /// The query string that keeps these filters, leaving out what is as it is by default.
    fn search(self) -> String {
        let mut pairs = Vec::new();
        if self.period != StatisticsPeriod::default() {
            pairs.push(format!("period={}", period_code(self.period)));
        }
        if self.by == StatisticsBy::Month {
            pairs.push("by=month".to_owned());
        }
        if let Some(category) = self.category {
            pairs.push(format!("category={category}"));
        }
        if self.whose == StatisticsWhose::Mine {
            pairs.push("whose=mine".to_owned());
        }
        if self.against == Against::Current {
            pairs.push("estimate=current".to_owned());
        }
        if pairs.is_empty() {
            String::new()
        } else {
            format!("?{}", pairs.join("&"))
        }
    }
}

/// Goes to the page with these filters, in place of the one before.
fn go() -> Callback<Filter> {
    let navigate = use_navigate();
    Callback::new(move |next: Filter| {
        navigate(
            &format!("/statistics{}", next.search()),
            NavigateOptions {
                replace: true,
                scroll: false,
                ..NavigateOptions::default()
            },
        );
    })
}

#[component]
pub(crate) fn StatisticsPage() -> impl IntoView {
    let i18n = use_i18n();
    let app = use_app();
    let query = use_query_map();
    let filter = Memo::new(move |_| {
        let query = query.read();
        Filter {
            period: PERIODS
                .into_iter()
                .find(|&period| query.get("period").as_deref() == Some(period_code(period)))
                .unwrap_or_default(),
            by: if query.get("by").as_deref() == Some("month") {
                StatisticsBy::Month
            } else {
                StatisticsBy::Week
            },
            category: query.get("category").and_then(|id| id.parse().ok()),
            whose: if query.get("whose").as_deref() == Some("mine") {
                StatisticsWhose::Mine
            } else {
                StatisticsWhose::Everyone
            },
            against: if query.get("estimate").as_deref() == Some("current") {
                Against::Current
            } else {
                Against::First
            },
        }
    });
    let go = go();
    // the estimate is chosen on the page, without asking the server again
    let query = Memo::new(move |_| filter.get().query());
    let statistics = LocalResource::new(move || {
        app.track_tasks();
        let query = query.get();
        async move { api::statistics(&query).await }
    });
    let against = Signal::derive(move || filter.get().against);
    let set_against = Callback::new(move |against| {
        go.run(Filter {
            against,
            ..filter.get_untracked()
        });
    });
    let loaded = Signal::derive(move || statistics.get().and_then(Result::ok));
    let unreachable = move || matches!(statistics.get(), Some(Err(error)) if error.status == 0);

    let figures = ViewFn::from(move || {
        move || {
            loaded
                .get()
                .map(|statistics| view! { <Figures statistics /> })
        }
    });
    let quiet = |statistics: &Statistics| {
        statistics.buckets.iter().all(|bucket| {
            bucket.created + bucket.completed + bucket.rejected + bucket.skipped + bucket.open == 0
        })
    };
    let body = move || {
        loaded.get().map(|statistics| {
            if quiet(&statistics) {
                view! { <p class="statistics-empty">{t!(i18n, statistics.empty)}</p> }.into_any()
            } else {
                view! { <StatisticsSections statistics against set_against /> }.into_any()
            }
        })
    };

    // the outline beside the page, from 1280px
    let outline = move || {
        loaded
            .get()
            .filter(|statistics| !quiet(statistics))
            .map(|statistics| view! { <StatisticsOutline statistics /> })
    };

    view! {
        <div class="statistics-page">
            <div class="statistics-main">
                <PageHead title=Signal::derive(move || t_string!(i18n, statistics.title).to_owned()) figures=Some(figures)>
                    {t!(i18n, statistics.lede)}
                    {move || unreachable().then(|| view! { " " <ServerError /> })}
                </PageHead>
                <Filters filter go />
                {body}
            </div>
            {outline}
        </div>
    }
}

/// The period's totals beside the title: created, closed, and open now.
#[component]
fn Figures(statistics: Statistics) -> impl IntoView {
    let i18n = use_i18n();
    let created: u32 = statistics.buckets.iter().map(|bucket| bucket.created).sum();
    let closed: u32 = statistics
        .buckets
        .iter()
        .map(|bucket| bucket.completed + bucket.rejected + bucket.skipped)
        .sum();
    let open = statistics.buckets.last().map_or(0, |bucket| bucket.open);
    view! {
        <div class="pace-figures" role="group" aria-label=move || t_string!(i18n, statistics.figures_label)>
            <div class="effort-figure">
                <span class="effort-figure-value">{created}</span>
                <span class="effort-figure-unit">{t!(i18n, statistics.figure_created)}</span>
            </div>
            <div class="effort-figure">
                <span class="effort-figure-value">{closed}</span>
                <span class="effort-figure-unit">{t!(i18n, statistics.figure_closed)}</span>
            </div>
            <div class="effort-figure">
                <span class="effort-figure-value">{open}</span>
                <span class="effort-figure-unit">{t!(i18n, statistics.figure_open)}</span>
            </div>
        </div>
    }
}

/// The period, week or month, category and whose tasks, kept in the page's query.
#[component]
fn Filters(filter: Memo<Filter>, go: Callback<Filter>) -> impl IntoView {
    let i18n = use_i18n();
    let app = use_app();
    let periods = PERIODS
        .into_iter()
        .map(|period| {
            let label = move || match period {
                StatisticsPeriod::Weeks4 => t_string!(i18n, statistics.period_4w),
                StatisticsPeriod::Months3 => t_string!(i18n, statistics.period_3m),
                StatisticsPeriod::Year => t_string!(i18n, statistics.period_1y),
                StatisticsPeriod::All => t_string!(i18n, statistics.period_all),
            };
            view! {
                <button
                    type="button"
                    class="filters-button"
                    aria-pressed=move || (filter.get().period == period).to_string()
                    on:click=move |_| go.run(Filter { period, ..filter.get_untracked() })
                >
                    {label}
                </button>
            }
        })
        .collect_view();
    let categories = move || {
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
        <div class="filters statistics-filters" role="group" aria-label=move || t_string!(i18n, statistics.filter)>
            <span class="filters-lead" aria-hidden="true">{t!(i18n, statistics.show)}</span>
            {periods}
            <label>
                <span class="sr-only">{t!(i18n, statistics.by_label)}</span>
                <select
                    class="filters-select"
                    class:is-set=move || filter.get().by == StatisticsBy::Month
                    on:change=move |event| {
                        let by = if event_target_value(&event) == "month" {
                            StatisticsBy::Month
                        } else {
                            StatisticsBy::Week
                        };
                        go.run(Filter { by, ..filter.get_untracked() });
                    }
                >
                    <option value="week" selected=move || filter.get().by == StatisticsBy::Week>
                        {t!(i18n, statistics.by_week)}
                    </option>
                    <option value="month" selected=move || filter.get().by == StatisticsBy::Month>
                        {t!(i18n, statistics.by_month)}
                    </option>
                </select>
            </label>
            <label>
                <span class="sr-only">{t!(i18n, statistics.category_label)}</span>
                <select
                    class="filters-select"
                    class:is-set=move || filter.get().category.is_some()
                    on:change=move |event| {
                        let category = event_target_value(&event).parse().ok();
                        go.run(Filter { category, ..filter.get_untracked() });
                    }
                >
                    <option value="" selected=move || filter.get().category.is_none()>
                        {t!(i18n, statistics.all_categories)}
                    </option>
                    {categories}
                </select>
            </label>
            <label>
                <span class="sr-only">{t!(i18n, statistics.whose_label)}</span>
                <select
                    class="filters-select"
                    class:is-set=move || filter.get().whose == StatisticsWhose::Mine
                    on:change=move |event| {
                        let whose = if event_target_value(&event) == "mine" {
                            StatisticsWhose::Mine
                        } else {
                            StatisticsWhose::Everyone
                        };
                        go.run(Filter { whose, ..filter.get_untracked() });
                    }
                >
                    <option value="everyone" selected=move || filter.get().whose == StatisticsWhose::Everyone>
                        {t!(i18n, statistics.everyone)}
                    </option>
                    <option value="mine" selected=move || filter.get().whose == StatisticsWhose::Mine>
                        {t!(i18n, statistics.mine)}
                    </option>
                </select>
            </label>
        </div>
    }
}
