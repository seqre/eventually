use eventually_api::{
    NewRecurrence, Nth, RecurrenceUnit, Schedule, ScheduleDates, SchedulePreview, Weekday,
};
use jiff::civil::Date;
use leptos::prelude::*;

use crate::api::{self, ApiError};
use crate::components::{Icon, IconName};
use crate::format;
use crate::i18n::{t, t_string, use_i18n};
use crate::recurrence::{self, NTHS, WEEKDAYS};
use crate::state::date_locale;
use crate::words;

/// How a task repeats, as the field's first row of choices.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    None,
    Days,
    Weeks,
    Months,
    Years,
    After,
}

/// What a monthly schedule lands on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MonthBy {
    Date,
    Weekday,
}

/// What the field's controls hold. The numbers are the boxes' text, so one that can't be read
/// can say so.
#[derive(Clone, Copy)]
struct Picker {
    kind: RwSignal<Kind>,
    every: RwSignal<String>,
    on: RwSignal<Vec<Weekday>>,
    by: RwSignal<MonthBy>,
    day: RwSignal<String>,
    nth: RwSignal<Nth>,
    weekday: RwSignal<Weekday>,
    month: RwSignal<u8>,
    count: RwSignal<String>,
    unit: RwSignal<RecurrenceUnit>,
    keep: RwSignal<bool>,
}

impl Picker {
    /// The controls for `initial`, and for the rest of the kinds, the day `today` is: its weekday,
    /// its day of the month and its place among the month's weekdays.
    fn new(initial: Option<&NewRecurrence>, today: Date) -> Self {
        let weekday = recurrence::weekday_of(today);
        let nth = match (today.day() - 1) / 7 {
            _ if today.day() + 7 > today.days_in_month() => Nth::Last,
            0 => Nth::First,
            1 => Nth::Second,
            2 => Nth::Third,
            _ => Nth::Fourth,
        };
        let picker = Self {
            kind: RwSignal::new(Kind::None),
            every: RwSignal::new("1".to_owned()),
            on: RwSignal::new(vec![weekday]),
            by: RwSignal::new(MonthBy::Date),
            day: RwSignal::new(today.day().to_string()),
            nth: RwSignal::new(nth),
            weekday: RwSignal::new(weekday),
            month: RwSignal::new(u8::try_from(today.month()).unwrap_or(1)),
            count: RwSignal::new("1".to_owned()),
            unit: RwSignal::new(RecurrenceUnit::Weeks),
            keep: RwSignal::new(initial.is_some_and(|r| r.keep_assignee)),
        };
        let Some(initial) = initial else {
            return picker;
        };
        let every = |n: u32| picker.every.set(n.to_string());
        match &initial.schedule {
            &Schedule::Days { every: n } => {
                picker.kind.set(Kind::Days);
                every(n);
            }
            Schedule::Weeks { every: n, on } => {
                picker.kind.set(Kind::Weeks);
                every(*n);
                picker.on.set(on.clone());
            }
            &Schedule::MonthDay { every: n, day } => {
                picker.kind.set(Kind::Months);
                every(n);
                picker.day.set(day.to_string());
            }
            &Schedule::MonthWeekday {
                every: n,
                nth,
                weekday,
            } => {
                picker.kind.set(Kind::Months);
                every(n);
                picker.by.set(MonthBy::Weekday);
                picker.nth.set(nth);
                picker.weekday.set(weekday);
            }
            &Schedule::Years {
                every: n,
                month,
                day,
            } => {
                picker.kind.set(Kind::Years);
                every(n);
                picker.month.set(month);
                picker.day.set(day.to_string());
            }
            &Schedule::After { count, unit } => {
                picker.kind.set(Kind::After);
                picker.count.set(count.to_string());
                picker.unit.set(unit);
            }
        }
        picker
    }

    /// The schedule the controls describe: `Ok(None)` for a task that doesn't repeat, `Err` while
    /// a box can't be read.
    fn schedule(self) -> Result<Option<Schedule>, ()> {
        let number = |text: &str, max: u32| {
            text.trim()
                .parse::<u32>()
                .ok()
                .filter(|n| (1..=max).contains(n))
                .ok_or(())
        };
        let every = || number(&self.every.get(), 999);
        let day = || number(&self.day.get(), 31).map(|day| u8::try_from(day).unwrap_or(1));
        Ok(Some(match self.kind.get() {
            Kind::None => return Ok(None),
            Kind::Days => Schedule::Days { every: every()? },
            Kind::Weeks => {
                let mut on = self.on.get();
                on.sort_by_key(|&day| recurrence::index(day));
                Schedule::Weeks {
                    every: every()?,
                    on,
                }
            }
            Kind::Months => match self.by.get() {
                MonthBy::Date => Schedule::MonthDay {
                    every: every()?,
                    day: day()?,
                },
                MonthBy::Weekday => Schedule::MonthWeekday {
                    every: every()?,
                    nth: self.nth.get(),
                    weekday: self.weekday.get(),
                },
            },
            Kind::Years => {
                let month = self.month.get();
                let day = day()?;
                // the 29th of February is fine: in other years it's the 28th
                recurrence::day_of_year(month, day).ok_or(())?;
                Schedule::Years {
                    every: every()?,
                    month,
                    day,
                }
            }
            Kind::After => Schedule::After {
                count: number(&self.count.get(), 999)?,
                unit: self.unit.get(),
            },
        }))
    }
}

/// Whether and how the task repeats (T12, T15): a kind, then the controls for it, the days its
/// occurrences land on from the server, and in a shared category whether the next one stays with
/// the same person. Styles: `style/components/repeats.css`.
#[component]
pub(crate) fn RepeatsField(
    /// How the task recurs, written back while the controls describe a schedule.
    value: RwSignal<Option<NewRecurrence>>,
    /// Set while a box can't be read, so the form isn't sent.
    problem: RwSignal<bool>,
    /// The day of the task's current occurrence, for a task that already recurs.
    occurrence: Option<Date>,
    /// The start date in the form, which is the first occurrence's day.
    #[prop(into)]
    start: Signal<Option<Date>>,
    /// The day the deadline in the form is due, which can move the first occurrence earlier.
    #[prop(into)]
    due: Signal<Option<Date>>,
    /// The category's name while it is shared: the next occurrence can stay with its assignee.
    #[prop(into)]
    shared: Signal<Option<String>>,
    today: Date,
) -> impl IntoView {
    let i18n = use_i18n();
    let picker = Picker::new(value.get_untracked().as_ref(), today);
    let schedule = Memo::new(move |_| picker.schedule());
    Effect::new(move || {
        let Ok(schedule) = schedule.get() else {
            problem.set(true);
            return;
        };
        problem.set(false);
        let new = schedule.map(|schedule| NewRecurrence {
            schedule,
            keep_assignee: picker.keep.get(),
        });
        if value.get_untracked() != new {
            value.set(new);
        }
    });

    let kind_option = move |kind: Kind, label: &'static str| {
        view! {
            <label class="form-option">
                <input
                    type="radio"
                    name="repeats-kind"
                    prop:checked=move || picker.kind.get() == kind
                    on:change=move |_| picker.kind.set(kind)
                />
                {label}
            </label>
        }
    };

    view! {
        <fieldset class="form-field form-options repeats" class:is-problem=move || problem.get()>
            <legend class="form-label">{t!(i18n, repeats.label)}</legend>
            <div class="form-options-row">
                {kind_option(Kind::None, t_string!(i18n, repeats.none))}
                {kind_option(Kind::Days, t_string!(i18n, repeats.daily))}
                {kind_option(Kind::Weeks, t_string!(i18n, repeats.weekly))}
                {kind_option(Kind::Months, t_string!(i18n, repeats.monthly))}
                {kind_option(Kind::Years, t_string!(i18n, repeats.yearly))}
                {kind_option(Kind::After, t_string!(i18n, repeats.after))}
            </div>
            <Show when=move || picker.kind.get() != Kind::None>
                <div class="form-reveal">
                    <Controls picker />
                    <Dates schedule occurrence start due today />
                    {move || {
                        shared
                            .get()
                            .map(|category| {
                                view! {
                                    <label class="form-choice repeats-keep">
                                        <input type="checkbox" bind:checked=picker.keep />
                                        {t!(i18n, repeats.keep)}
                                    </label>
                                    <span class="form-hint">{t!(i18n, repeats.keep_hint, category)}</span>
                                }
                            })
                    }}
                </div>
            </Show>
        </fieldset>
    }
}

/// The controls of the kind picked, as a sentence with boxes and choices in it.
#[component]
fn Controls(picker: Picker) -> impl IntoView {
    let i18n = use_i18n();
    let locale = date_locale(i18n.get_locale_untracked());
    let count =
        move |text: RwSignal<String>| text.with(|text| text.trim().parse::<u32>().unwrap_or(2));
    let every = move || {
        let n = count(picker.every);
        let unit = match picker.kind.get() {
            Kind::Days => t_string!(i18n, repeats.days, count = n),
            Kind::Weeks => t_string!(i18n, repeats.weeks, count = n),
            Kind::Months => t_string!(i18n, repeats.months, count = n),
            _ => t_string!(i18n, repeats.years, count = n),
        };
        view! {
            {t!(i18n, repeats.every)}
            <NumberText
                text=picker.every
                max=999
                label=Signal::derive(move || t_string!(i18n, repeats.every_label).to_owned())
            />
            {unit}
        }
    };

    let weekdays = move || {
        WEEKDAYS
            .into_iter()
            .map(|day| {
                let toggle = move |_| {
                    picker.on.update(|on| {
                        if on.contains(&day) {
                            // at least one day stays chosen
                            if on.len() > 1 {
                                on.retain(|&d| d != day);
                            }
                        } else {
                            on.push(day);
                        }
                    });
                };
                view! {
                    <label class="form-option">
                        <input
                            type="checkbox"
                            prop:checked=move || picker.on.with(|on| on.contains(&day))
                            on:change=toggle
                        />
                        {words::weekday(i18n, day, false)}
                    </label>
                }
            })
            .collect_view()
    };
    let by_option = move |by: MonthBy, label: &'static str| {
        view! {
            <label class="form-option">
                <input
                    type="radio"
                    name="repeats-by"
                    prop:checked=move || picker.by.get() == by
                    on:change=move |_| picker.by.set(by)
                />
                {label}
            </label>
        }
    };
    let day_box = move || {
        view! {
            <NumberText
                text=picker.day
                max=31
                label=Signal::derive(move || t_string!(i18n, repeats.day_label).to_owned())
            />
        }
    };
    let nth_select = move || {
        let options = NTHS
            .into_iter()
            .enumerate()
            .map(|(i, nth)| {
                view! {
                    <option value=i.to_string() selected=move || picker.nth.get() == nth>
                        {words::nth(i18n, nth)}
                    </option>
                }
            })
            .collect_view();
        view! {
            <select
                class="repeats-select"
                aria-label=move || t_string!(i18n, repeats.nth_label)
                on:change=move |event| {
                    if let Some(&nth) = event_target_value(&event).parse::<usize>().ok().and_then(|i| NTHS.get(i)) {
                        picker.nth.set(nth);
                    }
                }
            >
                {options}
            </select>
        }
    };
    let weekday_select = move || {
        let options = WEEKDAYS
            .into_iter()
            .enumerate()
            .map(|(i, day)| {
                view! {
                    <option value=i.to_string() selected=move || picker.weekday.get() == day>
                        {words::weekday(i18n, day, true)}
                    </option>
                }
            })
            .collect_view();
        view! {
            <select
                class="repeats-select"
                aria-label=move || t_string!(i18n, repeats.weekday_label)
                on:change=move |event| {
                    if let Some(&day) = event_target_value(&event).parse::<usize>().ok().and_then(|i| WEEKDAYS.get(i)) {
                        picker.weekday.set(day);
                    }
                }
            >
                {options}
            </select>
        }
    };
    let month_select = move || {
        let options = (1..=12_u8)
            .map(|month| {
                let name = recurrence::day_of_year(month, 1)
                    .map(|date| format::month(date, date, locale))
                    .unwrap_or_default();
                view! {
                    <option value=month.to_string() selected=move || picker.month.get() == month>
                        {name}
                    </option>
                }
            })
            .collect_view();
        view! {
            <select
                class="repeats-select"
                aria-label=move || t_string!(i18n, repeats.month_label)
                on:change=move |event| {
                    if let Ok(month) = event_target_value(&event).parse() {
                        picker.month.set(month);
                    }
                }
            >
                {options}
            </select>
        }
    };
    let unit_option = move |unit: RecurrenceUnit| {
        let label = move || {
            let n = count(picker.count);
            match unit {
                RecurrenceUnit::Days => t_string!(i18n, repeats.days, count = n),
                RecurrenceUnit::Weeks => t_string!(i18n, repeats.weeks, count = n),
                RecurrenceUnit::Months => t_string!(i18n, repeats.months, count = n),
            }
        };
        view! {
            <label class="form-option">
                <input
                    type="radio"
                    name="repeats-unit"
                    prop:checked=move || picker.unit.get() == unit
                    on:change=move |_| picker.unit.set(unit)
                />
                {label}
            </label>
        }
    };

    move || match picker.kind.get() {
        Kind::None => ().into_any(),
        Kind::Days => view! { <div class="repeats-line">{every}</div> }.into_any(),
        Kind::Weeks => view! {
            <div class="repeats-line">{every} " " {t!(i18n, repeats.on)}</div>
            <div
                class="form-options-row repeats-days"
                role="group"
                aria-label=move || t_string!(i18n, repeats.on_days_label)
            >
                {weekdays}
            </div>
        }
        .into_any(),
        Kind::Months => view! {
            <div class="repeats-line">{every}</div>
            <div
                class="form-options-row"
                role="radiogroup"
                aria-label=move || t_string!(i18n, repeats.by_label)
            >
                {by_option(MonthBy::Date, t_string!(i18n, repeats.by_date))}
                {by_option(MonthBy::Weekday, t_string!(i18n, repeats.by_weekday))}
            </div>
            <div class="repeats-line">
                {t!(i18n, repeats.on_the)}
                {move || match picker.by.get() {
                    MonthBy::Date => view! {
                        {day_box}
                        {move || {
                            let day = picker.day.with(|day| day.trim().parse::<u8>().unwrap_or(0));
                            // the suffix of the ordinal, such as "th" in "15th"
                            let ordinal = words::day_ordinal(i18n, day);
                            ordinal.trim_start_matches(|c: char| c.is_ascii_digit()).to_owned()
                        }}
                    }
                    .into_any(),
                    MonthBy::Weekday => view! { {nth_select} {weekday_select} }.into_any(),
                }}
            </div>
        }
        .into_any(),
        Kind::Years => view! {
            <div class="repeats-line">
                {every} " " {t!(i18n, repeats.on)} {day_box} {month_select}
            </div>
        }
        .into_any(),
        Kind::After => view! {
            <div class="repeats-line">
                <NumberText
                    text=picker.count
                    max=999
                    label=Signal::derive(move || t_string!(i18n, repeats.count_label).to_owned())
                />
                <span
                    class="form-options-row"
                    role="radiogroup"
                    aria-label=move || t_string!(i18n, repeats.unit_label)
                >
                    {unit_option(RecurrenceUnit::Days)}
                    {unit_option(RecurrenceUnit::Weeks)}
                    {unit_option(RecurrenceUnit::Months)}
                </span>
                {t!(i18n, repeats.after_tail)}
            </div>
        }
        .into_any(),
    }
}

/// A box for a whole number from 1 to `max`, dashed while it holds anything else.
#[component]
fn NumberText(text: RwSignal<String>, max: u32, label: Signal<String>) -> impl IntoView {
    let problem = move || {
        !text.with(|text| {
            text.trim()
                .parse::<u32>()
                .is_ok_and(|n| (1..=max).contains(&n))
        })
    };
    view! {
        <label class="form-hours" class:is-problem=problem>
            <input
                type="text"
                inputmode="numeric"
                aria-label=label
                aria-invalid=move || problem().to_string()
                aria-describedby=DATES_ID
                bind:value=text
            />
        </label>
    }
}

/// The line under the controls: the days the occurrences land on, or what's wrong.
const DATES_ID: &str = "repeats-dates";

/// The days the schedule's occurrences land on, as the server works them out.
#[component]
fn Dates(
    schedule: Memo<Result<Option<Schedule>, ()>>,
    occurrence: Option<Date>,
    start: Signal<Option<Date>>,
    due: Signal<Option<Date>>,
    today: Date,
) -> impl IntoView {
    let i18n = use_i18n();
    let locale = date_locale(i18n.get_locale_untracked());
    let dates = LocalResource::new(move || {
        let request = schedule
            .get()
            .ok()
            .flatten()
            .map(|schedule| SchedulePreview {
                schedule,
                occurrence,
                start_date: start.get(),
                due: due.get(),
            });
        async move {
            match request {
                Some(request) => Some(api::preview_schedule(&request).await),
                None => None,
            }
        }
    });
    // the last answer stays while the next is on its way, so the line doesn't flicker
    let shown = RwSignal::new(None::<Result<(Schedule, ScheduleDates), ApiError>>);
    Effect::new(move || {
        if let Some(answer) = dates.get().flatten()
            && let Ok(Some(schedule)) = schedule.get_untracked()
        {
            shown.set(Some(answer.map(|dates| (schedule, dates))));
        }
    });

    let line = move || {
        if schedule.with(Result::is_err) {
            return Some(t!(i18n, repeats.unreadable, <b> = <b />).into_any());
        }
        let (schedule, dates) = match shown.get()? {
            Ok(answer) => answer,
            Err(ApiError {
                detail: Some(detail),
                ..
            }) => {
                return Some(t!(i18n, repeats.problem, <b> = <b />, detail).into_any());
            }
            Err(_) => return None,
        };
        let day = |date: Date| format::date(date, today, locale);
        let date = day(dates.occurrence);
        let next = day(dates.next);
        let rest = {
            let days: Vec<String> = dates.upcoming.iter().map(|&date| day(date)).collect();
            words::people(i18n, &days)
        };
        let after = matches!(schedule, Schedule::After { .. });
        Some(match (occurrence.is_some(), after) {
            (true, true) => t!(i18n, repeats.this_one_after, <b> = <b />, date, next).into_any(),
            (true, false) => t!(i18n, repeats.this_one, <b> = <b />, date, rest).into_any(),
            (false, true) => {
                // done on its own day, as the first one may be
                let next = dates.upcoming.first().map_or(next, |&date| day(date));
                t!(i18n, repeats.first_after, <b> = <b />, date, next).into_any()
            }
            (false, false) if dates.occurrence > today => {
                t!(i18n, repeats.first_later, <b> = <b />, date, rest).into_any()
            }
            (false, false) => t!(i18n, repeats.first, <b> = <b />, date, rest).into_any(),
        })
    };
    view! { <span class="repeats-dates" id=DATES_ID aria-live="polite">{line}</span> }
}

/// The schedule after a recurring task's title, led by the repeat icon (T12). Styles:
/// `style/components/repeats.css`.
#[component]
pub(crate) fn RepeatMark(schedule: Schedule) -> impl IntoView {
    let i18n = use_i18n();
    view! {
        <span class="repeat-mark">
            <Icon name=IconName::Repeat />
            {move || words::schedule(i18n, &schedule)}
        </span>
    }
}
