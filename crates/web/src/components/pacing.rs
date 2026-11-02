//! Pacing in words (F4, F5): the marks on a task that needs attention, the sentences that say
//! why, Next up's "Needs attention" block, and the task page's pacing with its numbers. Words
//! only: the server sends the numbers (`eventually_api::Pacing`). Styles:
//! `style/components/pacing.css`.

use eventually_api::{Deadline, Pacing, PacingStatus, PacingWarning};
use jiff::civil::Date;
use leptos::prelude::*;
use leptos_i18n::I18nContext;

use crate::format;
use crate::i18n::{Locale, t, use_i18n};
use crate::state::{date_locale, use_app};
use crate::words::{self, DeadlineText};

/// Which mark a task gets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Mark {
    Tight,
    Over,
    Stalled,
}

impl Mark {
    /// The marks of a task paced this way: tight or over, and stalled.
    pub(crate) fn of(pacing: &Pacing) -> Vec<Self> {
        let mut marks = Vec::new();
        match pacing.status {
            Some(PacingStatus::Over) => marks.push(Self::Over),
            Some(PacingStatus::Tight) => marks.push(Self::Tight),
            _ => {}
        }
        if pacing.stalled {
            marks.push(Self::Stalled);
        }
        marks
    }
}

/// What a sentence about a task's pace says: the hours a day it needs, the free hours it has to
/// go with them, a day's or, for a task on a single day, all of them, and on how many days.
pub(crate) fn pace_figures(i18n: I18nContext<Locale>, pacing: &Pacing) -> (String, String, u32) {
    let count = pacing.work_days;
    let free = if count > 1 {
        pacing.free_per_day
    } else {
        pacing.free
    };
    (
        words::per_day(i18n, pacing.needed_per_day),
        free.map(|free| words::per_day(i18n, free))
            .unwrap_or_default(),
        count,
    )
}

/// A status mark: a small square and a word, the square hatched for over, half hatched for
/// tight and dashed for stalled, so they are told apart by form, not colour.
#[component]
pub(crate) fn PaceMark(mark: Mark) -> impl IntoView {
    let i18n = use_i18n();
    let (class, word) = match mark {
        Mark::Tight => ("pace-mark is-tight", t!(i18n, pacing.tight).into_any()),
        Mark::Over => ("pace-mark is-over", t!(i18n, pacing.over).into_any()),
        Mark::Stalled => ("pace-mark is-stalled", t!(i18n, pacing.stalled).into_any()),
    };
    view! { <span class=class>{word}</span> }
}

/// The marks of a task that needs attention, after its title.
#[component]
pub(crate) fn PaceMarks(pacing: Option<Pacing>) -> impl IntoView {
    pacing.map(|pacing| {
        Mark::of(&pacing)
            .into_iter()
            .map(|mark| view! { <PaceMark mark /> })
            .collect_view()
    })
}

/// What a selected task that needs attention says first: how many hours a day it needs against
/// the free time, and that nothing has been logged for a while. Nothing for a task on pace.
#[component]
pub(crate) fn PaceReason(pacing: Pacing) -> impl IntoView {
    let i18n = use_i18n();
    let (needed, free, count) = pace_figures(i18n, &pacing);
    // an overdue task's line already says so
    let pace = match pacing.status {
        Some(PacingStatus::Over) if pacing.days_left > 0 => Some(
            t!(i18n, pacing.over_line, <b> = <b />, needed, free, count = move || count).into_any(),
        ),
        Some(PacingStatus::Tight) => Some(
            t!(i18n, pacing.tight_line, <b> = <b />, needed, free, count = move || count)
                .into_any(),
        ),
        _ => None,
    };
    let idle = pacing.idle_days;
    let stalled = pacing
        .stalled
        .then(|| t!(i18n, pacing.stalled_line, <b> = <b />, count = move || idle));
    (pace.is_some() || stalled.is_some()).then(|| {
        view! { <p class="pace-reason">{pace}" "{stalled}</p> }
    })
}

/// Next up's "Needs attention": the tasks pacing nudges about, over first, then tight, then
/// stalled (F5). Quiet while there are none. `on_show` selects a task in the list.
#[component]
pub(crate) fn Attention(
    #[prop(into)] warnings: Signal<Vec<PacingWarning>>,
    on_show: Callback<i64>,
) -> impl IntoView {
    let i18n = use_i18n();
    // all tasks together is the line under the title
    let items = Memo::new(move |_| {
        warnings.with(|warnings| {
            warnings
                .iter()
                .filter(|warning| !matches!(warning, PacingWarning::Overall { .. }))
                .cloned()
                .collect::<Vec<_>>()
        })
    });
    let rows = move || {
        items
            .get()
            .into_iter()
            .map(|warning| {
                let (mark, task_id, text) = match warning {
                    PacingWarning::Task {
                        task_id,
                        title,
                        pacing,
                    } => {
                        let (needed, free, count) = pace_figures(i18n, &pacing);
                        let mark = if pacing.status == Some(PacingStatus::Over) {
                            Mark::Over
                        } else {
                            Mark::Tight
                        };
                        let text = t!(
                            i18n,
                            pacing.attention_pace,
                            <b> = <b />,
                            title,
                            needed,
                            free,
                            count = move || count
                        )
                        .into_any();
                        (mark, task_id, text)
                    }
                    PacingWarning::Stalled {
                        task_id,
                        title,
                        pacing,
                    } => {
                        let left = words::rounded(i18n, pacing.remaining);
                        let count = pacing.idle_days;
                        let text = t!(
                            i18n,
                            pacing.attention_stalled,
                            <b> = <b />,
                            title,
                            left,
                            count = move || count
                        )
                        .into_any();
                        (Mark::Stalled, task_id, text)
                    }
                    PacingWarning::Overall { .. } => unreachable!("left out above"),
                };
                view! {
                    <li class="attention-item">
                        <PaceMark mark />
                        <span>{text}</span>
                        <button type="button" class="action" on:click=move |_| on_show.run(task_id)>
                            {t!(i18n, pacing.show_it)}
                        </button>
                    </li>
                }
            })
            .collect_view()
    };
    let count = move || items.with(Vec::len);
    view! {
        <Show when=move || { count() > 0 }>
            <section class="attention" aria-labelledby="attention-heading">
                <h2 class="attention-head" id="attention-heading">
                    {t!(i18n, pacing.attention)}
                    <span>{count}</span>
                </h2>
                <ul class="attention-list">{rows}</ul>
            </section>
        </Show>
    }
}

/// A task's deadline as it appears next to it: the reader's own date where their safety margin
/// moves it, followed by the official deadline, quieter (M8): "Sun 15 Nov" with "official Sun 22
/// Nov" under it in a list's column, after a dot elsewhere.
#[component]
pub(crate) fn DueText(
    deadline: Deadline,
    due: Option<Date>,
    effective: Option<Date>,
) -> impl IntoView {
    let i18n = use_i18n();
    let today = use_app().today();
    let official = move || view! { <DeadlineText deadline today /> };
    let Some(effective) = effective.filter(|&effective| Some(effective) != due) else {
        return official().into_any();
    };
    let date = format::date(effective, today, date_locale(i18n.get_locale_untracked()));
    view! {
        <span class="due-yours">{date}</span>
        <span class="due-official">
            <span class="due-official-sep" aria-hidden="true">" · "</span>
            {t!(i18n, pacing.official, official)}
        </span>
    }
    .into_any()
}

/// The task page's pacing: how it stands in a sentence, then the math under it, from the due
/// date through the reader's own date to the share of their free time it needs (F4, F5).
#[component]
pub(crate) fn PacingSection(
    pacing: Option<Pacing>,
    /// The day the deadline counts as due.
    due: Option<Date>,
    /// The reader's own date for it (M8).
    effective_due: Option<Date>,
) -> impl IntoView {
    pacing_section(pacing, due, effective_due)
}

fn pacing_section(
    pacing: Option<Pacing>,
    due: Option<Date>,
    effective_due: Option<Date>,
) -> Option<AnyView> {
    let i18n = use_i18n();
    let app = use_app();
    let today = app.today();
    let locale = date_locale(i18n.get_locale_untracked());
    let pacing = pacing?;
    let date = move |date: Date| format::date(date, today, locale);
    let margin = match (due, effective_due) {
        (Some(due), Some(effective)) if effective != due => {
            let days = (due - effective).get_days();
            let to = date(effective);
            Some(view! {
                <Row label=move || t!(i18n, pacing.due).into_any()>{date(due)}</Row>
                <Row label=move || t!(i18n, pacing.margin_row, date = to.clone()).into_any()>
                    {t!(i18n, why.days, count = move || days)}
                </Row>
            })
        }
        _ => None,
    };
    let until = effective_due.map(date).unwrap_or_default();
    let figure = |hours: f64| format::tenths(hours, locale);
    let work_days = pacing.work_days;
    let planned_on = (work_days != pacing.days_left.max(1)).then(|| {
        view! {
            <Row label=move || t!(i18n, pacing.planned_on).into_any()>{work_days}</Row>
        }
    });
    let free_rows = pacing
        .free
        .zip(pacing.free_per_day)
        .map(|(free, free_per_day)| view! { <FreeRows pacing free free_per_day /> });
    let idle = pacing.idle_days;
    let marks = Mark::of(&pacing);
    let line = if marks.is_empty() {
        Some(t!(i18n, pacing.on_pace).into_any())
    } else {
        None
    };
    let limits = app
        .user
        .with_untracked(|user| user.as_ref().map(|user| user.pacing_limits));
    let foot = match (pacing.free, limits) {
        (None, _) => {
            t!(i18n, pacing.foot_calendar, <a> = <a href="/settings#free-time" />).into_any()
        }
        (Some(_), Some(limits)) => {
            let tight = limits.tight_percent;
            let days = limits.stalled_days;
            t!(i18n, pacing.foot_limits, <b> = <b />, percent = move || tight, days, <a> = <a href="/settings#pacing" />).into_any()
        }
        (Some(_), None) => ().into_any(),
    };
    Some(view! {
        <section class="pacing" aria-labelledby="pacing-heading">
            <div class="pacing-head">
                <h2 class="pacing-title" id="pacing-heading">{t!(i18n, pacing.title)}</h2>
                <span>{marks.into_iter().map(|mark| view! { <PaceMark mark /> }).collect_view()}</span>
            </div>
            <div class="pacing-line"><PaceReason pacing />{line}</div>
            <dl class="why-rows">
                {margin}
                <Row label=move || t!(i18n, why.left).into_any()>{words::exact(i18n, pacing.remaining)}</Row>
                <Row label=move || t!(i18n, why.days_until, date = until.clone()).into_any()>{pacing.days_left}</Row>
                {planned_on}
                <Row label=move || t!(i18n, pacing.needed_a_day).into_any()>
                    <span class="why-calc">{format!("{} ÷ {work_days}", figure(pacing.remaining))}</span>
                    {words::per_day(i18n, pacing.needed_per_day)}
                </Row>
                {free_rows}
                <Row label=move || t!(i18n, pacing.idle_row).into_any()>
                    {t!(i18n, why.days, count = move || idle)}
                </Row>
            </dl>
            <p class="pacing-foot">{foot}</p>
        </section>
    }
    .into_any())
}

/// The math's free time: what earlier deadlines take of it, if anything, what that leaves a day,
/// and the share of it the task needs (F8).
#[component]
fn FreeRows(pacing: Pacing, free: f64, free_per_day: f64) -> impl IntoView {
    let i18n = use_i18n();
    let locale = date_locale(i18n.get_locale_untracked());
    let figure = |hours: f64| format::tenths(hours, locale);
    let free_days = pacing.free_days;
    let taken = pacing.free_taken.filter(|&taken| taken > 0.0);
    let taken_rows = taken.map(|taken| {
        view! {
            <Row label=move || t!(i18n, pacing.free_row).into_any()>{words::tenths(i18n, taken + free)}</Row>
            <Row label=move || t!(i18n, pacing.taken_row).into_any()>{words::tenths(i18n, taken)}</Row>
        }
    });
    let share = if free > 0.0 {
        format!("{:.0} %", pacing.remaining / free * 100.0)
    } else {
        "—".to_owned()
    };
    view! {
        {taken_rows}
        <Row label=move || if taken.is_some() {
            t!(i18n, pacing.left_row).into_any()
        } else {
            t!(i18n, pacing.free_row).into_any()
        }>{words::tenths(i18n, free)}</Row>
        <Row label=move || t!(i18n, pacing.free_a_day).into_any()>
            <span class="why-calc">{format!("{} ÷ {free_days}", figure(free))}</span>
            {words::per_day(i18n, free_per_day)}
        </Row>
        <Row label=move || t!(i18n, pacing.share).into_any() result=true>
            <span class="why-calc">{format!("{} ÷ {}", figure(pacing.remaining), figure(free))}</span>
            {share}
        </Row>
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
