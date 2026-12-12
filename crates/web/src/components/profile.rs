//! The profile (F4, F10): the reader's days as terrain. It opens on today and the next 14 days and
//! scrolls through time, fetching more days as it nears the ones it has. Each day's planned hours
//! are stacked per task in Next up's order under the dashed line of free time, on top of the time
//! logged that day in ink: solid the hours that can't wait for a later day, striped above them those
//! that could. The hours over the line are cross-hatched, the reader's own deadlines
//! marked, and the selected task's share in pink. Drawn as SVG, once wide and once compact for a
//! phone; CSS shows the one that fits. Styles: `style/components/pacing.css`.

use std::collections::HashMap;
use std::fmt::Write as _;

use eventually_api::{Deadline, PacingDay, PacingDays, PlannedTask, Task};
use jiff::ToSpan;
use jiff::civil::{Date, Weekday};
use leptos::prelude::*;

use super::gantt::is_compact;
use crate::api;
use crate::format;
use crate::i18n::{t, t_string, use_i18n};
use crate::state::{date_locale, use_app};

/// How many days the chart's width holds.
const VISIBLE_DAYS: i32 = 14;

/// How many days to fetch at a time, on either side.
const LOAD_DAYS: i32 = 28;

/// Where things go in one drawing.
#[derive(Debug, Clone, Copy)]
struct Frame {
    /// The width that holds [`VISIBLE_DAYS`]; more days make the drawing wider.
    width: f64,
    height: f64,
    /// The highest the stack can reach, under the marker labels.
    top: f64,
    /// The axis.
    base: f64,
    side: f64,
    compact: bool,
}

const WIDE: Frame = Frame {
    width: 840.0,
    height: 214.0,
    top: 78.0,
    base: 170.0,
    side: 16.0,
    compact: false,
};

const COMPACT: Frame = Frame {
    width: 358.0,
    height: 150.0,
    top: 60.0,
    base: 128.0,
    side: 4.0,
    compact: true,
};

/// About how wide a character of a marker label is, for keeping labels apart.
const CHAR_WIDTH: f64 = 6.1;

impl Frame {
    /// A day's width in the drawing.
    fn step(self) -> f64 {
        (self.width - 2.0 * self.side) / f64::from(VISIBLE_DAYS)
    }

    /// A day's width on the screen, in a chart `shown` pixels wide.
    fn day_pixels(self, shown: f64) -> f64 {
        shown * self.step() / self.width
    }
}

/// A task's share of the days, as a stepped area: the hours that can't wait for a later day, or
/// those that could.
struct Band {
    task_id: i64,
    wait: bool,
    points: String,
}

/// The time logged on a task on a day.
struct Logged {
    task_id: i64,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

/// Hours over the free time on a day.
struct Over {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    hours: f64,
}

/// A deadline's marker: the tasks due that day, and its label or pin.
struct Marker {
    x: f64,
    top: f64,
    task_ids: Vec<i64>,
    soft: bool,
    yours: bool,
    label: Option<(f64, f64, bool, String)>,
    pin: Option<(f64, String)>,
}

/// A day under the axis.
struct DayLabel {
    x: f64,
    name: String,
    hours: Option<String>,
    weekend: bool,
    today: bool,
    over: bool,
}

struct Drawing {
    frame: Frame,
    /// The width of all of its days.
    width: f64,
    bands: Vec<Band>,
    logged: Vec<Logged>,
    overs: Vec<Over>,
    /// The start of today, where there are days before it.
    today: Option<f64>,
    separators: Vec<f64>,
    free: Option<String>,
    markers: Vec<Marker>,
    days: Vec<DayLabel>,
}

/// What the drawing needs from Next up's list: each task's parent, deadline kind and dates, and
/// the number of the ranked task it belongs to.
#[derive(Debug, Clone, PartialEq)]
struct ListTask {
    title: String,
    soft: bool,
    due: Option<Date>,
    effective: Option<Date>,
    number: usize,
}

/// Each task's parent in the list, `None` for the tasks it ranks.
type Parents = HashMap<i64, Option<i64>>;

fn list_tasks(tasks: &[Task]) -> (Vec<(i64, ListTask)>, Parents) {
    let parents: Parents = tasks.iter().map(|task| (task.id, task.parent_id)).collect();
    let mut numbers: HashMap<i64, usize> = HashMap::new();
    let mut out = Vec::new();
    for task in tasks {
        let root = root_of(&parents, task.id);
        let next = numbers.len() + 1;
        let number = *numbers.entry(root).or_insert(next);
        out.push((
            task.id,
            ListTask {
                title: task.title.clone(),
                soft: matches!(task.deadline, Some(Deadline::Soft { .. })),
                due: task.due,
                effective: task.effective_due,
                number,
            },
        ));
    }
    (out, parents)
}

/// The task that starts `id`'s family in the list.
fn root_of(parents: &Parents, id: i64) -> i64 {
    let mut id = id;
    while let Some(Some(parent)) = parents.get(&id) {
        id = *parent;
    }
    id
}

/// Whether `id` is `selected` or part of it.
fn within(parents: &Parents, id: i64, selected: i64) -> bool {
    let mut next = Some(id);
    while let Some(id) = next {
        if id == selected {
            return true;
        }
        next = parents.get(&id).copied().flatten();
    }
    false
}

/// The planned hours of a day that don't fit: those over its free time, leaving out the time
/// logged, which has happened whatever the line says.
fn over_hours(day: &PacingDay) -> f64 {
    let Some(free) = day.free else {
        return 0.0;
    };
    let over = day.logged + day.planned - free.max(day.logged);
    if over > 0.005 { over } else { 0.0 }
}

fn draw(
    frame: Frame,
    days: &[PacingDay],
    list: &[(i64, ListTask)],
    today: Date,
    words: &Words,
) -> Drawing {
    let step = frame.step();
    let x_of = |index: usize| {
        #[expect(clippy::cast_precision_loss, reason = "a few thousand days")]
        let index = index as f64;
        frame.side + index * step
    };
    let highest = days
        .iter()
        .map(|day| (day.logged + day.planned).max(day.free.unwrap_or(0.0)))
        .fold(1.0, f64::max);
    let y = |hours: f64| frame.base - hours / highest * (frame.base - frame.top);

    let overs = days
        .iter()
        .enumerate()
        .filter_map(|(index, day)| {
            let free = day.free?;
            let hours = over_hours(day);
            let total = day.logged + day.planned;
            (hours > 0.0).then(|| Over {
                x: x_of(index),
                y: y(total),
                width: step,
                height: y(free.max(day.logged)) - y(total),
                hours,
            })
        })
        .collect();
    let separators = (1..days.len()).map(x_of).collect();
    let free = days.first().and_then(|day| day.free).map(|_| {
        let mut path = String::new();
        for (index, day) in days.iter().enumerate() {
            let free = y(day.free.unwrap_or(0.0));
            let command = if index == 0 { 'M' } else { 'L' };
            let _ = write!(
                path,
                "{command}{:.1},{free:.1} L{:.1},{free:.1} ",
                x_of(index),
                x_of(index + 1)
            );
        }
        path.trim_end().to_owned()
    });

    let today_x = days
        .iter()
        .position(|day| day.date == today)
        .filter(|&index| index > 0)
        .map(x_of);
    Drawing {
        frame,
        width: x_of(days.len()) + frame.side,
        bands: bands(days, &x_of, &y),
        logged: logged(days, step, &x_of, &y),
        overs,
        today: today_x,
        separators,
        free,
        markers: markers(frame, days, list, today, words, &x_of),
        days: day_labels(days, today, words, frame.compact, &x_of),
    }
}

/// The time logged on each task on each day, stacked from the axis in ink.
fn logged(
    days: &[PacingDay],
    width: f64,
    x_of: &dyn Fn(usize) -> f64,
    y: &dyn Fn(f64) -> f64,
) -> Vec<Logged> {
    let mut rects = Vec::new();
    for (index, day) in days.iter().enumerate() {
        let mut below = 0.0;
        for task in &day.logged_tasks {
            let above = below + task.hours;
            rects.push(Logged {
                task_id: task.task_id,
                x: x_of(index),
                y: y(above),
                width,
                height: y(below) - y(above),
            });
            below = above;
        }
    }
    rects
}

/// Each task's planned hours as stepped areas, on top of the time logged: first the hours of each
/// task that can't wait for a later day, the first task in Next up at the bottom, then in the same
/// order the hours that could, so the day's must-do reads as one height. Without free time, all of
/// it counts as must-do. An area runs only from the task's first day to its last, so a long chart
/// stays light.
fn bands(days: &[PacingDay], x_of: &dyn Fn(usize) -> f64, y: &dyn Fn(f64) -> f64) -> Vec<Band> {
    let mut order: Vec<i64> = Vec::new();
    for day in days {
        for planned in &day.tasks {
            if !order.contains(&planned.task_id) {
                order.push(planned.task_id);
            }
        }
    }
    let must = |day: &PacingDay, planned: &PlannedTask| {
        if day.must.is_some() {
            planned.must.min(planned.hours)
        } else {
            planned.hours
        }
    };
    let mut below: Vec<f64> = days.iter().map(|day| day.logged).collect();
    let mut bands = Vec::new();
    for wait in [false, true] {
        for &task_id in &order {
            let hours: Vec<f64> = days
                .iter()
                .map(|day| {
                    day.tasks
                        .iter()
                        .find(|planned| planned.task_id == task_id)
                        .map_or(0.0, |planned| {
                            let must = must(day, planned);
                            if wait { planned.hours - must } else { must }
                        })
                })
                .collect();
            if let Some(points) = area(&hours, &below, x_of, y) {
                bands.push(Band {
                    task_id,
                    wait,
                    points,
                });
            }
            for (below, hours) in below.iter_mut().zip(&hours) {
                *below += hours;
            }
        }
    }
    bands
}

/// The stepped area of `hours` on each day stacked on `below`, from the first day with any to the
/// last; `None` without any.
fn area(
    hours: &[f64],
    below: &[f64],
    x_of: &dyn Fn(usize) -> f64,
    y: &dyn Fn(f64) -> f64,
) -> Option<String> {
    // a share of a few seconds isn't drawn
    let first = hours.iter().position(|&hours| hours > 0.005)?;
    let last = hours.iter().rposition(|&hours| hours > 0.005)?;
    let mut points = String::new();
    for index in first..=last {
        let upper = y(below[index] + hours[index]);
        let _ = write!(
            points,
            "{:.1},{upper:.1} {:.1},{upper:.1} ",
            x_of(index),
            x_of(index + 1),
        );
    }
    for index in (first..=last).rev() {
        let lower = y(below[index]);
        let _ = write!(
            points,
            "{:.1},{lower:.1} {:.1},{lower:.1} ",
            x_of(index + 1),
            x_of(index),
        );
    }
    Some(points.trim_end().to_owned())
}

/// A marker at the end of each day from today on that is a deadline, the reader's own where
/// their margin moves it; tasks due the same day share one. A label goes into the first row at
/// the top where it doesn't run into the one before; on a phone, a pin with the number of the
/// task in the list.
fn markers(
    frame: Frame,
    days: &[PacingDay],
    list: &[(i64, ListTask)],
    today: Date,
    words: &Words,
    x_of: &dyn Fn(usize) -> f64,
) -> Vec<Marker> {
    let (Some(opening), Some(closing)) = (days.first(), days.last()) else {
        return Vec::new();
    };
    let mut groups: Vec<(Date, Vec<&(i64, ListTask)>)> = Vec::new();
    for entry in list {
        let Some(date) = entry
            .1
            .effective
            .filter(|&date| opening.date.max(today) <= date && date <= closing.date)
        else {
            continue;
        };
        match groups.iter_mut().find(|(day, _)| *day == date) {
            Some((_, items)) => items.push(entry),
            None => groups.push((date, vec![entry])),
        }
    }
    groups.sort_by_key(|(date, _)| *date);
    let mut row_ends: Vec<f64> = Vec::new();
    let width = x_of(days.len()) + frame.side;
    groups
        .into_iter()
        .map(|(date, items)| {
            let index = usize::try_from((date - opening.date).get_days()).unwrap_or(0);
            let x = x_of(index + 1);
            let yours = items.iter().any(|(_, task)| task.effective != task.due);
            let soft = items.iter().all(|(_, task)| task.soft);
            let task_ids: Vec<i64> = items.iter().map(|(id, _)| *id).collect();
            let mut row_for = |from: f64, to: f64| {
                let row = row_ends
                    .iter()
                    .position(|&end| end < from)
                    .unwrap_or(row_ends.len());
                if row == row_ends.len() {
                    row_ends.push(to);
                } else {
                    row_ends[row] = to;
                }
                #[expect(clippy::cast_precision_loss, reason = "a handful of rows")]
                let row = row as f64;
                row
            };
            if frame.compact {
                let row = row_for(x - 18.0, x);
                let cy = 10.0 + row * 18.0;
                return Marker {
                    x,
                    top: cy + 8.0,
                    task_ids,
                    soft,
                    yours,
                    label: None,
                    pin: Some((cy, items[0].1.number.to_string())),
                };
            }
            let text = (words.marker)(&items[0].1.title, items.len() - 1, yours, date);
            #[expect(clippy::cast_precision_loss, reason = "labels are short")]
            let text_width = text.chars().count() as f64 * CHAR_WIDTH;
            let leftward = x + 5.0 + text_width > width;
            let (from, to) = if leftward {
                (x - 5.0 - text_width, x - 5.0)
            } else {
                (x + 5.0, x + 5.0 + text_width)
            };
            let row = row_for(from - 8.0, to);
            let label_y = 16.0 + row * 17.0;
            let label_x = if leftward { x - 5.0 } else { x + 5.0 };
            Marker {
                x,
                top: label_y + 4.0,
                task_ids,
                soft,
                yours,
                label: Some((label_x, label_y, leftward, text)),
                pin: None,
            }
        })
        .collect()
}

fn day_labels(
    days: &[PacingDay],
    today: Date,
    words: &Words,
    compact: bool,
    x_of: &dyn Fn(usize) -> f64,
) -> Vec<DayLabel> {
    days.iter()
        .enumerate()
        .map(|(index, day)| {
            let weekend = matches!(day.date.weekday(), Weekday::Saturday | Weekday::Sunday);
            let is_today = day.date == today;
            DayLabel {
                x: f64::midpoint(x_of(index), x_of(index + 1)),
                name: if is_today && !compact {
                    (words.today)()
                } else {
                    (words.day)(day.date, compact)
                },
                hours: (!compact).then(|| (words.hours)(day.logged + day.planned, day.free)),
                weekend,
                today: is_today,
                over: over_hours(day) > 0.0,
            }
        })
        .collect()
}

/// A day's name under the axis, short on a phone.
type DayWords = Box<dyn Fn(Date, bool) -> String>;
/// A day's planned hours, of its free hours if there are any.
type HoursWords = Box<dyn Fn(f64, Option<f64>) -> String>;
/// A marker's label: the first task's title, how many more are due that day, whether it is the
/// reader's own date, and the day.
type MarkerWords = Box<dyn Fn(&str, usize, bool, Date) -> String>;

/// The words the drawing uses, in the reader's locale.
struct Words {
    day: DayWords,
    today: Box<dyn Fn() -> String>,
    hours: HoursWords,
    marker: MarkerWords,
    over: Box<dyn Fn(f64) -> String>,
}

impl Words {
    fn new(i18n: leptos_i18n::I18nContext<crate::i18n::Locale>) -> Self {
        let locale = date_locale(i18n.get_locale_untracked());
        Self {
            day: Box::new(move |date, compact| {
                if compact {
                    format::weekday_letter(date, locale)
                } else {
                    format::weekday_day(date, locale)
                }
            }),
            today: Box::new(move || t_string!(i18n, views.today).to_string()),
            hours: Box::new(move |planned, free| {
                let planned = format::tenths(planned, locale);
                match free {
                    Some(free) => {
                        let free = format::tenths(free, locale);
                        t_string!(i18n, profile.hours_of, planned, free).to_string()
                    }
                    None => t_string!(i18n, effort.hours, n = planned).to_string(),
                }
            }),
            marker: Box::new(move |title, more, yours, date| {
                let title = title.to_owned();
                let date = format::weekday_day(date, locale);
                match (more, yours) {
                    (0, false) => t_string!(i18n, profile.marker, title, date).to_string(),
                    (0, true) => t_string!(i18n, profile.marker_yours, title, date).to_string(),
                    (more, false) => {
                        t_string!(i18n, profile.marker_more, title, more, date).to_string()
                    }
                    (more, true) => {
                        t_string!(i18n, profile.marker_more_yours, title, more, date).to_string()
                    }
                }
            }),
            over: Box::new(move |hours| {
                let hours = format::tenths(hours, locale);
                t_string!(i18n, profile.over, hours).to_string()
            }),
        }
    }
}

/// The chart's place in time: the days it has, which grow as it nears either end of them, and
/// the day at its left edge, which stays put when they change.
#[derive(Clone, Copy)]
struct Timeline {
    today: Date,
    /// The days to have.
    range: RwSignal<(Date, Date)>,
    loaded: RwSignal<Option<PacingDays>>,
    /// The days to draw.
    shown: Memo<Vec<PacingDay>>,
    scroller: NodeRef<leptos::html::Div>,
    /// The day at the left edge, counted from today.
    anchor: RwSignal<f64>,
}

impl Timeline {
    /// Starts on today, with `days` until the days around them come back.
    fn new(days: Signal<Vec<PacingDay>>, today: Date) -> Self {
        let app = use_app();
        let range = RwSignal::new((
            today.saturating_sub(LOAD_DAYS.days()),
            today.saturating_add((VISIBLE_DAYS + LOAD_DAYS - 1).days()),
        ));
        let fetched = LocalResource::new(move || {
            app.track_tasks();
            let (from, to) = range.get();
            async move { api::pacing_days(from, to).await.ok() }
        });
        let loaded = RwSignal::new(None::<PacingDays>);
        Effect::new(move |_| {
            if let Some(Some(days)) = fetched.get() {
                loaded.set(Some(days));
            }
        });
        let shown = Memo::new(move |_| {
            loaded.with(|loaded| match loaded {
                Some(loaded) => loaded.days.clone(),
                None => days.get(),
            })
        });
        let timeline = Self {
            today,
            range,
            loaded,
            shown,
            scroller: NodeRef::new(),
            anchor: RwSignal::new(0.0),
        };
        Effect::new(move |_| {
            shown.track();
            request_animation_frame(move || timeline.keep_place());
        });
        timeline
    }

    /// The first day drawn, counted from today.
    fn first_day(self) -> f64 {
        self.shown.with_untracked(|days| {
            days.first()
                .map_or(0.0, |day| f64::from((day.date - self.today).get_days()))
        })
    }

    /// A day's width on the screen.
    fn day_pixels(element: &web_sys::HtmlDivElement) -> f64 {
        let frame = if is_compact() { COMPACT } else { WIDE };
        frame.day_pixels(f64::from(element.client_width()))
    }

    /// Scrolls back to the day it was on, after the days or the chart's width changed.
    fn keep_place(self) {
        let Some(element) = self.scroller.try_get_untracked().flatten() else {
            return;
        };
        let offset = self.anchor.get_untracked() - self.first_day();
        #[expect(clippy::cast_possible_truncation, reason = "a chart's width in pixels")]
        element.set_scroll_left((offset * Self::day_pixels(&element)).round() as i32);
        self.load_more();
    }

    /// Follows the scrolling.
    fn scrolled(self) {
        let Some(element) = self.scroller.get_untracked() else {
            return;
        };
        let days = f64::from(element.scroll_left()) / Self::day_pixels(&element);
        self.anchor.set(self.first_day() + days);
        self.load_more();
    }

    fn back_to_today(self) {
        self.anchor.set(0.0);
        self.keep_place();
    }

    /// Whether the chart has scrolled away from today.
    fn is_away(self) -> bool {
        self.anchor.get().abs() >= 0.5
    }

    /// Asks for more days when the chart is within its width of the end of those it has, while
    /// there are more.
    fn load_more(self) {
        let Some((earliest, latest)) = self
            .loaded
            .with_untracked(|loaded| loaded.as_ref().map(|days| (days.earliest, days.latest)))
        else {
            return;
        };
        let (from, to) = self.range.get_untracked();
        let left = self.anchor.get_untracked();
        let width = f64::from(VISIBLE_DAYS);
        let before = from > earliest && left - f64::from((from - self.today).get_days()) < width;
        let after = to < latest && f64::from((to - self.today).get_days()) - left < 2.0 * width;
        if before || after {
            let add = LOAD_DAYS.days();
            self.range.set((
                if before {
                    from.saturating_sub(add)
                } else {
                    from
                },
                if after { to.saturating_add(add) } else { to },
            ));
        }
    }
}

/// The profile, opening with `days` from `GET /me/pacing` until it has fetched the days around
/// them, with markers for the deadlines of `tasks`, Next up's list. `selected` and `hovered` pick
/// out a task's share; the pointer over a share sets `hovered`, so the list lights up its row.
#[component]
pub(crate) fn Profile(
    #[prop(into)] days: Signal<Vec<PacingDay>>,
    #[prop(into)] tasks: Signal<Vec<Task>>,
    #[prop(into)] selected: Signal<Option<i64>>,
    hovered: RwSignal<Option<i64>>,
) -> impl IntoView {
    let i18n = use_i18n();
    let today = use_app().today();
    let words = move || Words::new(i18n);
    let lists = Memo::new(move |_| tasks.with(|tasks| list_tasks(tasks)));
    let parents = Signal::derive(move || lists.with(|(_, parents)| parents.clone()));
    let picked = move |ids: Vec<i64>, signal: Signal<Option<i64>>| {
        move || {
            signal.get().is_some_and(|picked| {
                parents.with(|parents| ids.iter().any(|&id| within(parents, id, picked)))
            })
        }
    };

    // the task whose share is under the pointer, which the key names
    let pointed = RwSignal::new(None::<i64>);
    let point = Callback::new(move |(id, over): (i64, bool)| {
        if over {
            pointed.set(Some(id));
            hovered.set(Some(id));
        } else {
            if pointed.get_untracked() == Some(id) {
                pointed.set(None);
            }
            if hovered.get_untracked() == Some(id) {
                hovered.set(None);
            }
        }
    });

    let timeline = Timeline::new(days, today);
    let shown = timeline.shown;
    let resize = window_event_listener(leptos::ev::resize, move |_| timeline.keep_place());
    on_cleanup(move || resize.remove());

    let drawing = move |frame: Frame| {
        let days = shown.get();
        if days.is_empty() {
            return None;
        }
        let words = words();
        let drawing = lists.with(|(list, _)| draw(frame, &days, list, today, &words));
        Some(
            view! { <Svg drawing words point picked=Callback::new(move |(ids, hover): (Vec<i64>, bool)| {
                let signal = if hover { hovered.into() } else { selected };
                picked(ids, signal)()
            }) /> },
        )
    };
    let over_days = move || {
        let last = today.saturating_add((VISIBLE_DAYS - 1).days());
        shown.with(|days| {
            days.iter()
                .filter(|day| today <= day.date && day.date <= last && over_hours(day) > 0.0)
                .count()
        })
    };
    let summary = move || {
        let count = over_days();
        if shown.with(|days| days.first().is_some_and(|day| day.free.is_none())) {
            t!(i18n, profile.summary_calendar).into_any()
        } else if count == 0 {
            t!(i18n, profile.summary_fits).into_any()
        } else {
            t!(i18n, profile.summary, count = move || count).into_any()
        }
    };
    let logged_today = move || {
        let locale = date_locale(i18n.get_locale_untracked());
        shown.with(|days| {
            days.iter()
                .find(|day| day.date == today && day.logged > 0.0)
                .map(|day| {
                    let hours = format::tenths(day.logged, locale);
                    t_string!(i18n, profile.summary_logged, hours).to_string()
                })
        })
    };
    view! {
        <section class="profile" aria-label=move || t_string!(i18n, profile.label)>
            <p id="profile-summary" class="sr-only">{summary}" "{logged_today}</p>
            <div
                class="profile-scroll"
                node_ref=timeline.scroller
                tabindex="0"
                role="group"
                aria-label=move || t_string!(i18n, profile.days)
                on:scroll=move |_| timeline.scrolled()
                // a share redrawn under the pointer never hears it leave
                on:pointerleave=move |_| {
                    if let Some(id) = pointed.get_untracked() {
                        point.run((id, false));
                    }
                }
            >
                {move || drawing(WIDE)}
                {move || drawing(COMPACT)}
            </div>
        </section>
        <Key timeline tasks selected pointed=pointed.into() />
    }
}

/// What the drawing's parts mean, naming the `selected` task and the one whose share is
/// `pointed` at, and the way back to today from wherever it has scrolled to.
#[component]
fn Key(
    timeline: Timeline,
    tasks: Signal<Vec<Task>>,
    selected: Signal<Option<i64>>,
    pointed: Signal<Option<i64>>,
) -> impl IntoView {
    let i18n = use_i18n();
    let shown = timeline.shown;
    let title_of = move |id: i64| {
        tasks.with(|tasks| {
            tasks
                .iter()
                .find(|task| task.id == id)
                .map(|task| task.title.clone())
        })
    };
    let selected_title = move || title_of(selected.get()?);
    // a share can belong to a task that isn't in the list, such as one closed since
    let pointed_title = move || {
        let id = pointed.get().filter(|&id| selected.get() != Some(id))?;
        title_of(id).or_else(|| {
            shown.with(|days| {
                days.iter()
                    .flat_map(|day| day.logged_tasks.iter().chain(&day.tasks))
                    .find(|task| task.task_id == id)
                    .and_then(|task| task.title.clone())
            })
        })
    };
    let has_free = move || shown.with(|days| days.first().is_some_and(|day| day.free.is_some()));
    let has_logged = move || shown.with(|days| days.iter().any(|day| day.logged > 0.0));
    view! {
        <p class="profile-key">
            {move || selected_title().map(|title| view! {
                <span class="profile-key-selected"><i class="profile-key-chip"></i>{title}</span>
            })}
            {move || pointed_title().map(|title| view! {
                <span class="profile-key-pointed"><i></i>{title}</span>
            })}
            <Show when=has_logged>
                <span class="profile-key-logged"><i></i>{t!(i18n, profile.key_logged)}</span>
            </Show>
            <Show
                when=has_free
                fallback=move || view! {
                    <span class="profile-key-load"><i></i>{t!(i18n, profile.key_load)}</span>
                }
            >
                <span class="profile-key-load"><i></i>{t!(i18n, profile.key_must)}</span>
                <span class="profile-key-wait"><i></i>{t!(i18n, profile.key_wait)}</span>
            </Show>
            <Show when=has_free>
                <span class="profile-key-free"><i></i>{t!(i18n, profile.key_free)}</span>
                <span class="profile-key-over"><i></i>{t!(i18n, profile.key_over)}</span>
            </Show>
            <Show when=move || timeline.is_away()>
                <button type="button" class="action profile-back" on:click=move |_| timeline.back_to_today()>
                    {t!(i18n, profile.back_to_today)}
                </button>
            </Show>
        </p>
    }
}

/// One drawing of the profile. `point` hears when the pointer goes over a task's share and off it.
#[component]
fn Svg(
    drawing: Drawing,
    words: Words,
    picked: Callback<(Vec<i64>, bool), bool>,
    point: Callback<(i64, bool)>,
) -> impl IntoView {
    let frame = drawing.frame;
    let hatch = if frame.compact {
        "profile-hatch-compact"
    } else {
        "profile-hatch-wide"
    };
    let hatch_url = format!("url(#{hatch})");
    let wait = if frame.compact {
        "profile-wait-compact"
    } else {
        "profile-wait-wide"
    };
    let bands = drawing
        .bands
        .into_iter()
        .map(|band| {
            let id = band.task_id;
            let selected = move || picked.run((vec![id], false));
            let preview = move || picked.run((vec![id], true)) && !selected();
            // the stripes take the band's colour from a pattern of their own
            let is_wait = band.wait;
            let stripes = move || {
                is_wait.then(|| {
                    let state = if selected() {
                        "selected"
                    } else if preview() {
                        "preview"
                    } else {
                        "load"
                    };
                    format!("url(#{wait}-{state})")
                })
            };
            view! {
                <polygon
                    class="profile-band"
                    class:is-wait=band.wait
                    class:is-selected=selected
                    class:is-preview=preview
                    style:fill=stripes
                    on:pointerenter=move |_| point.run((id, true))
                    on:pointerleave=move |_| point.run((id, false))
                    points=band.points
                />
            }
        })
        .collect_view();
    let wait_patterns = ["load", "preview", "selected"]
        .into_iter()
        .map(|state| {
            view! {
                <pattern
                    id=format!("{wait}-{state}")
                    width="5"
                    height="5"
                    patternUnits="userSpaceOnUse"
                    patternTransform="rotate(45)"
                >
                    <rect class="profile-wait-ground" width="5" height="5" />
                    <rect class=format!("profile-wait-stripe is-{state}") width="2" height="5" />
                </pattern>
            }
        })
        .collect_view();
    let logged = drawing
        .logged
        .into_iter()
        .map(|logged| {
            let id = logged.task_id;
            view! {
                <rect
                    class="profile-logged"
                    class:is-selected=move || picked.run((vec![id], false))
                    class:is-preview=move || {
                        picked.run((vec![id], true)) && !picked.run((vec![id], false))
                    }
                    on:pointerenter=move |_| point.run((id, true))
                    on:pointerleave=move |_| point.run((id, false))
                    x=format!("{:.1}", logged.x)
                    y=format!("{:.1}", logged.y)
                    width=format!("{:.1}", logged.width)
                    height=format!("{:.1}", logged.height)
                />
            }
        })
        .collect_view();
    let today = drawing.today.map(|x| {
        let x = format!("{x:.1}");
        view! { <line class="profile-today" x1=x.clone() y1=frame.top - 18.0 x2=x y2=frame.base /> }
    });
    let overs = drawing
        .overs
        .into_iter()
        .map(|over| {
            let label = (!frame.compact).then(|| {
                view! {
                    <text class="profile-over-label" x=format!("{:.1}", over.x + over.width / 2.0) y=format!("{:.1}", over.y - 6.0)>
                        {(words.over)(over.hours)}
                    </text>
                }
            });
            view! {
                <rect
                    class="profile-over"
                    fill=hatch_url.clone()
                    x=format!("{:.1}", over.x)
                    y=format!("{:.1}", over.y)
                    width=format!("{:.1}", over.width)
                    height=format!("{:.1}", over.height)
                />
                {label}
            }
        })
        .collect_view();
    let separators = drawing
        .separators
        .into_iter()
        .map(|x| {
            let x = format!("{x:.1}");
            view! {
                <line class="profile-sep" x1=x.clone() y1=frame.base x2=x y2=frame.base - 12.0 />
            }
        })
        .collect_view();
    let free = drawing
        .free
        .map(|path| view! { <path class="profile-free" d=path /> });
    let markers = drawing
        .markers
        .into_iter()
        .map(|marker| {
            let x = format!("{:.1}", marker.x);
            let ids = marker.task_ids.clone();
            let is_selected = move || picked.run((ids.clone(), false));
            let is_preview = {
                let ids = marker.task_ids.clone();
                let is_selected = is_selected.clone();
                move || picked.run((ids.clone(), true)) && !is_selected()
            };
            let label = marker.label.map(|(label_x, label_y, leftward, text)| {
                let is_selected = is_selected.clone();
                let is_preview = is_preview.clone();
                view! {
                    <text
                        class="profile-label"
                        class:is-selected=is_selected
                        class:is-preview=is_preview
                        x=format!("{label_x:.1}")
                        y=format!("{label_y:.1}")
                        text-anchor=if leftward { "end" } else { "start" }
                    >
                        {text}
                    </text>
                }
            });
            let pin = marker.pin.map(|(cy, number)| {
                let is_selected = is_selected.clone();
                let is_preview = is_preview.clone();
                view! {
                    <circle
                        class="profile-pin"
                        class:is-yours=marker.yours
                        class:is-selected=is_selected
                        class:is-preview=is_preview
                        cx=x.clone()
                        cy=format!("{cy:.1}")
                        r="8"
                    />
                    <text class="profile-pin-num" x=x.clone() y=format!("{:.1}", cy + 4.0)>{number}</text>
                }
            });
            view! {
                <line
                    class="profile-marker"
                    class:is-soft=marker.soft
                    class:is-yours=marker.yours
                    class:is-selected=is_selected
                    class:is-preview=is_preview
                    x1=x.clone()
                    y1=format!("{:.1}", marker.top)
                    x2=x.clone()
                    y2=frame.base
                />
                {label}
                {pin}
            }
        })
        .collect_view();
    let days = drawing
        .days
        .into_iter()
        .map(|day| {
            let x = format!("{:.1}", day.x);
            let hours = day.hours.map(|hours| {
                view! {
                    <text class="profile-hours" class:is-over=day.over x=x.clone() y=frame.base + 35.0>
                        {hours}
                    </text>
                }
            });
            view! {
                <text
                    class="profile-day"
                    class:is-weekend=day.weekend
                    class:is-today=day.today
                    x=x.clone()
                    y=frame.base + 18.0
                >
                    {day.name}
                </text>
                {hours}
            }
        })
        .collect_view();
    view! {
        <svg
            class=if frame.compact { "is-compact" } else { "is-wide" }
            viewBox=format!("0 0 {:.1} {}", drawing.width, frame.height)
            style:width=format!("{:.3}%", drawing.width / frame.width * 100.0)
            role="img"
            aria-labelledby="profile-summary"
        >
            <defs>
                <pattern id=hatch width="10" height="10" patternUnits="userSpaceOnUse">
                    <path class="profile-hatch" d="M0 0l10 10M10 0l-10 10" />
                </pattern>
                {wait_patterns}
            </defs>
            {logged}
            {bands}
            {overs}
            {separators}
            {free}
            {today}
            {markers}
            {days}
        </svg>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sub_task_is_within_its_parent() {
        let parents = HashMap::from([(1, None), (2, Some(1)), (3, Some(2)), (4, None)]);
        assert!(within(&parents, 3, 1));
        assert!(within(&parents, 1, 1));
        assert!(!within(&parents, 1, 3));
        assert!(!within(&parents, 4, 1));
        assert_eq!(root_of(&parents, 3), 1);
    }
}
