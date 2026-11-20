//! The Statistics charts (R2–R9). [`TimeChart`] draws a week or month after another, in
//! panels of columns or of lines over the same weeks or months that scroll together;
//! [`ColumnChart`] draws a few named columns side by side, such as the days of the week. In
//! both, what is under the pointer is named under the chart, and every figure can be read as a
//! table. Styles: `style/components/statistics.css`.

use std::fmt::Write as _;

use eventually_api::StatisticsBy;
use jiff::civil::Date;
use leptos::prelude::*;

use crate::components::unique_id;
use crate::format;
use crate::i18n::{t, t_string, use_i18n};
use crate::state::{date_locale, use_app};

/// The room a time chart's drawings have.
#[derive(Clone, Copy)]
struct Frame {
    /// The width that holds every week or month at no less than `min_step`; more make the
    /// drawing wider, and it scrolls.
    width: f64,
    /// Room for the figures of the gridlines.
    left: f64,
    right: f64,
    /// The room above the highest gridline and below the lowest of a panel without names.
    margin: f64,
    /// The height of a panel of columns.
    columns: f64,
    /// The height of a panel of lines under another panel.
    strip: f64,
    /// The height of a panel of lines with the names of the weeks or months under it.
    lines: f64,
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
    margin: 12.0,
    columns: 156.0,
    strip: 84.0,
    lines: 132.0,
    min_step: 48.0,
    max_column: 22.0,
    label_width: 56.0,
    compact: false,
};

const COMPACT: Frame = Frame {
    width: 358.0,
    left: 28.0,
    right: 6.0,
    margin: 10.0,
    columns: 132.0,
    strip: 70.0,
    lines: 110.0,
    min_step: 24.0,
    max_column: 12.0,
    label_width: 46.0,
    compact: true,
};

/// The room under the axis for the names of the weeks or months.
const LABELS: f64 = 26.0;
/// The least room a gridline's figure needs from the next one's.
const FIGURE_HEIGHT: f64 = 16.0;
/// How far an outlined box is drawn in from its column's edge: half the paper stroke the filled
/// boxes have round them, which is where their fill seems to end, and half its own ink line, so
/// all of the line is inside.
const OUTLINE_INSET: f64 = 0.375 + 0.5;

/// One part of the columns: a class that gives its form, and its figure in each week or month.
#[derive(Clone)]
pub(crate) struct Stack {
    pub(crate) class: &'static str,
    pub(crate) values: Vec<u32>,
    /// Drawn as an empty box in a line, which is kept inside its column.
    pub(crate) outlined: bool,
}

/// A line through each week's or month's figure, broken where one has none.
#[derive(Clone)]
pub(crate) struct Line {
    pub(crate) class: &'static str,
    pub(crate) values: Vec<Option<f64>>,
    /// With a dot on each figure.
    pub(crate) dots: bool,
}

/// What a panel's figures are.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Scale {
    /// How many tasks.
    Count,
    /// How many days.
    Days,
    /// A multiple of the estimate, with a line at 1×.
    Ratio,
}

/// A name in a chart's key, with the form it is drawn in.
#[derive(Clone)]
pub(crate) struct Key {
    pub(crate) class: &'static str,
    pub(crate) label: String,
}

/// One drawing of a time chart, under a title and over a key of its own.
#[derive(Clone)]
pub(crate) enum Panel {
    /// Columns side by side in each week or month, each a stack of parts from the axis up.
    Columns {
        title: String,
        columns: Vec<Vec<Stack>>,
        key: Vec<Key>,
    },
    /// Lines over the weeks or months.
    Lines {
        title: String,
        lines: Vec<Line>,
        scale: Scale,
        key: Vec<Key>,
    },
}

/// Every figure of a chart, as a table: the headings of its columns after the first, which
/// names the week, month or column, and a row of figures for each.
#[derive(Clone)]
pub(crate) struct Table {
    pub(crate) heads: Vec<String>,
    pub(crate) rows: Vec<Vec<String>>,
}

#[expect(clippy::cast_precision_loss, reason = "a few hundred weeks")]
fn float(n: usize) -> f64 {
    n as f64
}

/// The top of a scale that holds `highest`, and the gap between its gridlines: a round step of
/// 1, 2 or 5 times a power of ten, at least `least`, with at most `gaps` gaps.
fn nice(highest: f64, gaps: u32, least: f64) -> (f64, f64) {
    let highest = highest.max(least);
    let raw = highest / f64::from(gaps);
    let power = 10_f64.powf(raw.log10().floor());
    let step = [1.0, 2.0, 5.0, 10.0]
        .into_iter()
        .map(|times| times * power)
        .find(|&step| step >= raw - 1e-9)
        .unwrap_or(10.0 * power)
        .max(least);
    ((highest / step - 1e-9).ceil().max(1.0) * step, step)
}

/// A gridline's figure: a whole number, or a tenth where the step is less than one.
fn figure(value: f64, scale: Scale) -> String {
    let text = if (value - value.round()).abs() < 1e-9 {
        format!("{value:.0}")
    } else {
        let text = format!("{value:.2}");
        text.trim_end_matches('0').to_owned()
    };
    if scale == Scale::Ratio {
        format!("{text}×")
    } else {
        text
    }
}

/// The gridlines from 0 to `top`, `gap` apart, at the heights `y` gives, each with its figure
/// unless the figures would crowd: then every other one, or fewer, from 0.
fn gridlines(
    top: f64,
    gap: f64,
    scale: Scale,
    y: impl Fn(f64) -> f64,
) -> Vec<(f64, Option<String>)> {
    let apart = y(0.0) - y(gap);
    let every = (FIGURE_HEIGHT / apart).ceil().max(1.0);
    // a scale has a handful of gaps at most
    (0_u32..=100)
        .map(f64::from)
        .take_while(|n| n * gap <= top + gap / 2.0)
        .map(|n| {
            let value = n * gap;
            let named = n % every == 0.0;
            (y(value), named.then(|| figure(value, scale)))
        })
        .collect()
}

/// A rectangle of the drawing.
#[derive(Clone, Copy)]
struct Rect {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

/// A line as drawn: its class, its path and its dots.
struct DrawnLine {
    class: &'static str,
    path: String,
    dots: Vec<(f64, f64)>,
}

/// A panel as drawn, in its own drawing's room from 0 down.
struct DrawnPanel {
    title: String,
    key: Vec<Key>,
    /// The highest gridline and the axis.
    top: f64,
    base: f64,
    /// Its whole height, with the names of the weeks or months when they are under it.
    height: f64,
    grid: Vec<(f64, Option<String>)>,
    /// The line at 1× the estimate.
    reference: Option<f64>,
    /// Each week's or month's boxes, with their classes and whether they are outlined.
    boxes: Vec<Vec<(&'static str, Rect, bool)>>,
    lines: Vec<DrawnLine>,
    labelled: bool,
}

struct Drawing {
    frame: Frame,
    width: f64,
    step: f64,
    /// Each week's or month's name under the first panel, when there's room for it.
    labels: Vec<Option<(f64, String)>>,
    panels: Vec<DrawnPanel>,
}

/// The boxes of `columns` side by side in each of `count` weeks or months, centred on
/// `center`, each `column` wide, on the scale of the highest of them.
fn draw_columns(
    drawn: &mut DrawnPanel,
    columns: &[Vec<Stack>],
    count: usize,
    column: f64,
    center: &dyn Fn(usize) -> f64,
) {
    let (base, height) = (drawn.base, drawn.base - drawn.top);
    let highest = (0..count)
        .flat_map(|index| {
            columns
                .iter()
                .map(move |stacks| stacks.iter().map(|stack| stack.values[index]).sum::<u32>())
        })
        .max()
        .unwrap_or(0);
    let (scale_top, gap) = nice(f64::from(highest), 4, 1.0);
    let y = |value: f64| base - value / scale_top * height;
    drawn.grid = gridlines(scale_top, gap, Scale::Count, y);
    let together = float(columns.len()) * column + float(columns.len().saturating_sub(1)) * 2.0;
    drawn.boxes = (0..count)
        .map(|index| {
            let mut boxes = Vec::new();
            for (nth, stacks) in columns.iter().enumerate() {
                let x = center(index) - together / 2.0 + float(nth) * (column + 2.0);
                let mut below = 0;
                for stack in stacks {
                    let value = stack.values[index];
                    if value > 0 {
                        let top = y(f64::from(below + value));
                        let rect = Rect {
                            x,
                            y: top,
                            width: column,
                            height: y(f64::from(below)) - top,
                        };
                        boxes.push((stack.class, rect, stack.outlined));
                    }
                    below += value;
                }
            }
            boxes
        })
        .collect();
}

/// `lines` through the weeks or months, centred on `center`, on the scale of the highest of
/// them, broken where one has no figure.
fn draw_lines(drawn: &mut DrawnPanel, lines: &[Line], scale: Scale, center: &dyn Fn(usize) -> f64) {
    let (base, height) = (drawn.base, drawn.base - drawn.top);
    let highest = lines
        .iter()
        .flat_map(|line| line.values.iter().flatten().copied())
        .fold(0.0, f64::max);
    let (highest, least) = match scale {
        Scale::Count | Scale::Days => (highest, 1.0),
        // 1× is always in sight
        Scale::Ratio => (highest.max(1.0), 0.25),
    };
    let gaps = if drawn.labelled { 4 } else { 6 };
    let (scale_top, gap) = nice(highest, gaps, least);
    let y = |value: f64| base - value / scale_top * height;
    drawn.grid = gridlines(scale_top, gap, scale, y);
    drawn.reference = (scale == Scale::Ratio).then(|| y(1.0));
    drawn.lines = lines
        .iter()
        .map(|line| {
            let mut path = String::new();
            let mut dots = Vec::new();
            let mut joined = false;
            for (index, value) in line.values.iter().enumerate() {
                if let Some(value) = value {
                    let point = (center(index), y(*value));
                    let command = if joined { 'L' } else { 'M' };
                    let _ = write!(path, "{command}{:.1},{:.1} ", point.0, point.1);
                    if line.dots {
                        dots.push(point);
                    }
                }
                joined = value.is_some();
            }
            DrawnLine {
                class: line.class,
                path: path.trim_end().to_owned(),
                dots,
            }
        })
        .collect();
}

fn draw(frame: Frame, count: usize, panels: &[Panel], label: &dyn Fn(usize) -> String) -> Drawing {
    let n = float(count.max(1));
    let step = ((frame.width - frame.left - frame.right) / n).max(frame.min_step);
    let width = frame.left + step * n + frame.right;
    let center = |index: usize| frame.left + step * float(index) + step / 2.0;
    let column = (step * 0.3).min(frame.max_column);

    let drawn = panels
        .iter()
        .enumerate()
        .map(|(at, panel)| {
            let labelled = at == 0;
            let top = frame.margin;
            let (title, key, height) = match panel {
                Panel::Columns { title, key, .. } => (title, key, frame.columns),
                Panel::Lines { title, key, .. } if labelled => (title, key, frame.lines),
                Panel::Lines { title, key, .. } => (title, key, frame.strip),
            };
            let base = top + height;
            let full = base + if labelled { LABELS } else { frame.margin };
            let mut drawn = DrawnPanel {
                title: title.clone(),
                key: key.clone(),
                top,
                base,
                height: full,
                grid: Vec::new(),
                reference: None,
                boxes: Vec::new(),
                lines: Vec::new(),
                labelled,
            };
            match panel {
                Panel::Columns { columns, .. } => {
                    draw_columns(&mut drawn, columns, count, column, &center);
                }
                Panel::Lines { lines, scale, .. } => {
                    draw_lines(&mut drawn, lines, *scale, &center);
                }
            }
            drawn
        })
        .collect();

    // every so many from the latest, which is always named
    let every = (frame.label_width / step).ceil().max(1.0);
    let last = count.saturating_sub(1);
    let labels = (0..count)
        .map(|index| (float(last - index) % every == 0.0).then(|| (center(index), label(index))))
        .collect();
    Drawing {
        frame,
        width,
        step,
        labels,
        panels: drawn,
    }
}

type I18n = leptos_i18n::I18nContext<crate::i18n::Locale>;

/// A week's or month's name, such as "Week of 9 Nov" or "November".
pub(crate) fn bucket_name(i18n: I18n, by: StatisticsBy, first: Date, today: Date) -> String {
    let locale = date_locale(i18n.get_locale_untracked());
    match by {
        StatisticsBy::Week => {
            let date = format::short_date(first, today, locale);
            t_string!(i18n, statistics.week_of, date).to_string()
        }
        StatisticsBy::Month => format::month(first, today, locale),
    }
}

/// The line under a chart that names what is under the pointer, and the way to its table.
#[component]
fn After(
    pointed: Signal<Option<String>>,
    table_id: String,
    shown: RwSignal<bool>,
) -> impl IntoView {
    let i18n = use_i18n();
    view! {
        // the table and the summary say the same, so screen readers skip it
        <div class="statistics-after">
            <p class="statistics-pointed" aria-hidden="true">
                {move || pointed.get().map(|text| view! { <i></i>{text} })}
            </p>
            <button
                type="button"
                class="action statistics-table-toggle"
                aria-expanded=move || shown.get().to_string()
                aria-controls=table_id
                on:click=move |_| shown.update(|shown| *shown = !*shown)
            >
                {move || if shown.get() {
                    t!(i18n, statistics.hide_table).into_any()
                } else {
                    t!(i18n, statistics.show_table).into_any()
                }}
            </button>
        </div>
    }
}

/// A chart's figures as a table, one row a week, month or column, named by `names`.
#[component]
fn FiguresTable(
    first: String,
    names: Vec<String>,
    table: Table,
    id: String,
    shown: RwSignal<bool>,
) -> impl IntoView {
    let heads = table
        .heads
        .into_iter()
        .map(|head| view! { <th scope="col" class="is-num">{head}</th> })
        .collect_view();
    let rows = names
        .into_iter()
        .zip(table.rows)
        .map(|(name, row)| {
            let cells = row
                .into_iter()
                .map(|cell| view! { <td class="is-num">{cell}</td> })
                .collect_view();
            view! { <tr><th scope="row">{name}</th>{cells}</tr> }
        })
        .collect_view();
    view! {
        <div class="task-table-wrap statistics-table" id=id hidden=move || !shown.get()>
            <table class="task-table">
                <thead>
                    <tr><th scope="col">{first}</th>{heads}</tr>
                </thead>
                <tbody>{rows}</tbody>
            </table>
        </div>
    }
}

/// Weeks or months one after another, from `firsts`, the first day of each, in `panels` that
/// scroll together. `pointed` names each week or month with its figures under the chart when
/// it's under the pointer, and `summary` says what the chart shows for screen readers.
#[component]
pub(crate) fn TimeChart(
    /// What the page's outline links to it by.
    id: &'static str,
    label: String,
    summary: String,
    by: StatisticsBy,
    firsts: Vec<Date>,
    panels: Vec<Panel>,
    pointed: Vec<String>,
    table: Table,
) -> impl IntoView {
    let i18n = use_i18n();
    let today = use_app().today();
    let locale = date_locale(i18n.get_locale_untracked());
    let summary_id = unique_id("statistics-summary");
    let table_id = unique_id("statistics-table");
    let under = RwSignal::new(None::<usize>);
    let shown = RwSignal::new(false);
    let scroller = NodeRef::<leptos::html::Div>::new();

    // opens on the latest week or month, at the right
    Effect::new(move || {
        if let Some(scroller) = scroller.get() {
            request_animation_frame(move || scroller.set_scroll_left(scroller.scroll_width()));
        }
    });

    let count = firsts.len();
    // the axis names a week by its Monday and a month by its name
    let label_of = {
        let firsts = firsts.clone();
        move |index: usize| match by {
            StatisticsBy::Week => format::short_date(firsts[index], today, locale),
            StatisticsBy::Month => format::short_month(firsts[index], today, locale),
        }
    };
    let panels = StoredValue::new(panels);
    let wide = panels.with_value(|panels| draw(WIDE, count, panels, &label_of));
    let compact = panels.with_value(|panels| draw(COMPACT, count, panels, &label_of));
    let pointed = StoredValue::new(pointed);
    let pointed_line = Signal::derive(move || {
        under
            .get()
            .and_then(|index| pointed.with_value(|lines| lines.get(index).cloned()))
    });
    let names = firsts
        .into_iter()
        .map(|first| bucket_name(i18n, by, first, today))
        .collect();
    let first_heading = match by {
        StatisticsBy::Week => t_string!(i18n, statistics.week),
        StatisticsBy::Month => t_string!(i18n, statistics.month),
    }
    .to_owned();

    view! {
        <div class="statistics" id=id role="group" aria-label=label>
            <p id=summary_id.clone() class="sr-only">{summary}</p>
            <div
                class="statistics-scroll"
                node_ref=scroller
                tabindex="0"
                role="group"
                aria-label=move || t_string!(i18n, statistics.scroll_label)
                aria-describedby=summary_id
                // a week redrawn under the pointer never hears it leave
                on:pointerleave=move |_| under.set(None)
            >
                <FrameView drawing=wide under />
                <FrameView drawing=compact under />
            </div>
        </div>
        <After pointed=pointed_line table_id=table_id.clone() shown />
        <FiguresTable first=first_heading names table id=table_id shown />
    }
}

/// A key: each name after a sample of its form.
fn key_view(key: Vec<Key>) -> impl IntoView {
    let items = key
        .into_iter()
        .map(|key| view! { <span class=key.class><i></i>{key.label}</span> })
        .collect_view();
    view! { <p class="profile-key statistics-key">{items}</p> }
}

/// The figures of a drawing's gridlines, in a drawing of their own over the gutter at the left,
/// which stays there as the weeks scroll under it. The paper behind them stops at the axis, so
/// a week's name under it isn't covered.
fn figures_view(
    lines: Vec<(f64, Option<String>)>,
    left: f64,
    width: f64,
    height: f64,
    axis: f64,
) -> impl IntoView {
    let texts = lines
        .into_iter()
        .filter_map(|(y, figure)| {
            figure.map(|figure| {
                view! { <text class="statistics-figure" x=left - 6.0 y=format!("{y:.1}")>{figure}</text> }
            })
        })
        .collect_view();
    view! {
        <svg
            class="statistics-figures"
            viewBox=format!("0 0 {left:.1} {height:.1}")
            style:width=format!("{:.3}%", left / width * 100.0)
            aria-hidden="true"
        >
            <rect class="statistics-gutter" x="0" y="0" width=left height=format!("{:.1}", axis + 1.0) />
            {texts}
        </svg>
    }
}

/// One drawing of a time chart, wide or compact, each of its panels under a title that stays at
/// the left as the weeks or months scroll under it. `under` is the one under the pointer.
#[component]
fn FrameView(drawing: Drawing, under: RwSignal<Option<usize>>) -> impl IntoView {
    let Drawing {
        frame,
        width,
        step,
        labels,
        panels,
    } = drawing;
    let right = width - frame.right;
    let labels = StoredValue::new(labels);
    let panels = panels
        .into_iter()
        .map(|panel| {
            let base = panel.base;
            let grid = panel
                .grid
                .iter()
                .map(|(y, _)| {
                    let y = format!("{y:.1}");
                    view! { <line class="statistics-grid" x1=frame.left x2=right y1=y.clone() y2=y /> }
                })
                .collect_view();
            let reference = panel.reference.map(|y| {
                let y = format!("{y:.1}");
                view! { <line class="statistics-reference" x1=frame.left x2=right y1=y.clone() y2=y /> }
            });
            let count = labels.with_value(Vec::len);
            let mut boxes = panel.boxes.into_iter();
            let buckets = (0..count)
                .map(|index| {
                    let x = frame.left + step * float(index);
                    let rects = boxes
                        .next()
                        .unwrap_or_default()
                        .into_iter()
                        .map(|(class, rect, outlined)| {
                            // an outline is kept inside its box, so the box is no bigger than the others
                            let inset = if outlined { OUTLINE_INSET } else { 0.0 };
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
                        .collect_view();
                    let label = panel
                        .labelled
                        .then(|| labels.with_value(|labels| labels[index].clone()))
                        .flatten()
                        .map(|(x, text)| {
                            view! { <text class="statistics-label" x=format!("{x:.1}") y=base + 18.0>{text}</text> }
                        });
                    view! {
                        <g class="statistics-bucket" class:is-preview=move || under.get() == Some(index)>
                            <rect
                                class="statistics-hit"
                                x=format!("{x:.1}")
                                y="0"
                                width=format!("{step:.1}")
                                height=format!("{:.1}", panel.height)
                                on:pointerenter=move |_| under.set(Some(index))
                                on:pointerleave=move |_| {
                                    if under.get_untracked() == Some(index) {
                                        under.set(None);
                                    }
                                }
                            />
                            {rects}
                            {label}
                        </g>
                    }
                })
                .collect_view();
            let lines = panel
                .lines
                .into_iter()
                .map(|DrawnLine { class, path, dots }| {
                    // drawn over the line, so each point sits on top of it
                    let dots = dots
                        .into_iter()
                        .map(|(cx, cy)| {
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
                    view! { <path class=class d=path />{dots} }
                })
                .collect_view();
            let height = panel.height;
            view! {
                <h3 class="statistics-title">{panel.title}</h3>
                <div class="statistics-plot">
                    <svg viewBox=format!("0 0 {width:.1} {height:.1}") aria-hidden="true">
                        {buckets}
                        {grid}
                        {reference}
                        <line class="statistics-axis" x1=frame.left x2=right y1=base y2=base />
                        {lines}
                    </svg>
                    {figures_view(panel.grid, frame.left, width, height, base)}
                </div>
                {key_view(panel.key)}
            }
        })
        .collect_view();
    view! {
        <div
            class=if frame.compact { "statistics-frame is-compact" } else { "statistics-frame is-wide" }
            style:width=format!("{:.3}%", width / frame.width * 100.0)
        >
            {panels}
        </div>
    }
}

/// Where a column chart's columns go.
#[derive(Clone, Copy)]
struct Bars {
    left: f64,
    step: f64,
    column: f64,
    base: f64,
    full: f64,
}

/// A column for each of `values` on the scale `y` gives, each in its room that hears the
/// pointer, with its name from `labels` under the axis.
fn column_bars(
    values: &[f64],
    labels: Vec<String>,
    class: &'static str,
    bars: Bars,
    y: &dyn Fn(f64) -> f64,
    under: RwSignal<Option<usize>>,
) -> impl IntoView + use<> {
    let Bars {
        left,
        step,
        column,
        base,
        full,
    } = bars;
    values
        .iter()
        .zip(labels)
        .enumerate()
        .map(|(index, (&value, label))| {
            let x = left + step * float(index);
            let center = x + step / 2.0;
            let bar = (value > 0.0).then(|| {
                view! {
                    <rect
                        class=class
                        x=format!("{:.2}", center - column / 2.0)
                        y=format!("{:.2}", y(value))
                        width=format!("{column:.2}")
                        height=format!("{:.2}", base - y(value))
                    />
                }
            });
            view! {
                <g class="statistics-bucket" class:is-preview=move || under.get() == Some(index)>
                    <rect
                        class="statistics-hit"
                        x=format!("{x:.1}")
                        y="0"
                        width=format!("{step:.1}")
                        height=format!("{full:.1}")
                        on:pointerenter=move |_| under.set(Some(index))
                        on:pointerleave=move |_| {
                            if under.get_untracked() == Some(index) {
                                under.set(None);
                            }
                        }
                    />
                    {bar}
                    <text class="statistics-label" x=format!("{center:.1}") y=base + 18.0>{label}</text>
                </g>
            }
        })
        .collect_view()
}

/// A few named columns side by side, such as the days of the week, in `class`'s form, with
/// `figure` writing each value. `names` name them in full, under the pointer and in the table.
#[component]
pub(crate) fn ColumnChart(
    /// What the page's outline links to it by.
    id: &'static str,
    title: String,
    summary: String,
    labels: Vec<String>,
    names: Vec<String>,
    values: Vec<f64>,
    class: &'static str,
    /// The least step between gridlines: 1 for tasks, less for hours.
    least: f64,
    figure: fn(f64) -> String,
    /// The heading of the table's first column, and of its figures.
    heads: (String, String),
) -> impl IntoView {
    let summary_id = unique_id("statistics-summary");
    let table_id = unique_id("statistics-table");
    let under = RwSignal::new(None::<usize>);
    let shown = RwSignal::new(false);

    let (width, left, right, top, height) = (360.0, 34.0, 6.0, 10.0, 120.0);
    let base = top + height;
    let full = base + LABELS;
    let highest = values.iter().copied().fold(0.0, f64::max);
    let (scale_top, gap) = nice(highest, 4, least);
    let y = |value: f64| base - value / scale_top * height;
    let grid = gridlines(scale_top, gap, Scale::Count, y);
    let step = (width - left - right) / float(values.len().max(1));
    let column = (step * 0.55).min(28.0);
    let grid_lines = grid
        .iter()
        .map(|(y, _)| {
            let y = format!("{y:.1}");
            view! { <line class="statistics-grid" x1=left x2=width - right y1=y.clone() y2=y /> }
        })
        .collect_view();
    let columns = column_bars(
        &values,
        labels,
        class,
        Bars {
            left,
            step,
            column,
            base,
            full,
        },
        &y,
        under,
    );
    let figures = grid
        .into_iter()
        .filter_map(|(y, text)| {
            text.map(|text| {
                view! { <text class="statistics-figure" x=left - 6.0 y=format!("{y:.1}")>{text}</text> }
            })
        })
        .collect_view();
    let lines = StoredValue::new(
        names
            .iter()
            .zip(&values)
            .map(|(name, &value)| format!("{name}: {}", figure(value)))
            .collect::<Vec<_>>(),
    );
    let pointed = Signal::derive(move || {
        under
            .get()
            .and_then(|index| lines.with_value(|lines| lines.get(index).cloned()))
    });
    let table = Table {
        heads: vec![heads.1],
        rows: values
            .into_iter()
            .map(|value| vec![figure(value)])
            .collect(),
    };
    let label = title.clone();
    let described = summary_id.clone();
    view! {
        <div class="statistics statistics-columns" id=id role="group" aria-label=label aria-describedby=described>
            <p id=summary_id class="sr-only">{summary}</p>
            <h3 class="statistics-title">{title}</h3>
            <svg
                viewBox=format!("0 0 {width:.1} {full:.1}")
                aria-hidden="true"
                on:pointerleave=move |_| under.set(None)
            >
                {columns}
                {grid_lines}
                <line class="statistics-axis" x1=left x2=width - right y1=base y2=base />
                {figures}
            </svg>
            <After pointed table_id=table_id.clone() shown />
            <FiguresTable first=heads.0 names table id=table_id shown />
        </div>
    }
}
