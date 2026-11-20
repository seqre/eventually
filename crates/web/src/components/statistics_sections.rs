//! The sections of the Statistics page (R2–R9), each a chart of the same figures with its own
//! heading, which the links at the top of the page jump to. Styles:
//! `style/components/statistics.css`.

use eventually_api::{
    AgeBand, Statistics, StatisticsBucket, StatisticsBy, StatisticsCategory, StatisticsRatios,
};
use jiff::ToSpan;
use jiff::civil::{Date, date};
use leptos::prelude::*;

use crate::components::statistics_chart::{
    ColumnChart, Key, Line, Panel, Scale, Stack, Table, TimeChart,
};
use crate::format;
use crate::i18n::{t, t_string, use_i18n};
use crate::state::{category_name, date_locale, use_app};
use crate::tree;
use crate::words;

type I18n = leptos_i18n::I18nContext<crate::i18n::Locale>;

/// Which estimate the time logged is set against (R5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum Against {
    /// The first estimate each task was given.
    #[default]
    First,
    /// The estimate each has now.
    Current,
}

/// The sections, in the page's order, each with the ID its link jumps to.
const SECTIONS: [&str; 7] = [
    "statistics-created",
    "statistics-estimate",
    "statistics-lifetime",
    "statistics-deadlines",
    "statistics-categories",
    "statistics-age",
    "statistics-weekdays",
];

/// The charts, in the page's order, each with the ID the outline links to it by.
const CHARTS: [&str; 9] = [
    "statistics-created-chart",
    "statistics-estimate-chart",
    "statistics-estimate-categories",
    "statistics-lifetime-chart",
    "statistics-deadlines-chart",
    "statistics-categories-chart",
    "statistics-age-chart",
    "statistics-weekdays-completed",
    "statistics-weekdays-logged",
];

fn section_name(i18n: I18n, id: &str) -> &'static str {
    match id {
        "statistics-created" => t_string!(i18n, statistics.section_created),
        "statistics-estimate" => t_string!(i18n, statistics.section_estimate),
        "statistics-lifetime" => t_string!(i18n, statistics.section_lifetime),
        "statistics-deadlines" => t_string!(i18n, statistics.section_deadlines),
        "statistics-categories" => t_string!(i18n, statistics.section_categories),
        "statistics-age" => t_string!(i18n, statistics.section_age),
        _ => t_string!(i18n, statistics.section_weekdays),
    }
}

/// A section of the outline: its ID and name, and the charts in it that are drawn, each with its
/// ID and title.
type Outlined = (&'static str, &'static str, Vec<(&'static str, String)>);

/// The sections of the page and the charts drawn in them, by the same rules the sections
/// follow, for the outline beside them.
fn outline(i18n: I18n, statistics: &Statistics) -> Vec<Outlined> {
    let by = statistics.by;
    let buckets = &statistics.buckets;
    let pick = |weeks: &'static str, months: &'static str| match by {
        StatisticsBy::Week => weeks,
        StatisticsBy::Month => months,
    };
    let chart = |id: &'static str, title: &str| (id, title.to_owned());
    let estimated = buckets
        .iter()
        .any(|bucket| bucket.estimate.first.tasks + bucket.estimate.current.tasks > 0);
    let completed = buckets.iter().any(|bucket| bucket.lifetime.tasks > 0);
    let dated = buckets
        .iter()
        .any(|bucket| bucket.on_time + bucket.late > 0);
    let categorised = statistics
        .categories
        .iter()
        .any(|row| row.open > 0 || row.completed > 0 || row.hours_left > 0.0);
    let waiting = statistics.age.spread.tasks > 0;
    let charts = [
        vec![
            chart(CHARTS[0], t_string!(i18n, statistics.title_created)),
            chart(
                CHARTS[0],
                pick(
                    t_string!(i18n, statistics.title_open_weeks),
                    t_string!(i18n, statistics.title_open_months),
                ),
            ),
        ],
        if estimated {
            vec![
                chart(
                    CHARTS[1],
                    pick(
                        t_string!(i18n, statistics.title_ratio_weeks),
                        t_string!(i18n, statistics.title_ratio_months),
                    ),
                ),
                chart(
                    CHARTS[2],
                    t_string!(i18n, statistics.title_ratio_categories),
                ),
            ]
        } else {
            Vec::new()
        },
        if completed {
            vec![chart(
                CHARTS[3],
                pick(
                    t_string!(i18n, statistics.title_lifetime_weeks),
                    t_string!(i18n, statistics.title_lifetime_months),
                ),
            )]
        } else {
            Vec::new()
        },
        if dated {
            vec![chart(
                CHARTS[4],
                pick(
                    t_string!(i18n, statistics.title_deadlines_weeks),
                    t_string!(i18n, statistics.title_deadlines_months),
                ),
            )]
        } else {
            Vec::new()
        },
        if categorised {
            vec![chart(
                CHARTS[5],
                t_string!(i18n, statistics.title_categories),
            )]
        } else {
            Vec::new()
        },
        if waiting {
            vec![chart(CHARTS[6], t_string!(i18n, statistics.title_age))]
        } else {
            Vec::new()
        },
        vec![
            chart(
                CHARTS[7],
                t_string!(i18n, statistics.title_weekday_completed),
            ),
            chart(CHARTS[8], t_string!(i18n, statistics.title_weekday_logged)),
        ],
    ];
    SECTIONS
        .into_iter()
        .zip(charts)
        .map(|(id, charts)| (id, section_name(i18n, id), charts))
        .collect()
}

/// Scrolls the page to the element with this ID: a link to it would be taken by the router for
/// another page.
fn scroll_to(id: &str) {
    if let Some(element) = document().get_element_by_id(id) {
        element.scroll_into_view();
    }
}

/// How far below the top of the window a section's top has to have come to be the one being
/// read.
const READING_LINE: f64 = 160.0;

/// The outline of the page beside it (R1): each section and the charts in it, as links to them,
/// with the section being read marked.
#[component]
pub(crate) fn StatisticsOutline(statistics: Statistics) -> impl IntoView {
    let i18n = use_i18n();
    let reading = RwSignal::new(SECTIONS[0]);
    let follow = move || {
        let mut current = SECTIONS[0];
        for id in SECTIONS {
            if let Some(section) = document().get_element_by_id(id)
                && section.get_bounding_client_rect().top() <= READING_LINE
            {
                current = id;
            }
        }
        if reading.get_untracked() != current {
            reading.set(current);
        }
    };
    let scrolling = window_event_listener(leptos::ev::scroll, move |_| follow());
    on_cleanup(move || scrolling.remove());
    request_animation_frame(follow);

    let sections = StoredValue::new(statistics)
        .with_value(|statistics| outline(i18n, statistics))
        .into_iter()
        .map(|(id, name, charts)| {
            let charts = (!charts.is_empty()).then(|| {
                let items = charts
                    .into_iter()
                    .map(|(chart, title)| {
                        view! {
                            <li>
                                <a
                                    class="statistics-outline-chart"
                                    href=format!("#{chart}")
                                    on:click=move |event| {
                                        event.prevent_default();
                                        scroll_to(chart);
                                    }
                                >
                                    {title}
                                </a>
                            </li>
                        }
                    })
                    .collect_view();
                view! { <ul>{items}</ul> }
            });
            view! {
                <li class:is-reading=move || reading.get() == id>
                    <a
                        class="statistics-outline-section"
                        href=format!("#{id}")
                        aria-current=move || (reading.get() == id).then_some("location")
                        on:click=move |event| {
                            event.prevent_default();
                            scroll_to(id);
                        }
                    >
                        {name}
                    </a>
                    {charts}
                </li>
            }
        })
        .collect_view();
    view! {
        <aside class="rail statistics-outline" aria-labelledby="statistics-outline">
            <nav aria-labelledby="statistics-outline">
                <h2 class="rail-heading" id="statistics-outline">{t!(i18n, statistics.outline)}</h2>
                <ol class="statistics-outline-list">{sections}</ol>
            </nav>
        </aside>
    }
}

/// Every section of the page, after the links that jump to them.
#[component]
pub(crate) fn StatisticsSections(
    statistics: Statistics,
    against: Signal<Against>,
    set_against: Callback<Against>,
) -> impl IntoView {
    let i18n = use_i18n();
    let links = SECTIONS
        .into_iter()
        .map(|id| {
            view! {
                <li>
                    <a
                        href=format!("#{id}")
                        // the router would take the link for another page
                        on:click=move |event| {
                            event.prevent_default();
                            scroll_to(id);
                        }
                    >
                        {section_name(i18n, id)}
                    </a>
                </li>
            }
        })
        .collect_view();
    let Statistics {
        by,
        buckets,
        categories,
        age,
        weekdays,
    } = statistics;
    let buckets = StoredValue::new(buckets);
    let categories = StoredValue::new(categories);
    let first = buckets.with_value(|buckets| buckets.first().map(|bucket| bucket.first));
    view! {
        <nav class="statistics-jump" aria-label=move || t_string!(i18n, statistics.jump_label)>
            <ul>{links}</ul>
        </nav>
        <Section id=SECTIONS[0]>
            {buckets.with_value(|buckets| created_chart(i18n, by, buckets))}
        </Section>
        <Section id=SECTIONS[1]>
            <EstimateSection by buckets categories against set_against />
        </Section>
        <Section id=SECTIONS[2]>
            {buckets.with_value(|buckets| lifetime_chart(i18n, by, buckets))}
        </Section>
        <Section id=SECTIONS[3]>
            {buckets.with_value(|buckets| deadlines_chart(i18n, by, buckets))}
        </Section>
        <Section id=SECTIONS[4]>
            {categories.with_value(|categories| view! { <CategoriesTable categories=categories.clone() /> })}
        </Section>
        <Section id=SECTIONS[5]>
            {age_chart(i18n, &age)}
        </Section>
        <Section id=SECTIONS[6]>
            {weekdays_charts(i18n, &weekdays, first)}
        </Section>
    }
}

/// A section of the page under its heading.
#[component]
fn Section(id: &'static str, children: Children) -> impl IntoView {
    let i18n = use_i18n();
    let heading = format!("{id}-heading");
    let labelled = heading.clone();
    view! {
        <section class="statistics-section" id=id aria-labelledby=labelled>
            <h2 class="statistics-heading" id=heading>{section_name(i18n, id)}</h2>
            {children()}
        </section>
    }
}

fn empty(text: &'static str) -> AnyView {
    view! { <p class="statistics-empty">{text}</p> }.into_any()
}

fn firsts(buckets: &[StatisticsBucket]) -> Vec<Date> {
    buckets.iter().map(|bucket| bucket.first).collect()
}

/// Where the period starts and ends, for the sentences for screen readers.
fn span(i18n: I18n, buckets: &[StatisticsBucket]) -> (String, String) {
    let today = use_app().today();
    let locale = date_locale(i18n.get_locale_untracked());
    let day = |day: Option<Date>| {
        day.map(|day| format::short_date(day, today, locale))
            .unwrap_or_default()
    };
    (
        day(buckets.first().map(|bucket| bucket.first)),
        day(buckets.last().map(|bucket| bucket.last)),
    )
}

fn names(i18n: I18n, by: StatisticsBy, buckets: &[StatisticsBucket]) -> Vec<String> {
    let today = use_app().today();
    buckets
        .iter()
        .map(|bucket| {
            crate::components::statistics_chart::bucket_name(i18n, by, bucket.first, today)
        })
        .collect()
}

fn key(class: &'static str, label: &str) -> Key {
    Key {
        class,
        label: label.to_owned(),
    }
}

fn tenths(i18n: I18n, value: f64) -> String {
    format::tenths(value, date_locale(i18n.get_locale_untracked()))
}

#[expect(clippy::cast_possible_truncation, reason = "days in a lifetime")]
fn days(i18n: I18n, days: f64) -> String {
    let count = days.round() as i32;
    t_string!(i18n, statistics.days, count).to_string()
}

fn closed(bucket: &StatisticsBucket) -> u32 {
    bucket.completed + bucket.skipped + bucket.rejected
}

/// The tasks created and closed in each week or month, and those open at the end of each (R2,
/// R3).
/// The columns of tasks created and closed, and the strip of those open (R2, R3).
fn created_panels(i18n: I18n, by: StatisticsBy, buckets: &[StatisticsBucket]) -> Vec<Panel> {
    let values =
        |field: fn(&StatisticsBucket) -> u32| buckets.iter().map(field).collect::<Vec<_>>();
    let stack = |class, field, outlined| Stack {
        class,
        values: values(field),
        outlined,
    };
    let strip = match by {
        StatisticsBy::Week => t_string!(i18n, statistics.title_open_weeks),
        StatisticsBy::Month => t_string!(i18n, statistics.title_open_months),
    };
    vec![
        Panel::Columns {
            title: t_string!(i18n, statistics.title_created).to_owned(),
            columns: vec![
                vec![stack("statistics-created", |bucket| bucket.created, false)],
                vec![
                    stack("statistics-completed", |bucket| bucket.completed, false),
                    stack("statistics-skipped", |bucket| bucket.skipped, false),
                    stack("statistics-rejected", |bucket| bucket.rejected, true),
                ],
            ],
            key: vec![
                key(
                    "statistics-key-created",
                    t_string!(i18n, statistics.key_created),
                ),
                key(
                    "statistics-key-completed",
                    t_string!(i18n, statistics.key_completed),
                ),
                key(
                    "statistics-key-skipped",
                    t_string!(i18n, statistics.key_skipped),
                ),
                key(
                    "statistics-key-rejected",
                    t_string!(i18n, statistics.key_rejected),
                ),
            ],
        },
        Panel::Lines {
            title: strip.to_owned(),
            lines: vec![Line {
                class: "statistics-open",
                values: buckets
                    .iter()
                    .map(|bucket| Some(f64::from(bucket.open)))
                    .collect(),
                dots: true,
            }],
            scale: Scale::Count,
            key: vec![key(
                "statistics-key-open",
                t_string!(i18n, statistics.key_open),
            )],
        },
    ]
}

fn created_chart(i18n: I18n, by: StatisticsBy, buckets: &[StatisticsBucket]) -> AnyView {
    let panels = created_panels(i18n, by, buckets);
    let names = names(i18n, by, buckets);
    let pointed = names
        .iter()
        .zip(buckets)
        .map(|(name, bucket)| {
            let StatisticsBucket {
                created,
                completed,
                rejected,
                skipped,
                open,
                ..
            } = *bucket;
            t_string!(
                i18n,
                statistics.pointed,
                bucket = name,
                created,
                completed,
                rejected,
                skipped,
                open
            )
            .to_string()
        })
        .collect();
    let table = Table {
        heads: vec![
            t_string!(i18n, statistics.key_created).to_owned(),
            t_string!(i18n, statistics.key_completed).to_owned(),
            t_string!(i18n, statistics.key_rejected).to_owned(),
            t_string!(i18n, statistics.key_skipped).to_owned(),
            t_string!(i18n, statistics.key_open).to_owned(),
        ],
        rows: buckets
            .iter()
            .map(|bucket| {
                [
                    bucket.created,
                    bucket.completed,
                    bucket.rejected,
                    bucket.skipped,
                    bucket.open,
                ]
                .map(|n| n.to_string())
                .to_vec()
            })
            .collect(),
    };
    view! {
        <TimeChart
            id=CHARTS[0]
            label=t_string!(i18n, statistics.chart_label).to_owned()
            summary=created_summary(i18n, by, buckets)
            by
            firsts=firsts(buckets)
            panels
            pointed
            table
        />
    }
    .into_any()
}

/// What the chart of created and closed tasks shows, in words, for screen readers.
fn created_summary(i18n: I18n, by: StatisticsBy, buckets: &[StatisticsBucket]) -> String {
    let (Some(first), Some(last)) = (buckets.first(), buckets.last()) else {
        return String::new();
    };
    let sum = |field: fn(&StatisticsBucket) -> u32| buckets.iter().map(field).sum::<u32>();
    let created = sum(|bucket| bucket.created);
    let completed = sum(|bucket| bucket.completed);
    let rejected = sum(|bucket| bucket.rejected);
    let skipped = sum(|bucket| bucket.skipped);
    let (from, to) = span(i18n, buckets);
    let lead = match by {
        StatisticsBy::Week => t_string!(
            i18n,
            statistics.summary_weeks,
            from,
            to,
            created,
            completed,
            rejected,
            skipped
        )
        .to_string(),
        StatisticsBy::Month => t_string!(
            i18n,
            statistics.summary_months,
            from,
            to,
            created,
            completed,
            rejected,
            skipped
        )
        .to_string(),
    };
    // open before the first week or month: what was open at its end, less what came in it
    let open = last.open;
    let before = (first.open + closed(first)).saturating_sub(first.created);
    let change = open.abs_diff(before);
    let tail = match open.cmp(&before) {
        std::cmp::Ordering::Greater => {
            t_string!(i18n, statistics.summary_more, open, change).to_string()
        }
        std::cmp::Ordering::Less => {
            t_string!(i18n, statistics.summary_fewer, open, change).to_string()
        }
        std::cmp::Ordering::Equal => t_string!(i18n, statistics.summary_same, open).to_string(),
    };
    format!("{lead} {tail}")
}

fn ratios(against: Against, estimate: &eventually_api::StatisticsEstimates) -> StatisticsRatios {
    match against {
        Against::First => estimate.first,
        Against::Current => estimate.current,
    }
}

fn ratio(i18n: I18n, ratio: f64) -> String {
    format!("{}×", tenths(i18n, ratio))
}

/// The lowest and highest of `values`, if there are any.
fn range(values: impl Iterator<Item = f64>) -> Option<(f64, f64)> {
    values.fold(None, |range, value| match range {
        None => Some((value, value)),
        Some((low, high)) => Some((f64::min(low, value), f64::max(high, value))),
    })
}

/// The time logged on the tasks completed in each week or month against their estimates, with
/// a switch between the first estimate and the current one, and the same by category (R5).
#[component]
fn EstimateSection(
    by: StatisticsBy,
    buckets: StoredValue<Vec<StatisticsBucket>>,
    categories: StoredValue<Vec<StatisticsCategory>>,
    against: Signal<Against>,
    set_against: Callback<Against>,
) -> impl IntoView {
    let i18n = use_i18n();
    let switch = [Against::First, Against::Current]
        .into_iter()
        .map(|choice| {
            let label = move || match choice {
                Against::First => t_string!(i18n, statistics.estimate_first),
                Against::Current => t_string!(i18n, statistics.estimate_current),
            };
            view! {
                <button
                    type="button"
                    class="filters-button"
                    aria-pressed=move || (against.get() == choice).to_string()
                    on:click=move |_| set_against.run(choice)
                >
                    {label}
                </button>
            }
        })
        .collect_view();
    let chart = move || {
        let against = against.get();
        buckets.with_value(|buckets| {
            let tasks: u32 = buckets
                .iter()
                .map(|bucket| ratios(against, &bucket.estimate).tasks)
                .sum();
            if tasks == 0 {
                return empty(t_string!(i18n, statistics.estimate_empty));
            }
            view! {
                {estimate_chart(i18n, by, buckets, against)}
                {categories.with_value(|categories| estimate_by_category(i18n, categories, against))}
            }
            .into_any()
        })
    };
    view! {
        <div class="filters statistics-switch" role="group" aria-label=move || t_string!(i18n, statistics.estimate_switch)>
            <span class="filters-lead" aria-hidden="true">{t!(i18n, statistics.estimate_against)}</span>
            {switch}
        </div>
        {chart}
    }
}

fn estimate_chart(
    i18n: I18n,
    by: StatisticsBy,
    buckets: &[StatisticsBucket],
    against: Against,
) -> AnyView {
    let each = buckets
        .iter()
        .map(|bucket| ratios(against, &bucket.estimate))
        .collect::<Vec<_>>();
    let title = match by {
        StatisticsBy::Week => t_string!(i18n, statistics.title_ratio_weeks),
        StatisticsBy::Month => t_string!(i18n, statistics.title_ratio_months),
    };
    let panels = vec![Panel::Lines {
        title: title.to_owned(),
        lines: vec![Line {
            class: "statistics-ratio",
            values: each.iter().map(|ratios| ratios.median).collect(),
            dots: true,
        }],
        scale: Scale::Ratio,
        key: vec![
            key(
                "statistics-key-ratio",
                t_string!(i18n, statistics.key_ratio),
            ),
            key(
                "statistics-key-reference",
                t_string!(i18n, statistics.key_reference),
            ),
        ],
    }];
    let names = names(i18n, by, buckets);
    let pointed = names
        .iter()
        .zip(&each)
        .map(|(name, ratios)| match ratios.median {
            Some(median) => t_string!(
                i18n,
                statistics.pointed_ratio,
                bucket = name,
                over = ratios.over,
                tasks = ratios.tasks,
                ratio = ratio(i18n, median)
            )
            .to_string(),
            None => t_string!(i18n, statistics.pointed_ratio_none, bucket = name).to_string(),
        })
        .collect();
    let table = Table {
        heads: vec![
            t_string!(i18n, statistics.head_tasks).to_owned(),
            t_string!(i18n, statistics.head_over).to_owned(),
            t_string!(i18n, statistics.head_median).to_owned(),
        ],
        rows: each
            .iter()
            .map(|ratios| {
                vec![
                    ratios.tasks.to_string(),
                    ratios.over.to_string(),
                    ratios
                        .median
                        .map(|median| ratio(i18n, median))
                        .unwrap_or_default(),
                ]
            })
            .collect(),
    };
    let (from, to) = span(i18n, buckets);
    let tasks: u32 = each.iter().map(|ratios| ratios.tasks).sum();
    let over: u32 = each.iter().map(|ratios| ratios.over).sum();
    let (low, high) = range(each.iter().filter_map(|ratios| ratios.median)).unwrap_or_default();
    let summary = t_string!(
        i18n,
        statistics.summary_ratio,
        from,
        to,
        over,
        tasks,
        low = ratio(i18n, low),
        high = ratio(i18n, high)
    )
    .to_string();
    view! {
        <TimeChart
            id=CHARTS[1]
            label=title.to_owned()
            summary
            by
            firsts=firsts(buckets)
            panels
            pointed
            table
        />
    }
    .into_any()
}

/// The categories in the order of their tree, each with how deep it is under the first shown,
/// and its figures, leaving out those `shown` doesn't take.
fn in_tree_order(
    rows: &[StatisticsCategory],
    shown: impl Fn(&StatisticsCategory) -> bool,
) -> Vec<(usize, String, StatisticsCategory)> {
    let app = use_app();
    let nodes: Vec<_> = tree::tree(&app.category_list())
        .into_iter()
        .filter_map(|node| {
            let row = rows
                .iter()
                .find(|row| row.category_id == node.category.id)?;
            Some((node.depth, category_name(&node.category), *row))
        })
        .collect();
    let top = nodes.iter().map(|node| node.0).min().unwrap_or(0);
    nodes
        .into_iter()
        .filter(|(_, _, row)| shown(row))
        .map(|(depth, name, row)| (depth - top, name, row))
        .collect()
}

/// The time logged against the estimate in each category, as a dot on a scale with a line at
/// 1× (R5).
fn estimate_by_category(
    i18n: I18n,
    categories: &[StatisticsCategory],
    against: Against,
) -> AnyView {
    let rows = in_tree_order(categories, |row| ratios(against, &row.estimate).tasks > 0);
    let highest = rows
        .iter()
        .filter_map(|(_, _, row)| ratios(against, &row.estimate).median)
        .fold(1.0, f64::max);
    // the scale's end, a little past the highest so its dot isn't on the edge
    let end = (highest * 1.15 * 2.0).ceil() / 2.0;
    let percent = |value: f64| format!("{:.2}%", value / end * 100.0);
    let rows = rows
        .into_iter()
        .map(|(depth, name, row)| {
            let ratios = ratios(against, &row.estimate);
            let median = ratios.median.unwrap_or(0.0);
            view! {
                <tr style:--depth=depth.to_string()>
                    <th scope="row" class="statistics-category">{name}</th>
                    <td class="statistics-scale-cell">
                        <span class="statistics-scale" aria-hidden="true">
                            <span class="statistics-scale-one" style:left=percent(1.0)></span>
                            <span class="statistics-scale-dot" style:left=percent(median)></span>
                        </span>
                        <span class="statistics-scale-figure">{ratio(i18n, median)}</span>
                    </td>
                    <td class="is-num">{t_string!(i18n, statistics.over_of, over = ratios.over, tasks = ratios.tasks).to_string()}</td>
                </tr>
            }
        })
        .collect_view();
    view! {
        <h3 class="statistics-title" id=CHARTS[2]>{t!(i18n, statistics.title_ratio_categories)}</h3>
        <div class="task-table-wrap statistics-bars">
            <table class="task-table">
                <thead>
                    <tr>
                        <th scope="col">{t!(i18n, statistics.head_category)}</th>
                        <th scope="col">{t!(i18n, statistics.head_median)}</th>
                        <th scope="col" class="is-num">{t!(i18n, statistics.head_over)}</th>
                    </tr>
                </thead>
                <tbody>{rows}</tbody>
            </table>
        </div>
    }
    .into_any()
}

/// How many days the tasks completed in each week or month took, from the day they could be
/// worked on: the median and the average (R7).
fn lifetime_chart(i18n: I18n, by: StatisticsBy, buckets: &[StatisticsBucket]) -> AnyView {
    if buckets.iter().all(|bucket| bucket.lifetime.tasks == 0) {
        return empty(t_string!(i18n, statistics.lifetime_empty));
    }
    let title = match by {
        StatisticsBy::Week => t_string!(i18n, statistics.title_lifetime_weeks),
        StatisticsBy::Month => t_string!(i18n, statistics.title_lifetime_months),
    };
    let panels = vec![Panel::Lines {
        title: title.to_owned(),
        lines: vec![
            Line {
                class: "statistics-average",
                values: buckets
                    .iter()
                    .map(|bucket| bucket.lifetime.average_days)
                    .collect(),
                dots: false,
            },
            Line {
                class: "statistics-median",
                values: buckets
                    .iter()
                    .map(|bucket| bucket.lifetime.median_days)
                    .collect(),
                dots: true,
            },
        ],
        scale: Scale::Days,
        key: vec![
            key(
                "statistics-key-median",
                t_string!(i18n, statistics.key_median),
            ),
            key(
                "statistics-key-average",
                t_string!(i18n, statistics.key_average),
            ),
        ],
    }];
    let names = names(i18n, by, buckets);
    let pointed = names
        .iter()
        .zip(buckets)
        .map(
            |(name, bucket)| match (bucket.lifetime.median_days, bucket.lifetime.average_days) {
                (Some(median), Some(average)) => t_string!(
                    i18n,
                    statistics.pointed_lifetime,
                    bucket = name,
                    tasks = bucket.lifetime.tasks,
                    median = days(i18n, median),
                    average = days(i18n, average)
                )
                .to_string(),
                _ => t_string!(i18n, statistics.pointed_lifetime_none, bucket = name).to_string(),
            },
        )
        .collect();
    let table = Table {
        heads: vec![
            t_string!(i18n, statistics.head_completed).to_owned(),
            t_string!(i18n, statistics.head_median_days).to_owned(),
            t_string!(i18n, statistics.head_average_days).to_owned(),
        ],
        rows: buckets
            .iter()
            .map(|bucket| {
                let day =
                    |days: Option<f64>| days.map(|days| tenths(i18n, days)).unwrap_or_default();
                vec![
                    bucket.lifetime.tasks.to_string(),
                    day(bucket.lifetime.median_days),
                    day(bucket.lifetime.average_days),
                ]
            })
            .collect(),
    };
    let (from, to) = span(i18n, buckets);
    let (low, high) = range(
        buckets
            .iter()
            .filter_map(|bucket| bucket.lifetime.median_days),
    )
    .unwrap_or_default();
    let summary = t_string!(
        i18n,
        statistics.summary_lifetime,
        from,
        to,
        low = days(i18n, low),
        high = days(i18n, high)
    )
    .to_string();
    view! {
        <TimeChart id=CHARTS[3] label=title.to_owned() summary by firsts=firsts(buckets) panels pointed table />
    }
    .into_any()
}

/// The tasks with a deadline completed in each week or month, by it or late (R8).
fn deadlines_chart(i18n: I18n, by: StatisticsBy, buckets: &[StatisticsBucket]) -> AnyView {
    let on_time: u32 = buckets.iter().map(|bucket| bucket.on_time).sum();
    let late: u32 = buckets.iter().map(|bucket| bucket.late).sum();
    if on_time + late == 0 {
        return empty(t_string!(i18n, statistics.deadlines_empty));
    }
    let title = match by {
        StatisticsBy::Week => t_string!(i18n, statistics.title_deadlines_weeks),
        StatisticsBy::Month => t_string!(i18n, statistics.title_deadlines_months),
    };
    let panels = vec![Panel::Columns {
        title: title.to_owned(),
        columns: vec![vec![
            Stack {
                class: "statistics-on-time",
                values: buckets.iter().map(|bucket| bucket.on_time).collect(),
                outlined: false,
            },
            Stack {
                class: "statistics-late",
                values: buckets.iter().map(|bucket| bucket.late).collect(),
                outlined: true,
            },
        ]],
        key: vec![
            key(
                "statistics-key-on-time",
                t_string!(i18n, statistics.key_on_time),
            ),
            key("statistics-key-late", t_string!(i18n, statistics.key_late)),
        ],
    }];
    let names = names(i18n, by, buckets);
    let pointed = names
        .iter()
        .zip(buckets)
        .map(|(name, bucket)| {
            t_string!(
                i18n,
                statistics.pointed_deadlines,
                bucket = name,
                on_time = bucket.on_time,
                late = bucket.late
            )
            .to_string()
        })
        .collect();
    let table = Table {
        heads: vec![
            t_string!(i18n, statistics.key_on_time).to_owned(),
            t_string!(i18n, statistics.key_late).to_owned(),
        ],
        rows: buckets
            .iter()
            .map(|bucket| vec![bucket.on_time.to_string(), bucket.late.to_string()])
            .collect(),
    };
    let (from, to) = span(i18n, buckets);
    let total = on_time + late;
    let summary = t_string!(
        i18n,
        statistics.summary_deadlines,
        total,
        from,
        to,
        on_time,
        late
    )
    .to_string();
    view! {
        <TimeChart id=CHARTS[4] label=title.to_owned() summary by firsts=firsts(buckets) panels pointed table />
    }
    .into_any()
}

/// Each category's open tasks, the hours left on them and the tasks completed in the period, as
/// bars, with the categories inside it under it and added into it (R6).
#[component]
fn CategoriesTable(categories: Vec<StatisticsCategory>) -> impl IntoView {
    let i18n = use_i18n();
    let rows = in_tree_order(&categories, |row| {
        row.open > 0 || row.completed > 0 || row.hours_left > 0.0
    });
    if rows.is_empty() {
        return empty(t_string!(i18n, statistics.categories_empty));
    }
    let most = |field: fn(&StatisticsCategory) -> f64| {
        rows.iter()
            .map(|(_, _, row)| field(row))
            .fold(0.0, f64::max)
    };
    let open = most(|row| f64::from(row.open));
    let hours = most(|row| row.hours_left);
    let completed = most(|row| f64::from(row.completed));
    let bar = |class: &'static str, value: f64, most: f64, text: String| {
        let width = if most > 0.0 {
            value / most * 100.0
        } else {
            0.0
        };
        view! {
            <td class="statistics-bar-cell">
                <span class="statistics-bar-track" aria-hidden="true">
                    <span class=class style:width=format!("{width:.2}%")></span>
                </span>
                <span class="statistics-bar-figure">{text}</span>
            </td>
        }
    };
    let rows = rows
        .into_iter()
        .map(|(depth, name, row)| {
            view! {
                <tr style:--depth=depth.to_string()>
                    <th scope="row" class="statistics-category">{name}</th>
                    {bar("statistics-bar statistics-bar-open", f64::from(row.open), open, row.open.to_string())}
                    {bar("statistics-bar statistics-bar-open", row.hours_left, hours, words::rounded(i18n, row.hours_left))}
                    {bar("statistics-bar statistics-bar-completed", f64::from(row.completed), completed, row.completed.to_string())}
                </tr>
            }
        })
        .collect_view();
    view! {
        <h3 class="statistics-title" id=CHARTS[5]>{t!(i18n, statistics.title_categories)}</h3>
        <div class="task-table-wrap statistics-bars">
            <table class="task-table">
                <thead>
                    <tr>
                        <th scope="col">{t!(i18n, statistics.head_category)}</th>
                        <th scope="col">{t!(i18n, statistics.head_open)}</th>
                        <th scope="col">{t!(i18n, statistics.head_hours_left)}</th>
                        <th scope="col">{t!(i18n, statistics.head_completed)}</th>
                    </tr>
                </thead>
                <tbody>{rows}</tbody>
            </table>
        </div>
    }
    .into_any()
}

fn band_names(i18n: I18n, band: AgeBand) -> (&'static str, &'static str) {
    match band {
        AgeBand::UnderAWeek => (
            t_string!(i18n, statistics.band_week_short),
            t_string!(i18n, statistics.band_week),
        ),
        AgeBand::UnderFourWeeks => (
            t_string!(i18n, statistics.band_weeks_short),
            t_string!(i18n, statistics.band_weeks),
        ),
        AgeBand::UnderThreeMonths => (
            t_string!(i18n, statistics.band_months_3_short),
            t_string!(i18n, statistics.band_months_3),
        ),
        AgeBand::UnderSixMonths => (
            t_string!(i18n, statistics.band_months_6_short),
            t_string!(i18n, statistics.band_months_6),
        ),
        AgeBand::UnderAYear => (
            t_string!(i18n, statistics.band_year_short),
            t_string!(i18n, statistics.band_year),
        ),
        AgeBand::AYearOrMore => (
            t_string!(i18n, statistics.band_years_short),
            t_string!(i18n, statistics.band_years),
        ),
    }
}

/// How long the open tasks have waited, as columns of bands of age, with their median and
/// average age (R7).
fn age_chart(i18n: I18n, age: &eventually_api::StatisticsAge) -> AnyView {
    let (Some(median), Some(average)) = (age.spread.median_days, age.spread.average_days) else {
        return empty(t_string!(i18n, statistics.age_empty));
    };
    let (labels, names): (Vec<_>, Vec<_>) = age
        .bands
        .iter()
        .map(|band| {
            let (short, long) = band_names(i18n, band.band);
            (short.to_owned(), long.to_owned())
        })
        .unzip();
    let tasks = age.spread.tasks;
    let summary = t_string!(
        i18n,
        statistics.summary_age,
        tasks,
        median = days(i18n, median),
        average = days(i18n, average)
    )
    .to_string();
    view! {
        <div class="pace-figures statistics-age-figures" role="group" aria-label=move || t_string!(i18n, statistics.age_figures)>
            <div class="effort-figure">
                <span class="effort-figure-value">{days(i18n, median)}</span>
                <span class="effort-figure-unit">{t!(i18n, statistics.age_median)}</span>
            </div>
            <div class="effort-figure">
                <span class="effort-figure-value">{days(i18n, average)}</span>
                <span class="effort-figure-unit">{t!(i18n, statistics.age_average)}</span>
            </div>
        </div>
        <ColumnChart
            id=CHARTS[6]
            title=t_string!(i18n, statistics.title_age).to_owned()
            summary
            labels
            names
            values=age.bands.iter().map(|band| f64::from(band.tasks)).collect()
            class="statistics-load"
            least=1.0
            figure=whole
            heads=(t_string!(i18n, statistics.head_waited).to_owned(), t_string!(i18n, statistics.head_tasks).to_owned())
        />
    }
    .into_any()
}

fn whole(value: f64) -> String {
    format!("{value:.0}")
}

fn hours(value: f64) -> String {
    let text = format!("{value:.1}");
    text.strip_suffix(".0").map_or(text.clone(), str::to_owned)
}

/// The tasks completed and the hours logged on each day of the week over the period (R9).
fn weekdays_charts(
    i18n: I18n,
    weekdays: &[eventually_api::StatisticsWeekday],
    first: Option<Date>,
) -> AnyView {
    let locale = date_locale(i18n.get_locale_untracked());
    // a Monday, and the days after it
    let monday = date(2026, 11, 16);
    let days: Vec<Date> = (0..7).map(|n| monday.saturating_add(n.days())).collect();
    let labels: Vec<String> = days
        .iter()
        .map(|&day| format::weekday_name(day, false, locale))
        .collect();
    let names: Vec<String> = days
        .iter()
        .map(|&day| format::weekday_name(day, true, locale))
        .collect();
    let completed: Vec<f64> = weekdays
        .iter()
        .map(|day| f64::from(day.completed))
        .collect();
    let logged: Vec<f64> = weekdays.iter().map(|day| day.hours_logged).collect();
    let today = use_app().today();
    let from = first
        .map(|first| format::short_date(first, today, locale))
        .unwrap_or_default();
    let list = |values: &[f64], figure: fn(f64) -> String| {
        names
            .iter()
            .zip(values)
            .map(|(name, &value)| format!("{name} {}", figure(value)))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let completed_summary = t_string!(
        i18n,
        statistics.summary_weekday_completed,
        from = from.clone(),
        list = list(&completed, whole)
    )
    .to_string();
    let logged_summary = t_string!(
        i18n,
        statistics.summary_weekday_logged,
        from,
        list = list(&logged, hours)
    )
    .to_string();
    let day_head = t_string!(i18n, statistics.head_day).to_owned();
    view! {
        <div class="statistics-pair">
            <ColumnChart
                id=CHARTS[7]
                title=t_string!(i18n, statistics.title_weekday_completed).to_owned()
                summary=completed_summary
                labels=labels.clone()
                names=names.clone()
                values=completed
                class="statistics-completed"
                least=1.0
                figure=whole
                heads=(day_head.clone(), t_string!(i18n, statistics.head_completed).to_owned())
            />
            <ColumnChart
                id=CHARTS[8]
                title=t_string!(i18n, statistics.title_weekday_logged).to_owned()
                summary=logged_summary
                labels
                names
                values=logged
                class="statistics-logged"
                least=0.5
                figure=hours
                heads=(day_head, t_string!(i18n, statistics.head_hours).to_owned())
            />
        </div>
    }
    .into_any()
}
