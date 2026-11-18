//! The Gantt chart of a list (V3): each task with a deadline as a bar from its start date, or the
//! day it was added, to the reader's own date, the share done in ink, and a dash-dot tail on to
//! the real deadline where the safety margin moves it (M8). Sub-tasks sit under their parent;
//! tasks without a deadline are listed under the chart. It opens by the week on today and scrolls
//! through time. On a phone each bar is under its title, which stays in view while the bars move.
//! Styles: `style/components/gantt.css`.

use std::collections::{HashMap, HashSet};

use eventually_api::{Task, TaskState};
use jiff::ToSpan;
use jiff::civil::Date;
use leptos::prelude::*;

use crate::components::{DueText, opens};
use crate::family;
use crate::format;
use crate::i18n::{t, t_string, use_i18n};
use crate::ranking::{self, Place};
use crate::state::{category_name, date_locale, use_app};
use crate::words;

/// How many pixels of the days before today show when the chart opens on it.
const TODAY_ROOM: i32 = 48;

/// About how many pixels a tick's label needs.
const TICK_LABEL: i32 = 44;
/// The same for a label with its year.
const TICK_LABEL_YEAR: i32 = 64;

/// How much time the chart's width holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Zoom {
    /// A day is 24 pixels wide, ticked by the week.
    Weeks,
    /// A day is 6 pixels wide, ticked by the month.
    Months,
    /// Everything from the first start to the last deadline fits the width.
    Fit,
}

impl Zoom {
    const ALL: [Self; 3] = [Self::Weeks, Self::Months, Self::Fit];
}

/// The days the chart spans, from `from` up to but not including `to`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Span {
    from: Date,
    to: Date,
}

impl Span {
    /// The chart's days: from the first start, or today if that's earlier, through the last
    /// deadline, with a little room on either side.
    fn of(bars: &[(Date, Date)], today: Date, zoom: Zoom) -> Self {
        let first = bars
            .iter()
            .map(|&(start, _)| start)
            .min()
            .unwrap_or(today)
            .min(today);
        let last = bars
            .iter()
            .map(|&(_, due)| due)
            .max()
            .unwrap_or(today)
            .max(today);
        match zoom {
            Zoom::Weeks => Self {
                from: monday(first),
                to: last.saturating_add(8.days()),
            },
            Zoom::Months => Self {
                from: first.first_of_month(),
                to: last.saturating_add(1.months()).first_of_month(),
            },
            Zoom::Fit => {
                let room = (days(first, last) / 20).max(3);
                Self {
                    from: first.saturating_sub(1.days()),
                    to: last.saturating_add((room + 1).days()),
                }
            }
        }
    }

    fn days(self) -> i32 {
        days(self.from, self.to).max(1)
    }

    /// Where the start of `date` falls, as a percentage of the chart's width.
    fn at(self, date: Date) -> f64 {
        f64::from(days(self.from, date)) * 100.0 / f64::from(self.days())
    }

    /// Whether the axis is ticked by the week, or else by the month.
    fn weekly(self, zoom: Zoom, compact: bool) -> bool {
        match zoom {
            Zoom::Weeks => true,
            Zoom::Months => false,
            Zoom::Fit => self.days() <= if compact { 35 } else { 70 },
        }
    }

    /// The ticks on the axis: each Monday, or each first of a month.
    fn ticks(self, weekly: bool) -> Vec<Date> {
        let mut ticks = Vec::new();
        let mut tick = if weekly {
            monday(self.from.saturating_add(6.days()))
        } else {
            self.from
                .saturating_add(1.days())
                .saturating_add(1.months())
                .first_of_month()
        };
        while tick < self.to {
            ticks.push(tick);
            tick = if weekly {
                tick.saturating_add(7.days())
            } else {
                tick.saturating_add(1.months())
            };
        }
        ticks
    }
}

fn days(from: Date, to: Date) -> i32 {
    from.until(to).map_or(0, |span| span.get_days())
}

fn monday(date: Date) -> Date {
    date.saturating_sub(i64::from(date.weekday().to_monday_zero_offset()).days())
}

/// Whether the window is as narrow as a phone's, where each bar goes under its title.
pub(super) fn is_compact() -> bool {
    window()
        .inner_width()
        .ok()
        .and_then(|width| width.as_f64())
        .is_some_and(|width| width <= 760.0)
}

/// A list's tasks as a Gantt chart. `ranks` numbers the tasks a list ranks, as Next up does;
/// `across` names each task's category, for lists of more than one; `hovered` follows the row
/// under the pointer, so Next up's profile can preview its share.
#[component]
pub(crate) fn Gantt(
    #[prop(into)] tasks: Signal<Vec<Task>>,
    #[prop(default = false)] ranks: bool,
    #[prop(default = false)] across: bool,
    #[prop(default = None)] hovered: Option<RwSignal<Option<i64>>>,
) -> impl IntoView {
    let i18n = use_i18n();
    let zoom = RwSignal::new(Zoom::Weeks);
    let compact = RwSignal::new(is_compact());
    let resize = window_event_listener(leptos::ev::resize, move |_| {
        let now = is_compact();
        if compact.get_untracked() != now {
            compact.set(now);
        }
    });
    on_cleanup(move || resize.remove());

    // a task leads the chart when it or a task under it has a deadline; the rest are listed
    let split = Memo::new(move |_| {
        let tasks = tasks.get();
        let roots = family::roots(&tasks);
        let dated: HashSet<i64> = tasks
            .iter()
            .filter(|task| task.due.is_some())
            .map(|task| roots[&task.id])
            .collect();
        let (charted, undated): (Vec<Task>, Vec<Task>) = tasks
            .into_iter()
            .partition(|task| dated.contains(&roots[&task.id]));
        let undated: Vec<Task> = undated
            .into_iter()
            .filter(|task| roots[&task.id] == task.id)
            .collect();
        (charted, undated)
    });

    let chart = move || {
        let (charted, _) = split.get();
        if charted.is_empty() {
            return view! { <p class="gantt-empty">{t!(i18n, views.gantt_empty)}</p> }.into_any();
        }
        let options = Options {
            zoom,
            compact: compact.get(),
            ranks,
            across,
            hovered,
        };
        chart(charted, options)
    };

    let undated = move || {
        let (_, undated) = split.get();
        (!undated.is_empty()).then(|| view! { <Undated tasks=undated /> })
    };

    move || {
        (!tasks.with(Vec::is_empty)).then(|| {
            view! {
                <div class="gantt" class:is-fit=move || zoom.get() == Zoom::Fit>
                    {chart}
                    {undated}
                </div>
            }
        })
    }
}

/// How the chart is drawn.
#[derive(Debug, Clone, Copy)]
struct Options {
    zoom: RwSignal<Zoom>,
    compact: bool,
    ranks: bool,
    across: bool,
    hovered: Option<RwSignal<Option<i64>>>,
}

/// The chart of the tasks that lead it, each followed by the tasks under it.
fn chart(charted: Vec<Task>, options: Options) -> AnyView {
    let i18n = use_i18n();
    let app = use_app();
    let today = app.today();
    let start_of = |task: &Task| task.start_date.unwrap_or_else(|| app.date_of(task.created));
    let bars: Vec<(Date, Date)> = charted
        .iter()
        .filter_map(|task| Some((start_of(task), task.due?)))
        .collect();
    let zoom = options.zoom.get();
    let span = Span::of(&bars, today, zoom);
    let day_width = match zoom {
        Zoom::Weeks => 24,
        Zoom::Months => 6,
        Zoom::Fit => 0,
    };
    let width = day_width * span.days();
    let scroller = NodeRef::<leptos::html::Div>::new();
    let to_today = move || {
        if let Some(element) = scroller.try_get_untracked().flatten() {
            element.set_scroll_left((day_width * days(span.from, today) - TODAY_ROOM).max(0));
        }
    };
    // it opens on today, with a little of the days before it
    request_animation_frame(to_today);
    let ticks = span.ticks(span.weekly(zoom, options.compact));
    let lines = ticks
        .iter()
        .map(|&tick| view! { <span class="gantt-line" style:left=format!("{:.3}%", span.at(tick))></span> })
        .collect_view();
    // the middle of today
    let now = format!(
        "{:.3}%",
        f64::midpoint(span.at(today), span.at(today.saturating_add(1.days())))
    );
    let margins = charted
        .iter()
        .any(|task| task.effective_due.is_some() && task.effective_due != task.due);
    let unestimated = charted
        .iter()
        .any(|task| task.due.is_some() && task.effort.is_none());
    let starts: Vec<Date> = charted.iter().map(start_of).collect();
    view! {
        <div class="gantt-scroll" node_ref=scroller>
            <div
                class="gantt-body"
                style:--gantt-chart=(zoom != Zoom::Fit).then(|| format!("{width}px"))
                style:--today=now.clone()
            >
                <div class="gantt-head">
                    <ZoomTabs zoom=options.zoom on_today=Callback::new(move |()| to_today()) />
                    <div class="gantt-axis" aria-hidden="true">
                        {axis(span, &ticks, span.weekly(zoom, options.compact), width)}
                        <span class="gantt-today-label" style:left=now.clone()>{t!(i18n, views.today)}</span>
                    </div>
                </div>
                <div class="gantt-lines" aria-hidden="true">
                    {lines}
                    <span class="gantt-today" style:left=now.clone()></span>
                </div>
                <ol class="gantt-rows">{rows(charted, &starts, span, options)}</ol>
            </div>
        </div>
        <Key margins unestimated />
    }
    .into_any()
}

/// The labels of the axis' ticks: "2 Nov" by the week, "Nov" by the month. A label too close to
/// the right edge would run off it, so it's left out; its line stays. `width` is the chart's
/// width in pixels, 0 when it fits the column.
fn axis(span: Span, ticks: &[Date], weekly: bool, width: i32) -> impl IntoView + use<> {
    let i18n = use_i18n();
    let today = use_app().today();
    let locale = date_locale(i18n.get_locale_untracked());
    // a label with its year ("Jun 2027") needs more room than one without
    let limit = |tick: Date| {
        let year = tick.year() != today.year();
        match (width > 0, year) {
            (true, _) => {
                let label = if year { TICK_LABEL_YEAR } else { TICK_LABEL };
                100.0 - f64::from(label) * 100.0 / f64::from(width)
            }
            (false, false) => 93.0,
            (false, true) => 89.0,
        }
    };
    ticks
        .iter()
        .filter(|&&tick| span.at(tick) < limit(tick))
        .map(|&tick| {
            let label = if weekly {
                format::short_date(tick, today, locale)
            } else {
                format::short_month(tick, today, locale)
            };
            view! {
                <span
                    class="gantt-tick"
                    class:is-year=tick.year() != today.year()
                    style:left=format!("{:.3}%", span.at(tick))
                >
                    {label}
                </span>
            }
        })
        .collect_view()
}

/// The chart's rows, with the tasks a list ranks numbered when it ranks them.
fn rows(
    charted: Vec<Task>,
    starts: &[Date],
    span: Span,
    options: Options,
) -> impl IntoView + use<> {
    let depths = family::depths(&charted);
    let places = if options.ranks {
        let roots: Vec<Task> = charted
            .iter()
            .filter(|task| depths[&task.id] == 0)
            .cloned()
            .collect();
        ranking::places(&roots, false)
    } else {
        HashMap::new()
    };
    charted
        .into_iter()
        .zip(starts.iter().copied())
        .map(|(task, start)| {
            let row = Row {
                depth: depths[&task.id],
                place: places.get(&task.id).copied(),
                start,
                across: options.across,
            };
            gantt_row(task, row, span, options.hovered)
        })
        .collect_view()
}

/// "Weeks, Months, Fit": how much time the chart's width holds, and a way back to today from
/// wherever it has scrolled to.
#[component]
fn ZoomTabs(zoom: RwSignal<Zoom>, on_today: Callback<()>) -> impl IntoView {
    let i18n = use_i18n();
    let tabs = Zoom::ALL
        .into_iter()
        .map(|option| {
            let label = move || match option {
                Zoom::Weeks => t_string!(i18n, views.weeks),
                Zoom::Months => t_string!(i18n, views.months),
                Zoom::Fit => t_string!(i18n, views.fit),
            };
            view! {
                <button
                    type="button"
                    class="filters-button"
                    aria-pressed=move || (zoom.get() == option).to_string()
                    on:click=move |_| zoom.set(option)
                >
                    {label}
                </button>
            }
        })
        .collect_view();
    view! {
        <div class="gantt-zoom filters" role="group" aria-label=move || t_string!(i18n, views.scale)>
            {tabs}
            <Show when=move || zoom.get() != Zoom::Fit>
                <button type="button" class="action gantt-to-today" on:click=move |_| on_today.run(())>
                    {t!(i18n, views.today)}
                </button>
            </Show>
        </div>
    }
}

/// Where a task's row sits in the chart.
#[derive(Debug, Clone, Copy)]
struct Row {
    depth: usize,
    place: Option<Place>,
    /// Its start date, or the day it was added.
    start: Date,
    across: bool,
}

/// A task's row: its title and what to know about it on the left, its bar on the right.
fn gantt_row(
    task: Task,
    row: Row,
    span: Span,
    hovered: Option<RwSignal<Option<i64>>>,
) -> impl IntoView + use<> {
    let i18n = use_i18n();
    let app = use_app();
    let today = app.today();
    let locale = date_locale(i18n.get_locale_untracked());
    let id = task.id;
    let href = format!("/tasks/{id}");
    let open = task.state == TaskState::Open;
    let upcoming = open && task.start_date.is_some_and(|start| start > today);

    let rank = row.place.map(|place| {
        view! {
            <span class="gantt-rank">
                {place.number}
                {place.tied.then(|| view! { "=" <span class="sr-only">" "{t!(i18n, order.tied)}</span> })}
            </span>
        }
    });
    let starts = upcoming.then(|| {
        let date = format::date(row.start, today, locale);
        view! { <span>{t!(i18n, views.starts_on, date)}</span> }
    });
    // on a phone the bar may run past the window, so the dates come here too
    let due = task.deadline.map(|deadline| {
        view! {
            <span class="gantt-meta-due">
                {t!(i18n, views.due_on)}" "
                <DueText deadline due=task.due effective=task.effective_due />
            </span>
        }
    });
    let category = (row.across && row.depth == 0)
        .then(|| app.category(task.category_id))
        .flatten()
        .map(|category| view! { <span>{category_name(&category)}</span> });

    let track = track(&task, row.start, span);

    let has_meta = starts.is_some() || due.is_some() || category.is_some();
    let sub = row.depth > 0;
    let click = opens(href.clone());
    view! {
        <li
            class="gantt-row"
            class:is-sub=sub
            class:is-upcoming=upcoming
            class:is-closed=!open
            class:is-previewed=move || hovered.is_some_and(|hovered| hovered.get() == Some(id))
            style:--depth=row.depth.to_string()
            on:click=click
            on:pointerenter=move |_| { if let Some(hovered) = hovered { hovered.set(Some(id)); } }
            on:pointerleave=move |_| { if let Some(hovered) = hovered { hovered.set(None); } }
        >
            <div class="gantt-label">
                <span class="gantt-line1">
                    {rank}
                    <a class="gantt-title" href=href>{task.title}</a>
                </span>
                {has_meta.then(|| view! { <span class="gantt-meta">{starts}{category}{due}</span> })}
            </div>
            <div class="gantt-track">{track}</div>
        </li>
    }
}

/// A task's bar, its margin's tail and its date; or that it has no deadline of its own.
fn track(task: &Task, start: Date, span: Span) -> AnyView {
    let i18n = use_i18n();
    let today = use_app().today();
    let locale = date_locale(i18n.get_locale_untracked());
    let open = task.state == TaskState::Open;
    match (task.deadline, task.due) {
        (Some(deadline), Some(due)) => {
            let effective = task.effective_due.unwrap_or(due);
            let left = span.at(start).max(0.0);
            let end = span.at(effective.saturating_add(1.days()));
            let real = span.at(due.saturating_add(1.days()));
            let width = (end.min(100.0) - left).max(0.0);
            let cut = end > 100.0;
            let overdue = open && due < today;
            // the date sits over the end of the bar, or over its start where the end is too
            // close to the chart's left edge for it
            let (anchor_left, anchor_right) = if real < 25.0 {
                (Some(format!("{left:.3}%")), None)
            } else {
                (None, Some(format!("{:.3}%", 100.0 - real.min(100.0))))
            };
            let done = task
                .effort
                .filter(|&effort| effort > 0.0)
                .map(|effort| (task.time_spent / effort).clamp(0.0, 1.0) * 100.0);
            let tail = (real > end).then(|| {
                view! {
                    <span
                        class="gantt-tail"
                        style:left=format!("{:.3}%", end)
                        style:width=format!("{:.3}%", real.min(100.0) - end)
                    ></span>
                }
            });
            let end_tick = (real <= 100.0).then(|| {
            view! { <span class="gantt-end" style:left=format!("calc({real:.3}% - 1px)")></span> }
        });
            let first = format::date(start, today, locale);
            let last = format::date(due, today, locale);
            let percent = done.map_or(0.0, f64::round).to_string();
            let summary = match done {
                Some(_) => t_string!(i18n, views.bar_done, first, last, percent).to_string(),
                None => t_string!(i18n, views.bar, first, last).to_string(),
            };
            view! {
            <span class="sr-only">{summary}</span>
            <span
                class="gantt-bar"
                class:is-unestimated=done.is_none()
                class:is-cut-end=cut
                style:left=format!("{left:.3}%")
                style:width=format!("{width:.3}%")
                aria-hidden="true"
            >
                {done.map(|done| view! { <span class="gantt-done" style:width=format!("{done:.3}%")></span> })}
            </span>
            {tail}
            {end_tick}
            <span
                class="gantt-date"
                class:is-overdue=overdue
                style:left=anchor_left
                style:right=anchor_right
                aria-hidden="true"
            >
                <DueText deadline due=task.due effective=task.effective_due />
            </span>
        }
        .into_any()
        }
        _ => view! { <span class="gantt-nodate">{t!(i18n, views.no_deadline_of_its_own)}</span> }
            .into_any(),
    }
}

/// What the bars and lines mean, under the chart.
#[component]
fn Key(margins: bool, unestimated: bool) -> impl IntoView {
    let i18n = use_i18n();
    view! {
        <p class="gantt-key" aria-hidden="true">
            <span class="gantt-key-item"><span class="gantt-key-bar"></span>{t!(i18n, views.key_bar)}</span>
            {margins.then(|| view! {
                <span class="gantt-key-item"><span class="gantt-key-tail"></span>{t!(i18n, views.key_margin)}</span>
            })}
            {unestimated.then(|| view! {
                <span class="gantt-key-item"><span class="gantt-key-dashed"></span>{t!(i18n, views.key_unestimated)}</span>
            })}
            <span class="gantt-key-item"><span class="gantt-key-today"></span>{t!(i18n, views.today_key)}</span>
        </p>
    }
}

/// The tasks without a deadline, listed beside the chart in the list's order (V3).
#[component]
fn Undated(tasks: Vec<Task>) -> impl IntoView {
    let i18n = use_i18n();
    let app = use_app();
    let today = app.today();
    let locale = date_locale(i18n.get_locale_untracked());
    let count = tasks.len();
    let places = ranking::places(&tasks, false);
    let items = tasks
        .into_iter()
        .map(|task| {
            let place = places.get(&task.id).copied();
            let category = app
                .category(task.category_id)
                .map(|category| category_name(&category))
                .unwrap_or_default();
            let starts = task
                .start_date
                .filter(|&start| start > today && task.state == TaskState::Open)
                .map(|start| {
                    let date = format::date(start, today, locale);
                    view! { {t!(i18n, views.starts_on, date)}" · " }
                });
            let left = match task.remaining_effort {
                Some(left) => words::rounded(i18n, left).into_any(),
                None => view! { <span class="tag">{t!(i18n, effort.no_estimate)}</span> }.into_any(),
            };
            view! {
                <li class="rail-item">
                    <span class="rail-rank">
                        {place.map(|place| view! {
                            {place.number}
                            {place.tied.then(|| view! { "=" <span class="sr-only">" "{t!(i18n, order.tied)}</span> })}
                        })}
                    </span>
                    <span class="rail-text">
                        <a class="rail-title" href=format!("/tasks/{}", task.id)>{task.title}</a>
                        <span class="rail-meta">{starts}{category}</span>
                    </span>
                    <span class="rail-num">{left}</span>
                </li>
            }
        })
        .collect_view();
    view! {
        <section class="gantt-undated rail" aria-labelledby="gantt-undated">
            <h2 class="rail-heading" id="gantt-undated">
                {t!(i18n, views.undated)}
                <span>{count}</span>
            </h2>
            <ol class="rail-list">{items}</ol>
        </section>
    }
}
