use eventually_api::{Deadline, SoftWindow};
use jiff::civil::Date;
use leptos::prelude::*;

use crate::deadline::{self, SoftChoice};
use crate::format;
use crate::i18n::{t, t_string, use_i18n};
use crate::state::date_locale;
use crate::words;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    None,
    Hard,
    Soft,
}

/// The soft deadline picked: one of the phrases, or a saved window none of them means today.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SoftPick {
    Choice(SoftChoice),
    Saved(SoftWindow, Date),
}

/// What the field's controls hold.
#[derive(Clone, Copy)]
struct Picker {
    kind: RwSignal<Kind>,
    /// The hard date, `YYYY-MM-DD`.
    hard_text: RwSignal<String>,
    /// The day for "on a day…", `YYYY-MM-DD`.
    day_text: RwSignal<String>,
    /// The first day of the month for "in a month…", `YYYY-MM-DD`.
    month_text: RwSignal<String>,
    soft: RwSignal<Option<SoftPick>>,
    /// A saved soft window none of the phrases means today, offered as one more choice.
    saved: Option<(SoftWindow, Date)>,
}

impl Picker {
    fn new(initial: Option<Deadline>, today: Date) -> Self {
        let mut day_text = String::new();
        let mut month_text = String::new();
        let (kind, hard_text, soft) = match initial {
            None => (Kind::None, String::new(), None),
            Some(Deadline::Hard { date }) => (Kind::Hard, date.to_string(), None),
            Some(Deadline::Soft { window, start }) => {
                let pick = match SoftChoice::matching(window, start, today) {
                    Some(choice) => {
                        match choice {
                            SoftChoice::OnDay => day_text = start.to_string(),
                            SoftChoice::InMonth => month_text = start.to_string(),
                            _ => {}
                        }
                        SoftPick::Choice(choice)
                    }
                    None => SoftPick::Saved(window, start),
                };
                (Kind::Soft, String::new(), Some(pick))
            }
        };
        let saved = match soft {
            Some(SoftPick::Saved(window, start)) => Some((window, start)),
            _ => None,
        };
        Self {
            kind: RwSignal::new(kind),
            hard_text: RwSignal::new(hard_text),
            day_text: RwSignal::new(day_text),
            month_text: RwSignal::new(month_text),
            soft: RwSignal::new(soft),
            saved,
        }
    }

    /// The deadline the controls describe, if they describe one.
    fn deadline(self, today: Date) -> Option<Deadline> {
        match self.kind.get() {
            Kind::None => None,
            Kind::Hard => self
                .hard_text
                .get()
                .parse::<Date>()
                .ok()
                .map(|date| Deadline::Hard { date }),
            Kind::Soft => match self.soft.get()? {
                SoftPick::Choice(choice) => choice
                    .resolve(
                        today,
                        self.day_text.get().parse().ok(),
                        self.month_text.get().parse().ok(),
                    )
                    .map(|(window, start)| Deadline::Soft { window, start }),
                SoftPick::Saved(window, start) => Some(Deadline::Soft { window, start }),
            },
        }
    }
}

/// No deadline, a hard date, or a soft one picked from the phrases quick-add understands (T9).
/// Styles: `style/components/form.css`.
#[component]
pub(crate) fn DeadlineField(
    /// The deadline the field starts with and writes back.
    deadline: RwSignal<Option<Deadline>>,
    today: Date,
) -> impl IntoView {
    let i18n = use_i18n();
    let picker = Picker::new(deadline.get_untracked(), today);
    let Picker {
        kind,
        hard_text,
        soft,
        ..
    } = picker;
    Effect::new(move || {
        let new = picker.deadline(today);
        if deadline.get_untracked() != new {
            deadline.set(new);
        }
    });

    let set_kind = move |new: Kind| {
        move |_| {
            kind.set(new);
            // a soft deadline starts as this week, so switching to it means something already
            if new == Kind::Soft && soft.get_untracked().is_none() {
                soft.set(Some(SoftPick::Choice(SoftChoice::ThisWeek)));
            }
        }
    };
    let kind_option = move |value: Kind, label: &'static str, soft_style: bool| {
        view! {
            <label class="form-option" class:is-soft=soft_style>
                <input
                    type="radio"
                    name="deadline-kind"
                    prop:checked=move || kind.get() == value
                    on:change=set_kind(value)
                />
                {label}
            </label>
        }
    };

    view! {
        <fieldset class="form-field form-options">
            <legend class="form-label">{t!(i18n, task_page.deadline_label)}</legend>
            <div class="form-options-row">
                {kind_option(Kind::None, t_string!(i18n, task_page.deadline_none), false)}
                {kind_option(Kind::Hard, t_string!(i18n, task_page.deadline_hard), false)}
                {kind_option(Kind::Soft, t_string!(i18n, task_page.deadline_soft), true)}
            </div>
            <Show when=move || kind.get() == Kind::Hard>
                <div class="form-reveal">
                    <input
                        class="form-input"
                        type="date"
                        aria-label=move || t_string!(i18n, task_page.deadline_date_label)
                        bind:value=hard_text
                    />
                    <span class="form-hint">{t!(i18n, task_page.deadline_hard_hint)}</span>
                </div>
            </Show>
            <SoftPicker picker deadline today />
        </fieldset>
    }
}

/// The soft deadlines to pick from, and what the one picked means.
#[component]
fn SoftPicker(picker: Picker, deadline: RwSignal<Option<Deadline>>, today: Date) -> impl IntoView {
    let i18n = use_i18n();
    let locale = date_locale(i18n.get_locale_untracked());
    let Picker {
        kind,
        day_text,
        month_text,
        soft,
        saved,
        ..
    } = picker;
    let months = {
        let mut months = deadline::later_months(today);
        // a month saved further out than the list goes
        if let Ok(saved) = month_text.get_untracked().parse::<Date>()
            && !months.contains(&saved)
        {
            months.push(saved);
            months.sort_unstable();
        }
        months
    };
    let first_month = months[0];

    let soft_option = move |pick: SoftPick, label: String| {
        view! {
            <label class="form-option is-soft">
                <input
                    type="radio"
                    name="deadline-soft"
                    prop:checked=move || soft.get() == Some(pick)
                    on:change=move |_| {
                        // "in a month…" means the first month it offers until another is picked
                        if pick == SoftPick::Choice(SoftChoice::InMonth)
                            && month_text.get_untracked().is_empty()
                        {
                            month_text.set(first_month.to_string());
                        }
                        soft.set(Some(pick));
                    }
                />
                {label}
            </label>
        }
    };
    let month_options = move || {
        months
            .iter()
            .map(|&month| {
                let value = month.to_string();
                let selected = {
                    let value = value.clone();
                    move || month_text.get() == value
                };
                view! {
                    <option value=value selected=selected>
                        {format::month(month, today, locale)}
                    </option>
                }
            })
            .collect_view()
    };
    let soft_options = SoftChoice::ALL
        .into_iter()
        .map(|choice| {
            soft_option(
                SoftPick::Choice(choice),
                words::soft_choice(i18n, choice).to_owned(),
            )
        })
        .collect_view();
    let saved_option = saved.map(|(window, start)| {
        soft_option(
            SoftPick::Saved(window, start),
            words::soft(i18n, window, start, today),
        )
    });

    // what the soft deadline picked means: its days, and the day it counts as due
    let resolved = move || {
        let Some(Deadline::Soft { window, start }) = deadline.get() else {
            return t!(i18n, task_page.soft_pick).into_any();
        };
        let phrase = words::soft(i18n, window, start, today);
        let first = format::date(start, today, locale);
        if window == SoftWindow::Day {
            return t!(i18n, task_page.soft_resolved_day, <i> = <i />, phrase, first).into_any();
        }
        let last = format::date(deadline::end(window, start), today, locale);
        t!(i18n, task_page.soft_resolved, <i> = <i />, phrase, first, last).into_any()
    };

    view! {
        <div class="form-reveal" hidden=move || kind.get() != Kind::Soft>
            <div
                class="form-options-row"
                role="radiogroup"
                aria-label=move || t_string!(i18n, task_page.soft_label)
            >
                {soft_options}
                {saved_option}
            </div>
            <Show when=move || soft.get() == Some(SoftPick::Choice(SoftChoice::OnDay))>
                <input
                    class="form-input"
                    type="date"
                    aria-label=move || t_string!(i18n, task_page.soft_day_label)
                    bind:value=day_text
                />
            </Show>
            <Show when=move || soft.get() == Some(SoftPick::Choice(SoftChoice::InMonth))>
                <select
                    class="form-input form-month"
                    aria-label=move || t_string!(i18n, task_page.soft_month_label)
                    on:change=move |event| month_text.set(event_target_value(&event))
                >
                    {month_options.clone()}
                </select>
            </Show>
            <span class="form-resolved">{resolved}</span>
        </div>
    }
}
