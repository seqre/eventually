//! The Statistics chart (R3, R4): a pair of columns for each week or month, the tasks created
//! beside those closed, completed, skipped and rejected told apart by form, and under them a strip
//! with the tasks open at the end of each. The week or month under the pointer is named in the
//! key, and every figure can be read as a table. Styles: `style/components/statistics.css`.

use std::fmt::Write as _;

use eventually_api::{StatisticsBucket, StatisticsBy};
use jiff::civil::Date;
use leptos::prelude::*;

use crate::components::unique_id;
use crate::format;
use crate::i18n::{t, t_string, use_i18n};
use crate::state::{date_locale, use_app};

/// The drawing's room: the chart of columns on top, the strip of open tasks under it.
#[derive(Clone, Copy)]
struct Frame {
    /// The width that holds every week or month at no less than `min_step`; more make the
    /// drawing wider, and it scrolls.
    width: f64,
    /// Room for the figures of the gridlines.
    left: f64,
    right: f64,
    /// The highest a column can reach.
    top: f64,
    /// The axis under the columns.
    base: f64,
    strip_top: f64,
    strip_base: f64,
    /// The least width of a week or month.
    min_step: f64,
    /// The widest a column gets.
    max_column: f64,
    /// About how wide a week's or month's name is, for keeping them apart.
    label_width: f64,
    compact: bool,
}

const WIDE: Frame = Frame {
    width: 840.0,
    left: 36.0,
    right: 12.0,
    top: 14.0,
    base: 170.0,
    strip_top: 210.0,
    strip_base: 294.0,
    min_step: 48.0,
    max_column: 22.0,
    label_width: 56.0,
    compact: false,
};

const COMPACT: Frame = Frame {
    width: 358.0,
    left: 28.0,
    right: 6.0,
    top: 12.0,
    base: 144.0,
    strip_top: 184.0,
    strip_base: 254.0,
    min_step: 24.0,
    max_column: 12.0,
    label_width: 46.0,
    compact: true,
};

/// A rectangle of the drawing.
#[derive(Clone, Copy)]
struct Rect {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

/// A week or a month as drawn.
struct Drawn {
    index: usize,
    /// Its left edge and width, which the pointer finds it by.
    x: f64,
    step: f64,
    created: Option<Rect>,
    completed: Option<Rect>,
    skipped: Option<Rect>,
    rejected: Option<Rect>,
    /// Its point on the strip.
    dot: (f64, f64),
    /// Its name under the axis, when there's room for it.
    label: Option<(f64, String)>,
}

struct Drawing {
    frame: Frame,
    width: f64,
    /// The gridlines of the columns, each with its figure where there's room for it.
    grid: Vec<(f64, Option<String>)>,
    /// The gridlines of the strip, each with its figure where there's room for it.
    strip_grid: Vec<(f64, Option<String>)>,
    buckets: Vec<Drawn>,
    /// The line of open tasks through the points.
    open: String,
}

/// How far a rejected box is drawn in from its column's edge: half the paper stroke the filled
/// boxes have round them, which is where their fill seems to end, and half its own ink line, so
/// all of the line is inside.
const REJECTED_INSET: f64 = 0.375 + 0.5;

#[expect(clippy::cast_precision_loss, reason = "a few hundred weeks")]
fn float(n: usize) -> f64 {
    n as f64
}

/// The top of a scale that holds `highest`, and the gap between its gridlines: a round step of
/// 1, 2 or 5 times a power of ten, with at most `gaps` gaps.
fn nice(highest: u32, gaps: u32) -> (u32, u32) {
    let mut power = 1;
    loop {
        for step in [power, 2 * power, 5 * power] {
            if highest <= step * gaps {
                return (highest.div_ceil(step).max(1) * step, step);
            }
        }
        power *= 10;
    }
}

/// The gridlines from 0 to `top`, `gap` apart, at the heights `y` gives, each with its figure
/// unless the figures would crowd: then every other one, or fewer, from 0.
fn gridlines(top: u32, gap: u32, y: impl Fn(u32) -> f64) -> Vec<(f64, Option<String>)> {
    let apart = y(0) - y(gap);
    let every = (FIGURE_HEIGHT / apart).ceil().max(1.0);
    (0..=top)
        .step_by(usize::try_from(gap).unwrap_or(1))
        .map(|n| {
            let named = f64::from(n / gap) % every == 0.0;
            (y(n), named.then(|| n.to_string()))
        })
        .collect()
}

/// The least room a gridline's figure needs from the next one's.
const FIGURE_HEIGHT: f64 = 16.0;

fn closed(bucket: &StatisticsBucket) -> u32 {
    bucket.completed + bucket.skipped + bucket.rejected
}

fn draw(frame: Frame, buckets: &[StatisticsBucket], label: &dyn Fn(Date) -> String) -> Drawing {
    let count = float(buckets.len().max(1));
    let step = ((frame.width - frame.left - frame.right) / count).max(frame.min_step);
    let width = frame.left + step * count + frame.right;

    let highest = buckets
        .iter()
        .map(|bucket| bucket.created.max(closed(bucket)))
        .max()
        .unwrap_or(0);
    let (top, gap) = nice(highest, 4);
    let y = |n: u32| frame.base - f64::from(n) / f64::from(top) * (frame.base - frame.top);
    let grid = gridlines(top, gap, y);

    // the strip is lower but has more lines, so its figures can be read off it
    let (strip_top, strip_gap) = nice(
        buckets.iter().map(|bucket| bucket.open).max().unwrap_or(0),
        6,
    );
    let strip_y = |n: u32| {
        frame.strip_base
            - f64::from(n) / f64::from(strip_top) * (frame.strip_base - frame.strip_top)
    };

    let column = (step * 0.3).min(frame.max_column);
    // every so many from the latest, which is always named
    let every = (frame.label_width / step).ceil().max(1.0);
    let last = buckets.len().saturating_sub(1);
    let rect = |x: f64, below: u32, n: u32| {
        (n > 0).then(|| Rect {
            x,
            y: y(below + n),
            width: column,
            height: y(below) - y(below + n),
        })
    };
    let mut open = String::new();
    let drawn = buckets
        .iter()
        .enumerate()
        .map(|(index, bucket)| {
            let x = frame.left + step * float(index);
            let center = x + step / 2.0;
            let dot = (center, strip_y(bucket.open));
            let command = if index == 0 { 'M' } else { 'L' };
            let _ = write!(open, "{command}{:.1},{:.1} ", dot.0, dot.1);
            let closed_x = center + 1.0;
            let named = float(last - index) % every == 0.0;
            Drawn {
                index,
                x,
                step,
                created: rect(center - column - 1.0, 0, bucket.created),
                completed: rect(closed_x, 0, bucket.completed),
                skipped: rect(closed_x, bucket.completed, bucket.skipped),
                rejected: rect(closed_x, bucket.completed + bucket.skipped, bucket.rejected),
                dot,
                label: named.then(|| (center, label(bucket.first))),
            }
        })
        .collect();
    Drawing {
        frame,
        width,
        grid,
        strip_grid: gridlines(strip_top, strip_gap, strip_y),
        buckets: drawn,
        open: open.trim_end().to_owned(),
    }
}

type I18n = leptos_i18n::I18nContext<crate::i18n::Locale>;

/// A week's or month's name, such as "Week of 9 Nov" or "November".
fn bucket_name(i18n: I18n, by: StatisticsBy, first: Date, today: Date) -> String {
    let locale = date_locale(i18n.get_locale_untracked());
    match by {
        StatisticsBy::Week => {
            let date = format::short_date(first, today, locale);
            t_string!(i18n, statistics.week_of, date).to_string()
        }
        StatisticsBy::Month => format::month(first, today, locale),
    }
}

/// What the chart shows, in words, for screen readers.
fn summary(i18n: I18n, by: StatisticsBy, buckets: &[StatisticsBucket], today: Date) -> String {
    let (Some(first), Some(last)) = (buckets.first(), buckets.last()) else {
        return String::new();
    };
    let locale = date_locale(i18n.get_locale_untracked());
    let sum = |field: fn(&StatisticsBucket) -> u32| buckets.iter().map(field).sum::<u32>();
    let created = sum(|bucket| bucket.created);
    let completed = sum(|bucket| bucket.completed);
    let rejected = sum(|bucket| bucket.rejected);
    let skipped = sum(|bucket| bucket.skipped);
    let from = format::short_date(first.first, today, locale);
    let to = format::short_date(last.last, today, locale);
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

/// How the tasks created compare with those closed in each week or month of `buckets`, with the
/// tasks open at the end of each.
#[component]
pub(crate) fn StatisticsChart(buckets: Vec<StatisticsBucket>, by: StatisticsBy) -> impl IntoView {
    let i18n = use_i18n();
    let app = use_app();
    let today = app.today();
    let locale = date_locale(i18n.get_locale_untracked());
    let summary_id = unique_id("statistics-summary");
    let table_id = unique_id("statistics-table");
    let pointed = RwSignal::new(None::<usize>);
    let table_shown = RwSignal::new(false);
    let scroller = NodeRef::<leptos::html::Div>::new();
    let buckets = StoredValue::new(buckets);

    // the axis names a week by its Monday and a month by its name
    let label = move |first: Date| match by {
        StatisticsBy::Week => format::short_date(first, today, locale),
        StatisticsBy::Month => format::short_month(first, today, locale),
    };

    // opens on the latest week or month, at the right
    Effect::new(move || {
        if let Some(scroller) = scroller.get() {
            request_animation_frame(move || scroller.set_scroll_left(scroller.scroll_width()));
        }
    });

    let titles = move || {
        let strip = match by {
            StatisticsBy::Week => t_string!(i18n, statistics.title_open_weeks),
            StatisticsBy::Month => t_string!(i18n, statistics.title_open_months),
        };
        (
            t_string!(i18n, statistics.title_created).to_owned(),
            strip.to_owned(),
        )
    };
    let drawing = move |frame: Frame| {
        let drawing = buckets.with_value(|buckets| draw(frame, buckets, &label));
        view! { <FrameView drawing titles=titles() pointed /> }
    };
    let pointed_line = move || {
        let index = pointed.get()?;
        buckets.with_value(|buckets| {
            let bucket = *buckets.get(index)?;
            let name = bucket_name(i18n, by, bucket.first, today);
            let StatisticsBucket { created, completed, rejected, skipped, open, .. } = bucket;
            Some(view! {
                <i></i>
                {t!(i18n, statistics.pointed, bucket = name, created, completed, rejected, skipped, open)}
            })
        })
    };

    view! {
        <section class="statistics" aria-label=move || t_string!(i18n, statistics.chart_label)>
            <p id=summary_id.clone() class="sr-only">
                {move || buckets.with_value(|buckets| summary(i18n, by, buckets, today))}
            </p>
            <div
                class="statistics-scroll"
                node_ref=scroller
                tabindex="0"
                role="group"
                aria-label=move || t_string!(i18n, statistics.scroll_label)
                aria-describedby=summary_id.clone()
                // a bucket redrawn under the pointer never hears it leave
                on:pointerleave=move |_| pointed.set(None)
            >
                {drawing(WIDE)}
                {drawing(COMPACT)}
            </div>
        </section>
        // the table and the summary say the same, so screen readers skip it
        <div class="statistics-after">
            <p class="statistics-pointed" aria-hidden="true">{pointed_line}</p>
            <button
                type="button"
                class="action statistics-table-toggle"
                aria-expanded=move || table_shown.get().to_string()
                aria-controls=table_id.clone()
                on:click=move |_| table_shown.update(|shown| *shown = !*shown)
            >
                {move || if table_shown.get() {
                    t!(i18n, statistics.hide_table).into_any()
                } else {
                    t!(i18n, statistics.show_table).into_any()
                }}
            </button>
        </div>
        <FiguresTable buckets by id=table_id shown=table_shown />
    }
}

/// Every figure of the chart as a table, one row a week or month.
#[component]
fn FiguresTable(
    buckets: StoredValue<Vec<StatisticsBucket>>,
    by: StatisticsBy,
    id: String,
    shown: RwSignal<bool>,
) -> impl IntoView {
    let i18n = use_i18n();
    let today = use_app().today();
    let rows = move || {
        buckets.with_value(|buckets| {
            buckets
                .iter()
                .map(|bucket| {
                    view! {
                        <tr>
                            <th scope="row">{bucket_name(i18n, by, bucket.first, today)}</th>
                            <td class="is-num">{bucket.created}</td>
                            <td class="is-num">{bucket.completed}</td>
                            <td class="is-num">{bucket.rejected}</td>
                            <td class="is-num">{bucket.skipped}</td>
                            <td class="is-num">{bucket.open}</td>
                        </tr>
                    }
                })
                .collect_view()
        })
    };
    let first_heading = move || match by {
        StatisticsBy::Week => t_string!(i18n, statistics.week),
        StatisticsBy::Month => t_string!(i18n, statistics.month),
    };
    view! {
        <div class="task-table-wrap statistics-table" id=id hidden=move || !shown.get()>
            <table class="task-table">
                <thead>
                    <tr>
                        <th scope="col">{first_heading}</th>
                        <th scope="col" class="is-num">{t!(i18n, statistics.key_created)}</th>
                        <th scope="col" class="is-num">{t!(i18n, statistics.key_completed)}</th>
                        <th scope="col" class="is-num">{t!(i18n, statistics.key_rejected)}</th>
                        <th scope="col" class="is-num">{t!(i18n, statistics.key_skipped)}</th>
                        <th scope="col" class="is-num">{t!(i18n, statistics.key_open)}</th>
                    </tr>
                </thead>
                <tbody>{rows}</tbody>
            </table>
        </div>
    }
}

/// The room under the axis for the names of the weeks or months.
const LABELS: f64 = 26.0;
/// The room the strip leaves above and below its scale for the figures at its ends.
const STRIP_MARGIN: f64 = 8.0;

/// One drawing of the chart, wide or compact: a title over the columns and another over the
/// strip, which stay at the left as the drawings under them scroll. `pointed` is the week or month
/// under the pointer.
#[component]
fn FrameView(
    drawing: Drawing,
    titles: (String, String),
    pointed: RwSignal<Option<usize>>,
) -> impl IntoView {
    let frame = drawing.frame;
    let width = drawing.width;
    // `inset` keeps a line drawn round the box inside it, so the box is no bigger than the others
    let rect = |class: &'static str, rect: Option<Rect>, inset: f64| {
        rect.map(|rect| {
            view! {
                <rect
                    class=class
                    x=format!("{:.2}", rect.x + inset)
                    y=format!("{:.2}", rect.y + inset)
                    width=format!("{:.2}", (rect.width - 2.0 * inset).max(0.0))
                    height=format!("{:.2}", (rect.height - 2.0 * inset).max(0.0))
                />
            }
        })
    };
    let i18n = use_i18n();
    let right = width - frame.right;
    let gridlines = |lines: &[(f64, Option<String>)]| {
        lines
            .iter()
            .map(|(y, _)| {
                let y = format!("{y:.1}");
                view! { <line class="statistics-grid" x1=frame.left x2=right y1=y.clone() y2=y /> }
            })
            .collect_view()
    };
    // the figures of the gridlines, in a drawing of their own over the gutter at the left, which
    // stays there as the weeks scroll under it
    // the paper behind them stops at the axis, so a week's name under it isn't covered
    let figures = |lines: Vec<(f64, Option<String>)>, top: f64, height: f64, axis: f64| {
        let texts = lines
            .into_iter()
            .filter_map(|(y, figure)| {
                figure.map(|figure| {
                    view! { <text class="statistics-figure" x=frame.left - 6.0 y=format!("{y:.1}")>{figure}</text> }
                })
            })
            .collect_view();
        view! {
            <svg
                class="statistics-figures"
                viewBox=format!("0 {top:.1} {:.1} {height:.1}", frame.left)
                style:width=format!("{:.3}%", frame.left / width * 100.0)
                aria-hidden="true"
            >
                <rect class="statistics-gutter" x="0" y=format!("{top:.1}") width=frame.left height=format!("{:.1}", axis + 1.0 - top) />
                {texts}
            </svg>
        }
    };
    // a week's or month's room in one of the drawings, which hears the pointer
    let hit = move |index: usize, x: f64, step: f64, top: f64, height: f64| {
        view! {
            <rect
                class="statistics-hit"
                x=format!("{x:.1}")
                y=format!("{top:.1}")
                width=format!("{step:.1}")
                height=format!("{height:.1}")
                on:pointerenter=move |_| pointed.set(Some(index))
                on:pointerleave=move |_| {
                    if pointed.get_untracked() == Some(index) {
                        pointed.set(None);
                    }
                }
            />
        }
    };
    let columns_height = frame.base + LABELS;
    let strip_top = frame.strip_top - STRIP_MARGIN;
    let strip_height = frame.strip_base - frame.strip_top + 2.0 * STRIP_MARGIN;

    let grid = gridlines(&drawing.grid);
    let strip_grid = gridlines(&drawing.strip_grid);
    let grid_figures = figures(drawing.grid, 0.0, columns_height, frame.base);
    let strip_figures = figures(
        drawing.strip_grid,
        strip_top,
        strip_height,
        frame.strip_base,
    );
    let strip_hits = drawing
        .buckets
        .iter()
        .map(|bucket| {
            let index = bucket.index;
            view! {
                <g class="statistics-bucket" class:is-preview=move || pointed.get() == Some(index)>
                    {hit(index, bucket.x, bucket.step, strip_top, strip_height)}
                </g>
            }
        })
        .collect_view();
    // drawn over the line, so each point sits on top of it
    let dots = drawing
        .buckets
        .iter()
        .map(|bucket| {
            let (cx, cy) = bucket.dot;
            view! {
                <circle
                    class="statistics-dot"
                    cx=format!("{cx:.1}")
                    cy=format!("{cy:.1}")
                    r=if frame.compact { "2.5" } else { "3" }
                />
            }
        })
        .collect_view();
    let columns = drawing
        .buckets
        .into_iter()
        .map(|bucket| {
            let index = bucket.index;
            let label = bucket.label.map(|(x, text)| {
                view! {
                    <text class="statistics-label" x=format!("{x:.1}") y=frame.base + 18.0>{text}</text>
                }
            });
            view! {
                <g class="statistics-bucket" class:is-preview=move || pointed.get() == Some(index)>
                    {hit(index, bucket.x, bucket.step, 0.0, columns_height)}
                    {rect("statistics-created", bucket.created, 0.0)}
                    {rect("statistics-completed", bucket.completed, 0.0)}
                    {rect("statistics-skipped", bucket.skipped, 0.0)}
                    {rect("statistics-rejected", bucket.rejected, REJECTED_INSET)}
                    {label}
                </g>
            }
        })
        .collect_view();
    let (title, strip_title) = titles;
    view! {
        <div
            class=if frame.compact { "statistics-frame is-compact" } else { "statistics-frame is-wide" }
            style:width=format!("{:.3}%", width / frame.width * 100.0)
        >
            <h3 class="statistics-title">{title}</h3>
            <div class="statistics-plot">
                <svg viewBox=format!("0 0 {width:.1} {columns_height:.1}") aria-hidden="true">
                    {grid}
                    {columns}
                    <line class="statistics-axis" x1=frame.left x2=right y1=frame.base y2=frame.base />
                </svg>
                {grid_figures}
            </div>
            <p class="profile-key statistics-key">
                <span class="statistics-key-created"><i></i>{t!(i18n, statistics.key_created)}</span>
                <span class="statistics-key-completed"><i></i>{t!(i18n, statistics.key_completed)}</span>
                <span class="statistics-key-skipped"><i></i>{t!(i18n, statistics.key_skipped)}</span>
                <span class="statistics-key-rejected"><i></i>{t!(i18n, statistics.key_rejected)}</span>
            </p>
            <h3 class="statistics-title">{strip_title}</h3>
            <div class="statistics-plot">
                <svg viewBox=format!("0 {strip_top:.1} {width:.1} {strip_height:.1}") aria-hidden="true">
                    {strip_hits}
                    {strip_grid}
                    <line class="statistics-axis" x1=frame.left x2=right y1=frame.strip_base y2=frame.strip_base />
                    <path class="statistics-open" d=drawing.open />
                    {dots}
                </svg>
                {strip_figures}
            </div>
            <p class="profile-key statistics-key">
                <span class="statistics-key-open"><i></i>{t!(i18n, statistics.key_open)}</span>
            </p>
        </div>
    }
}
