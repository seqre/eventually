//! The profile (F4): the next 14 days as terrain. Each day's planned hours are stacked per task
//! in Next up's order under the dashed line of free time, the hours over it cross-hatched, the
//! reader's own deadlines marked, and the selected task's share in pink. Drawn as SVG, once wide
//! and once compact for a phone; CSS shows the one that fits. Styles:
//! `style/components/pacing.css`.

use std::collections::HashMap;
use std::fmt::Write as _;

use eventually_api::{Deadline, PacingDay, Task};
use jiff::civil::{Date, Weekday};
use leptos::prelude::*;

use crate::format;
use crate::i18n::{t, t_string, use_i18n};
use crate::state::date_locale;

/// Where things go in one drawing.
#[derive(Debug, Clone, Copy)]
struct Frame {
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

/// A task's share of the days, as a stepped area.
struct Band {
    task_id: i64,
    points: String,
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
    over: bool,
}

struct Drawing {
    frame: Frame,
    bands: Vec<Band>,
    overs: Vec<Over>,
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

fn draw(frame: Frame, days: &[PacingDay], list: &[(i64, ListTask)], words: &Words) -> Drawing {
    #[expect(clippy::cast_precision_loss, reason = "there are 14 days")]
    let step = (frame.width - 2.0 * frame.side) / days.len().max(1) as f64;
    let x_of = |index: usize| {
        #[expect(clippy::cast_precision_loss, reason = "there are 14 days")]
        let index = index as f64;
        frame.side + index * step
    };
    let highest = days
        .iter()
        .map(|day| day.planned.max(day.free.unwrap_or(0.0)))
        .fold(1.0, f64::max);
    let y = |hours: f64| frame.base - hours / highest * (frame.base - frame.top);

    // the bands, the first task in Next up at the bottom
    let mut order: Vec<i64> = Vec::new();
    for day in days {
        for planned in &day.tasks {
            if !order.contains(&planned.task_id) {
                order.push(planned.task_id);
            }
        }
    }
    let mut below = vec![0.0; days.len()];
    let mut bands = Vec::new();
    for task_id in order {
        let above: Vec<f64> = days
            .iter()
            .zip(&below)
            .map(|(day, below)| {
                below
                    + day
                        .tasks
                        .iter()
                        .find(|planned| planned.task_id == task_id)
                        .map_or(0.0, |planned| planned.hours)
            })
            .collect();
        let mut points = String::new();
        for (index, hours) in above.iter().enumerate() {
            let _ = write!(
                points,
                "{:.1},{:.1} {:.1},{:.1} ",
                x_of(index),
                y(*hours),
                x_of(index + 1),
                y(*hours)
            );
        }
        for (index, hours) in below.iter().enumerate().rev() {
            let _ = write!(
                points,
                "{:.1},{:.1} {:.1},{:.1} ",
                x_of(index + 1),
                y(*hours),
                x_of(index),
                y(*hours)
            );
        }
        bands.push(Band {
            task_id,
            points: points.trim_end().to_owned(),
        });
        below = above;
    }

    let overs = days
        .iter()
        .enumerate()
        .filter_map(|(index, day)| {
            let free = day.free?;
            (day.planned > free + 0.005).then(|| Over {
                x: x_of(index),
                y: y(day.planned),
                width: step,
                height: y(free) - y(day.planned),
                hours: day.planned - free,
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

    Drawing {
        frame,
        bands,
        overs,
        separators,
        free,
        markers: markers(frame, days, list, words, &x_of),
        days: day_labels(days, words, frame.compact, &x_of),
    }
}

/// A marker at the end of each day in the window that is a deadline, the reader's own where
/// their margin moves it; tasks due the same day share one. A label goes into the first row at
/// the top where it doesn't run into the one before; on a phone, a pin with the number of the
/// task in the list.
fn markers(
    frame: Frame,
    days: &[PacingDay],
    list: &[(i64, ListTask)],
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
            .filter(|&date| opening.date <= date && date <= closing.date)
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
            let width = text.chars().count() as f64 * CHAR_WIDTH;
            let leftward = x + 5.0 + width > frame.width;
            let (from, to) = if leftward {
                (x - 5.0 - width, x - 5.0)
            } else {
                (x + 5.0, x + 5.0 + width)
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
    words: &Words,
    compact: bool,
    x_of: &dyn Fn(usize) -> f64,
) -> Vec<DayLabel> {
    days.iter()
        .enumerate()
        .map(|(index, day)| {
            let weekend = matches!(day.date.weekday(), Weekday::Saturday | Weekday::Sunday);
            let over = day.free.is_some_and(|free| day.planned > free + 0.005);
            DayLabel {
                x: f64::midpoint(x_of(index), x_of(index + 1)),
                name: (words.day)(day.date, compact),
                hours: (!compact).then(|| (words.hours)(day.planned, day.free)),
                weekend,
                over,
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

/// The profile of the next 14 days, from `GET /me/pacing`'s days, with markers for the
/// deadlines of `tasks`, Next up's list. `selected` and `hovered` pick out a task's share.
#[component]
pub(crate) fn Profile(
    #[prop(into)] days: Signal<Vec<PacingDay>>,
    #[prop(into)] tasks: Signal<Vec<Task>>,
    #[prop(into)] selected: Signal<Option<i64>>,
    #[prop(into)] hovered: Signal<Option<i64>>,
) -> impl IntoView {
    let i18n = use_i18n();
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
    let drawing = move |frame: Frame| {
        let days = days.get();
        if days.is_empty() {
            return None;
        }
        let words = words();
        let drawing = lists.with(|(list, _)| draw(frame, &days, list, &words));
        Some(
            view! { <Svg drawing words picked=Callback::new(move |(ids, hover): (Vec<i64>, bool)| {
                let signal = if hover { hovered } else { selected };
                picked(ids, signal)()
            }) /> },
        )
    };
    let over_days = move || {
        days.with(|days| {
            days.iter()
                .filter(|day| day.free.is_some_and(|free| day.planned > free + 0.005))
                .count()
        })
    };
    let summary = move || {
        let count = over_days();
        if days.with(|days| days.first().is_some_and(|day| day.free.is_none())) {
            t!(i18n, profile.summary_calendar).into_any()
        } else if count == 0 {
            t!(i18n, profile.summary_fits).into_any()
        } else {
            t!(i18n, profile.summary, count = move || count).into_any()
        }
    };
    let selected_title = move || {
        let id = selected.get()?;
        tasks.with(|tasks| {
            tasks
                .iter()
                .find(|task| task.id == id)
                .map(|task| task.title.clone())
        })
    };
    let has_free = move || days.with(|days| days.first().is_some_and(|day| day.free.is_some()));
    view! {
        <section class="profile" aria-label=move || t_string!(i18n, profile.label)>
            <p id="profile-summary" class="sr-only">{summary}</p>
            {move || drawing(WIDE)}
            {move || drawing(COMPACT)}
        </section>
        <p class="profile-key">
            {move || selected_title().map(|title| view! {
                <span class="profile-key-selected"><i class="profile-key-chip"></i>{title}</span>
            })}
            <span class="profile-key-load"><i></i>{t!(i18n, profile.key_load)}</span>
            <Show when=has_free>
                <span class="profile-key-free"><i></i>{t!(i18n, profile.key_free)}</span>
                <span class="profile-key-over"><i></i>{t!(i18n, profile.key_over)}</span>
            </Show>
        </p>
    }
}

/// One drawing of the profile.
#[component]
fn Svg(drawing: Drawing, words: Words, picked: Callback<(Vec<i64>, bool), bool>) -> impl IntoView {
    let frame = drawing.frame;
    let hatch = if frame.compact {
        "profile-hatch-compact"
    } else {
        "profile-hatch-wide"
    };
    let hatch_url = format!("url(#{hatch})");
    let bands = drawing
        .bands
        .into_iter()
        .map(|band| {
            let id = band.task_id;
            view! {
                <polygon
                    class="profile-band"
                    class:is-selected=move || picked.run((vec![id], false))
                    class:is-preview=move || {
                        picked.run((vec![id], true)) && !picked.run((vec![id], false))
                    }
                    points=band.points
                />
            }
        })
        .collect_view();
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
            let label = marker.label.map(|(label_x, label_y, leftward, text)| {
                let is_selected = is_selected.clone();
                view! {
                    <text
                        class="profile-label"
                        class:is-selected=is_selected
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
                view! {
                    <circle
                        class="profile-pin"
                        class:is-yours=marker.yours
                        class:is-selected=is_selected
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
                <text class="profile-day" class:is-weekend=day.weekend x=x.clone() y=frame.base + 18.0>
                    {day.name}
                </text>
                {hours}
            }
        })
        .collect_view();
    view! {
        <svg
            class=if frame.compact { "is-compact" } else { "is-wide" }
            viewBox=format!("0 0 {} {}", frame.width, frame.height)
            role="img"
            aria-labelledby="profile-summary"
        >
            <defs>
                <pattern id=hatch width="6" height="6" patternUnits="userSpaceOnUse">
                    <path class="profile-hatch" d="M0 0l6 6M6 0l-6 6" />
                </pattern>
            </defs>
            {bands}
            {overs}
            {separators}
            {free}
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
