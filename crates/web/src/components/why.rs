//! Why a task is where it is in a ranked list (P6): one sentence in the selected task's note,
//! and the math under it, every number the place came from. Words only: the server sends the
//! numbers (`eventually_api::Why`). Styles: `style/components/why.css`.

use eventually_api::{Deadline, Task, Urgency, Why};
use jiff::civil::Date;
use leptos::prelude::*;

use crate::api;
use crate::format;
use crate::i18n::{t, use_i18n};
use crate::state::{category_name, date_locale, use_app};
use crate::words::{self, DeadlineText};

/// A number in the math, such as "36.5" or "0.82", with no more decimals than it needs.
fn figure(value: f64, decimals: usize) -> String {
    let text = format!("{value:.decimals$}");
    if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').to_owned()
    } else {
        text
    }
}

/// "before Fri 30 Oct", or "before *next week* ends"; or, where the reader's safety margin moves
/// the deadline to `effective`, "before Sun 25 Oct, your own date".
fn before(deadline: Deadline, effective: Option<Date>, today: Date) -> AnyView {
    let i18n = use_i18n();
    let due = match deadline {
        Deadline::Hard { date } => date,
        Deadline::Soft { window, start } => crate::deadline::end(window, start),
    };
    if let Some(effective) = effective.filter(|&effective| effective != due) {
        let date = format::date(effective, today, date_locale(i18n.get_locale_untracked()));
        return t!(i18n, why.before_yours, date).into_any();
    }
    match deadline {
        Deadline::Hard { date } => {
            let date = format::date(date, today, date_locale(i18n.get_locale_untracked()));
            t!(i18n, why.before_hard, date).into_any()
        }
        Deadline::Soft { window, start } => {
            let phrase = words::soft(i18n, window, start, today);
            t!(i18n, why.before_soft, <i> = <i />, phrase).into_any()
        }
    }
}

fn category_of(category_id: i64) -> String {
    use_app()
        .category(category_id)
        .map(|category| category_name(&category))
        .unwrap_or_default()
}

/// The one sentence a selected task in a ranked list says about why it's there: from its `why`,
/// its `deadline` and its category. `tied_with` are the titles of the tasks it is tied with in its
/// category's order.
#[component]
pub(crate) fn WhyLine(
    why: Option<Why>,
    deadline: Option<Deadline>,
    /// The reader's own date for `deadline`, after their safety margin (M8).
    #[prop(default = None)]
    effective: Option<Date>,
    category_id: i64,
    #[prop(optional)] tied_with: Vec<String>,
    /// For a sub-task that follows its parent: the parent's title, whose sub-tasks it is ordered
    /// among.
    #[prop(default = None)]
    parent: Option<String>,
    /// For a task ranked by one of its sub-tasks' deadlines: that sub-task's title. `deadline` is
    /// then the sub-task's.
    #[prop(default = None)]
    ranked_by: Option<String>,
    /// The free hours earlier deadlines leave for the task (F8), when they count for `why`.
    #[prop(default = None)]
    free_left: Option<f64>,
) -> impl IntoView {
    let i18n = use_i18n();
    let app = use_app();
    let today = app.today();
    let category = category_of(category_id);
    let free_left = free_left.filter(|_| ranked_by.is_none());
    let line = match (why, deadline) {
        (Some(Why::Deadline { urgency, .. }), Some(deadline)) => match urgency {
            Urgency::Overdue { days: count } => match deadline {
                Deadline::Hard { .. } => {
                    t!(i18n, why.overdue_hard, count = move || count, <b> = <b />).into_any()
                }
                Deadline::Soft { .. } => {
                    let deadline = move || view! { <DeadlineText deadline today /> };
                    t!(i18n, why.overdue_soft, count = move || count, deadline).into_any()
                }
            },
            Urgency::NoFreeTime { remaining, .. } => {
                let left = words::exact(i18n, remaining);
                let before = move || before(deadline, effective, today);
                t!(i18n, why.no_free_time, <b> = <b />, left, before).into_any()
            }
            Urgency::Pressure {
                remaining,
                free: Some(free),
                pressure,
                ..
            } => {
                // earlier deadlines may leave less of it than the ranking counts
                let (free, pressure) = match free_left {
                    Some(left) if left < free && remaining >= left => (left, 1.0),
                    Some(left) if left < free => (left, remaining / left),
                    _ => (free, pressure),
                };
                let left = words::exact(i18n, remaining);
                let free = words::exact(i18n, free);
                let before = move || before(deadline, effective, today);
                if pressure >= 1.0 {
                    t!(i18n, why.over, <b> = <b />, left, free, before).into_any()
                } else if pressure < 0.05 {
                    t!(i18n, why.roomy, <b> = <b />, left, free, before).into_any()
                } else {
                    t!(i18n, why.fits, <b> = <b />, left, free, before).into_any()
                }
            }
            Urgency::Pressure {
                pressure,
                days_left,
                ..
            } => {
                let hours = words::exact(i18n, pressure);
                t!(i18n, why.per_day, <b> = <b />, hours, count = move || days_left).into_any()
            }
            Urgency::Unestimated { .. } => t!(i18n, why.unestimated, <b> = <b />).into_any(),
        },
        (Some(Why::Ordered { rank, .. }), _) if let Some(parent) = parent => {
            t!(i18n, why.ordered_sub, <b> = <b />, rank, parent).into_any()
        }
        (Some(Why::Ordered { rank, .. }), _) if tied_with.is_empty() => {
            t!(i18n, why.ordered, <b> = <b />, rank, category).into_any()
        }
        (Some(Why::Ordered { rank, .. }), _) => {
            let names = move || words::names(i18n, &tied_with);
            t!(i18n, why.ordered_tied, <b> = <b />, rank, category, names).into_any()
        }
        (Some(Why::Unranked { since, .. }), _) => {
            let locale = date_locale(i18n.get_locale_untracked());
            let date = format::date(format::date_in(since, &app.time_zone()), today, locale);
            match parent {
                Some(parent) => t!(i18n, why.unranked_sub, parent, date).into_any(),
                None => t!(i18n, why.unranked, category, date).into_any(),
            }
        }
        _ => ().into_any(),
    };
    let by = ranked_by.map(|title| view! { {t!(i18n, why.by_sub_task, <b> = <b />, title)} " " });
    view! { <p class="task-list-note-text task-list-why">{by}{line}</p> }
}

/// The math under a ranked task: the numbers its place came from, then where that puts it among
/// `above` and `below`, the tasks ranked next to it.
#[component]
pub(crate) fn WhyMath(
    task: Task,
    above: Option<Task>,
    below: Option<Task>,
    /// Tied with another task in its category's order.
    #[prop(optional)]
    tied: bool,
) -> impl IntoView {
    let i18n = use_i18n();
    let id = format!("why-{}", task.id);
    // the ranking counts all of the free time, and the line above it what's left of it (F8)
    let earlier = match (&task.why, task.pacing) {
        (
            Some(Why::Deadline {
                urgency: Urgency::Pressure { free: Some(_), .. },
                sub_task_id: None,
                ..
            }),
            Some(pacing),
        ) => pacing.free_taken.filter(|&taken| taken > 0.0).map(|taken| {
            let taken = words::exact(i18n, taken);
            view! { <p class="why-places">{t!(i18n, why.earlier_taken, <b> = <b />, taken)}</p> }
        }),
        _ => None,
    };
    let (rows, places) = match task.why {
        Some(Why::Deadline { .. }) => (
            view! { <DeadlineRows task=task.clone() /> }.into_any(),
            view! { <DeadlinePlaces task above below /> }.into_any(),
        ),
        Some(Why::Ordered { rank, unblocks }) => {
            let category = category_of(task.category_id);
            let place = if tied {
                t!(i18n, why.place_tied, rank).into_any()
            } else {
                rank.into_any()
            };
            (
                view! {
                    <Row label=move || t!(i18n, why.place_in_order, category = category.clone()).into_any()>{place}</Row>
                    <Row label=move || t!(i18n, why.unblocks).into_any()>{unblocks}</Row>
                }
                .into_any(),
                view! { <p class="why-places">{t!(i18n, why.order_rule)}</p> }.into_any(),
            )
        }
        Some(Why::Unranked { since, unblocks }) => {
            let app = use_app();
            let category = category_of(task.category_id);
            let today = app.today();
            let date = format::date(
                format::date_in(since, &app.time_zone()),
                today,
                date_locale(i18n.get_locale_untracked()),
            );
            let href = Signal::stored(format!("/categories/{}", task.category_id));
            let label = {
                let category = category.clone();
                move || t!(i18n, why.unranked_since, category = category.clone()).into_any()
            };
            (
                view! {
                    <Row label>{date}</Row>
                    <Row label=move || t!(i18n, why.unblocks).into_any()>{unblocks}</Row>
                }
                .into_any(),
                view! {
                    <p class="why-places">
                        {t!(i18n, why.unranked_rule, <a> = <a href=href />, category)}
                    </p>
                }
                .into_any(),
            )
        }
        None => (().into_any(), ().into_any()),
    };
    view! {
        <div class="why" id=id>
            <p class="why-title">{t!(i18n, why.title)}</p>
            <dl class="why-rows">{rows}</dl>
            {earlier}
            {places}
        </div>
    }
}

/// One line of the math: what the number is, and the number.
#[component]
fn Row(
    #[prop(into)] label: ViewFnOnce,
    #[prop(optional)] result: bool,
    children: Children,
) -> impl IntoView {
    view! {
        <div class="why-row" class:is-result=result>
            <dt>{label.run()}</dt>
            <dd>{children()}</dd>
        </div>
    }
}

/// The numbers of a task with a deadline: what's left, the time to do it in, and the weights.
#[component]
fn DeadlineRows(task: Task) -> impl IntoView {
    let i18n = use_i18n();
    let today = use_app().today();
    let locale = date_locale(i18n.get_locale_untracked());
    let weights = LocalResource::new(api::ranking_weights);
    let Some(Why::Deadline {
        urgency,
        hard,
        unblocks,
        score,
        ..
    }) = task.why
    else {
        return ().into_any();
    };
    // the days and free time count to the reader's own date (M2)
    let due = task
        .effective_due
        .or(task.due)
        .map(|due| format::date(due, today, locale))
        .unwrap_or_default();
    let margin = match (task.due, task.effective_due) {
        (Some(real), Some(effective)) if effective != real => {
            let days = (real - effective).get_days();
            let to = format::date(effective, today, locale);
            Some(view! {
                <Row label=move || t!(i18n, why.due).into_any()>{format::date(real, today, locale)}</Row>
                <Row label=move || t!(i18n, pacing.margin_row, date = to.clone()).into_any()>
                    {t!(i18n, why.days, count = move || days)}
                </Row>
            })
        }
        _ => None,
    };
    let left = move |remaining: f64| words::exact(i18n, remaining);
    let weight = move || {
        let hard_weight = weights
            .get()
            .and_then(Result::ok)
            .map_or(1.5, |weights| weights.hard_deadline);
        let weight = figure(if hard { hard_weight } else { 1.0 }, 2);
        t!(i18n, why.times, weight)
    };
    let weight_label = move || {
        if hard {
            t!(i18n, why.hard_weight).into_any()
        } else {
            t!(i18n, why.soft_weight).into_any()
        }
    };
    let score_rows = move || {
        view! {
            <Row label=weight_label>{weight}</Row>
            <Row label=move || t!(i18n, why.unblocks).into_any()>{unblocks}</Row>
            <Row label=move || t!(i18n, why.score).into_any() result=true>{figure(score, 2)}</Row>
        }
    };
    let rows = match urgency {
        Urgency::Overdue { days: count } => {
            let deadline = task.deadline;
            view! {
                <Row label=move || t!(i18n, why.due).into_any()>
                    {deadline.map(|deadline| view! { <DeadlineText deadline today /> })}
                </Row>
                <Row label=move || t!(i18n, why.overdue_by).into_any() result=true>
                    {t!(i18n, why.days, count = move || count)}
                </Row>
            }
            .into_any()
        }
        Urgency::Unestimated { days_left } => view! {
            <Row label=move || t!(i18n, why.left).into_any()>{t!(i18n, why.no_estimate)}</Row>
            <Row label=move || t!(i18n, why.days_until, date = due.clone()).into_any()>{days_left}</Row>
        }
        .into_any(),
        Urgency::NoFreeTime { remaining, days_left } => view! {
            <Row label=move || t!(i18n, why.left).into_any()>{left(remaining)}</Row>
            <Row label=move || {
                let date = due.clone();
                t!(i18n, why.free_until, date, count = move || days_left).into_any()
            }>{words::exact(i18n, 0.0)}</Row>
        }
        .into_any(),
        Urgency::Pressure { remaining, days_left, free: Some(free), pressure } => view! {
            <Row label=move || t!(i18n, why.left).into_any()>{left(remaining)}</Row>
            <Row label=move || {
                let date = due.clone();
                t!(i18n, why.free_until, date, count = move || days_left).into_any()
            }>{words::exact(i18n, free)}</Row>
            <Row label=move || t!(i18n, why.pressure).into_any()>
                <span class="why-calc">{format!("{} ÷ {}", figure(remaining, 2), figure(free, 2))}</span>
                {figure(pressure, 2)}
            </Row>
            {score_rows}
        }
        .into_any(),
        Urgency::Pressure { remaining, days_left, pressure, .. } => view! {
            <Row label=move || t!(i18n, why.left).into_any()>{left(remaining)}</Row>
            <Row label=move || t!(i18n, why.days_until, date = due.clone()).into_any()>{days_left}</Row>
            <Row label=move || t!(i18n, why.per_day_row).into_any()>
                <span class="why-calc">{format!("{} ÷ {days_left}", figure(remaining, 2))}</span>
                {figure(pressure, 2)}
            </Row>
            {score_rows}
        }
        .into_any(),
    };
    view! { {margin}{rows} }.into_any()
}

/// Where a task with a deadline stands: the rule for its kind of urgency, the tasks next to it,
/// and where the weights come from.
#[component]
fn DeadlinePlaces(task: Task, above: Option<Task>, below: Option<Task>) -> impl IntoView {
    let i18n = use_i18n();
    let Some(Why::Deadline { urgency, .. }) = task.why else {
        return ().into_any();
    };
    let rule = match urgency {
        Urgency::Overdue { .. } => Some(t!(i18n, why.rule_overdue).into_any()),
        Urgency::NoFreeTime { .. } => Some(t!(i18n, why.rule_no_free_time).into_any()),
        Urgency::Unestimated { .. } => Some(t!(i18n, why.rule_unestimated).into_any()),
        Urgency::Pressure { .. } => None,
    };
    let named = move |task: Task| {
        move || {
            let title = task.title.clone();
            match task.why {
                Some(Why::Deadline {
                    urgency: Urgency::Pressure { .. },
                    score,
                    ..
                }) => {
                    let score = figure(score, 2);
                    t!(i18n, why.with_score, <b> = <b />, title, score).into_any()
                }
                _ => t!(i18n, why.named, <b> = <b />, title).into_any(),
            }
        }
    };
    let around = match (above, below) {
        (None, None) => t!(i18n, why.only).into_any(),
        (None, Some(below)) => {
            let below = named(below);
            t!(i18n, why.first, below).into_any()
        }
        (Some(above), None) => {
            let above = named(above);
            t!(i18n, why.last, above).into_any()
        }
        (Some(above), Some(below)) => {
            let (above, below) = (named(above), named(below));
            t!(i18n, why.between, above, below).into_any()
        }
    };
    let calendar = matches!(urgency, Urgency::Pressure { free: None, .. });
    let foot = if calendar {
        t!(i18n, why.calendar, <a> = <a href="/settings" />).into_any()
    } else {
        t!(i18n, why.weights).into_any()
    };
    view! {
        <p class="why-places">{rule}" "{around}</p>
        <p class="why-foot">{foot}</p>
    }
    .into_any()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn figures_drop_the_zeros_they_dont_need() {
        assert_eq!(figure(36.5, 2), "36.5");
        assert_eq!(figure(0.8219, 2), "0.82");
        assert_eq!(figure(2.0, 2), "2");
        assert_eq!(figure(1.5, 0), "2");
    }
}
