use eventually_api::{CheckIn, NewCheckIn, Task};
use jiff::civil::Date;
use leptos::ev::KeyboardEvent;
use leptos::html::{Button, Input};
use leptos::prelude::*;

use crate::api::{self, ApiResult};
use crate::effort::{self, CHECK_IN_PRESETS};
use crate::format;
use crate::i18n::{t, t_string, use_i18n};
use crate::state::{date_locale, use_app};
use crate::words;

/// Work to log: how long, and the day it was done.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Work {
    /// The minutes worked, or `None` for "didn't time it".
    pub(crate) minutes: Option<i64>,
    /// The day it was done; today when `None`.
    pub(crate) on: Option<Date>,
}

/// A check-in just logged, with the task as it is after it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Logged {
    pub(crate) check_in: CheckIn,
    pub(crate) task: Task,
}

/// Logs work on a task and fetches the task it changed (T5).
pub(crate) async fn log_work(task_id: i64, work: Work) -> ApiResult<Logged> {
    let new = NewCheckIn {
        duration: work.minutes.map(effort::hours),
        on: work.on,
    };
    let check_in = api::check_in(task_id, &new).await?;
    let task = api::task(task_id).await?;
    Ok(Logged { check_in, task })
}

/// What "Worked on it" opens: how long, as one tap, and on which day, today unless another is
/// picked. Styles: `style/components/check-in.css`.
#[component]
pub(crate) fn CheckInChooser(
    /// Called with the work to log. After closing, its day is left to the line it's in.
    on_log: Callback<Work>,
    on_cancel: Callback<()>,
    /// While the check-in is being sent.
    #[prop(into)]
    busy: Signal<bool>,
    /// Asked after completing the task, beside Undo, where it is optional: it leaves the focus
    /// alone, and answering is all there is to it.
    #[prop(optional)]
    after_closing: bool,
) -> impl IntoView {
    let i18n = use_i18n();
    let today = use_app().today();
    let first = NodeRef::<Button>::new();
    let invalid = RwSignal::new(false);
    let day = RwSignal::new(today);
    let on_log = Callback::new(move |minutes: Option<i64>| {
        let on = Some(day.get_untracked()).filter(|&day| day != today);
        on_log.run(Work { minutes, on });
    });

    // the first duration takes the focus, so the keyboard carries on from "Worked on it"
    Effect::new(move || {
        if let Some(button) = first.get()
            && !after_closing
        {
            let _ = button.focus();
        }
    });
    let escape = move |event: KeyboardEvent| {
        if event.key() == "Escape" {
            on_cancel.run(());
        }
    };

    view! {
        <div
            class="check-in"
            role="group"
            aria-label=move || t_string!(i18n, check_in.how_long_label)
            on:keydown=escape
        >
            <span class="check-in-question" aria-hidden="true">
                {if after_closing {
                    t!(i18n, closed_line.how_long).into_any()
                } else {
                    t!(i18n, check_in.how_long).into_any()
                }}
            </span>
            <Presets first on_log busy />
            <OtherHours on_log busy invalid />
            {(!after_closing)
                .then(|| {
                    view! {
                        <button
                            type="button"
                            class="action"
                            disabled=busy
                            on:click=move |_| on_log.run(None)
                        >
                            {t!(i18n, check_in.untimed)}
                        </button>
                        <button type="button" class="action is-quiet" on:click=move |_| on_cancel.run(())>
                            {t!(i18n, check_in.cancel)}
                        </button>
                        <DayRow
                            day
                            on_pick=Callback::new(move |picked| day.set(picked))
                            lead=t_string!(i18n, check_in.on)
                            label=t_string!(i18n, check_in.day_label)
                        />
                    }
                })}
            <Show when=move || invalid.get()>
                <span class="check-in-invalid" role="alert">{t!(i18n, check_in.invalid)}</span>
            </Show>
        </div>
    }
}

/// "Other…", then a field for the hours worked, logged with Enter or "Log it".
#[component]
fn OtherHours(
    on_log: Callback<Option<i64>>,
    #[prop(into)] busy: Signal<bool>,
    /// Whether what was written isn't a number of hours.
    invalid: RwSignal<bool>,
) -> impl IntoView {
    let i18n = use_i18n();
    let other_input = NodeRef::<Input>::new();
    let other = RwSignal::new(false);
    Effect::new(move || {
        if let Some(input) = other_input.get() {
            let _ = input.focus();
        }
    });
    let log_other = move || {
        let text = other_input
            .get_untracked()
            .map(|input| input.value())
            .unwrap_or_default();
        match effort::parse_duration(&text) {
            Some(minutes) => on_log.run(Some(minutes)),
            None => invalid.set(true),
        }
    };

    view! {
        <Show
            when=move || other.get()
            fallback=move || {
                view! {
                    <button type="button" class="action" on:click=move |_| other.set(true)>
                        {t!(i18n, check_in.other)}
                    </button>
                }
            }
        >
            <span class="check-in-other">
                <input
                    node_ref=other_input
                    inputmode="decimal"
                    aria-label=move || t_string!(i18n, check_in.hours_label)
                    aria-invalid=move || invalid.get().to_string()
                    placeholder="1.5"
                    on:input=move |_| invalid.set(false)
                    on:keydown=move |event: KeyboardEvent| {
                        if event.key() == "Enter" {
                            event.prevent_default();
                            log_other();
                        }
                    }
                />
                <span aria-hidden="true">{t!(i18n, task_page.hours_suffix)}</span>
                <button type="button" class="action" disabled=busy on:click=move |_| log_other()>
                    {t!(i18n, check_in.log_it)}
                </button>
            </span>
        </Show>
    }
}

/// The day something was done, as text tabs: Today, Yesterday, or another day picked in a date
/// field, none after today. With `earlier`, Today is offered only once another day is picked.
#[component]
pub(crate) fn DayRow(
    #[prop(into)] day: Signal<Date>,
    on_pick: Callback<Date>,
    /// What the row asks, in front of the days.
    lead: &'static str,
    /// The row's name for screen readers.
    label: &'static str,
    #[prop(optional)] earlier: bool,
    #[prop(into, optional)] busy: Signal<bool>,
) -> impl IntoView {
    let i18n = use_i18n();
    let today = use_app().today();
    let yesterday = today.yesterday().unwrap_or(today);
    let other = RwSignal::new(day.with_untracked(|&day| day != today && day != yesterday));
    let pressed = move |date: Date| move || (!other.get() && day.get() == date).to_string();
    let pick = move |date: Date| {
        other.set(false);
        if day.get_untracked() != date {
            on_pick.run(date);
        }
    };
    let offers_today = move || !earlier || other.get() || day.get() != today;

    view! {
        <span class="check-in-day filters" role="group" aria-label=label>
            <span class="filters-lead" aria-hidden="true">{lead}</span>
            <Show when=offers_today>
                <button
                    type="button"
                    class="filters-button"
                    aria-pressed=pressed(today)
                    disabled=busy
                    on:click=move |_| pick(today)
                >
                    {t!(i18n, day.today)}
                </button>
            </Show>
            <button
                type="button"
                class="filters-button"
                aria-pressed=pressed(yesterday)
                disabled=busy
                on:click=move |_| pick(yesterday)
            >
                {t!(i18n, day.yesterday)}
            </button>
            <button
                type="button"
                class="filters-button"
                aria-pressed=move || other.get().to_string()
                disabled=busy
                on:click=move |_| other.set(true)
            >
                {t!(i18n, day.other)}
            </button>
            <Show when=move || other.get()>
                <input
                    class="check-in-date"
                    type="date"
                    max=today.to_string()
                    aria-label=move || t_string!(i18n, day.date_label)
                    prop:value=move || day.get().to_string()
                    disabled=busy
                    on:change=move |event| {
                        if let Ok(date) = event_target_value(&event).parse::<Date>()
                            && date <= today
                            && date != day.get_untracked()
                        {
                            on_pick.run(date);
                        }
                    }
                />
            </Show>
        </span>
    }
}

/// The sentence saying which day something counts for, when it isn't today.
pub(crate) fn counts_for(day: Date) -> Option<AnyView> {
    let i18n = use_i18n();
    let today = use_app().today();
    if day == today {
        return None;
    }
    if today.yesterday().is_ok_and(|yesterday| yesterday == day) {
        return Some(t!(i18n, day.counts_yesterday, <b> = <b />).into_any());
    }
    let day = format::date(day, today, date_locale(i18n.get_locale_untracked()));
    Some(t!(i18n, day.counts_on, <b> = <b />, day).into_any())
}

/// The durations a check-in offers, as one tap each.
#[component]
fn Presets(
    first: NodeRef<Button>,
    on_log: Callback<Option<i64>>,
    #[prop(into)] busy: Signal<bool>,
) -> impl IntoView {
    let i18n = use_i18n();
    CHECK_IN_PRESETS
        .into_iter()
        .enumerate()
        .map(|(i, minutes)| {
            let label = words::amount(i18n, effort::exact(minutes));
            let node_ref = if i == 0 { first } else { NodeRef::new() };
            view! {
                <button
                    type="button"
                    class="action"
                    node_ref=node_ref
                    disabled=busy
                    on:click=move |_| on_log.run(Some(minutes))
                >
                    {label}
                </button>
            }
        })
        .collect_view()
}

/// The line after a check-in: what it did to the task, then Undo, which takes the focus.
#[component]
pub(crate) fn CheckInLogged(
    logged: Logged,
    on_undo: Callback<()>,
    /// Where to set the remaining effort, offered when the check-in used it up.
    #[prop(optional)]
    set_left_href: Option<String>,
) -> impl IntoView {
    let i18n = use_i18n();
    let undo = NodeRef::<Button>::new();
    Effect::new(move || {
        if let Some(button) = undo.get() {
            let _ = button.focus();
        }
    });

    let Logged { check_in, task } = logged;
    let used_up =
        check_in.duration.is_some() && task.remaining_effort.is_some_and(|left| left <= 0.0);
    let sentence = match (check_in.duration, task.remaining_effort) {
        (None, None) => t!(i18n, check_in.noted_unestimated, <b> = <b />).into_any(),
        (None, Some(left)) => {
            let left = words::rounded(i18n, left);
            t!(i18n, check_in.noted, <b> = <b />, left).into_any()
        }
        (Some(duration), None) => {
            let amount = words::exact(i18n, duration);
            let spent = words::exact(i18n, task.time_spent);
            t!(i18n, check_in.logged_unestimated, <b> = <b />, amount, spent).into_any()
        }
        (Some(duration), Some(_)) if used_up => {
            let amount = words::exact(i18n, duration);
            t!(i18n, check_in.logged_used_up, <b> = <b />, amount).into_any()
        }
        (Some(duration), Some(left)) => {
            let amount = words::exact(i18n, duration);
            let left = words::rounded(i18n, left);
            t!(i18n, check_in.logged, <b> = <b />, amount, left).into_any()
        }
    };
    let counts = counts_for(format::date_in(check_in.at, &use_app().time_zone()));
    let set_left = set_left_href.filter(|_| used_up).map(|href| {
        view! { <a class="action" href=href>{t!(i18n, check_in.set_left)}</a> }
    });

    view! {
        <p class="check-in-logged" role="status">
            <span>{sentence} {counts.map(|counts| view! { " " {counts} })}</span>
            {set_left}
            <button type="button" class="action" node_ref=undo on:click=move |_| on_undo.run(())>
                {t!(i18n, check_in.undo)}
            </button>
        </p>
    }
}
