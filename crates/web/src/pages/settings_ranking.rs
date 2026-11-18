//! The settings rankings use: free time (F1, F2) and Quick wins (P12). Styles:
//! `style/components/form.css` and `style/components/free-time.css`.

use eventually_api::{FreeTime, FreeTimeOverride, UpdateProfile, Week};
use jiff::civil::Date;
use leptos::prelude::*;

use crate::api::{self, ApiError};
use crate::autosave::{Autosave, AutosaveForm};
use crate::components::{EffortField, ErrorLine};
use crate::effort;
use crate::format;
use crate::i18n::{t, t_string, use_i18n};
use crate::state::{date_locale, use_app};
use crate::words;

/// How the usual week is set.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    NotSet,
    EveryDay,
    WeekdaysAndWeekend,
    PerWeekday,
}

const KINDS: [Kind; 4] = [
    Kind::NotSet,
    Kind::EveryDay,
    Kind::WeekdaysAndWeekend,
    Kind::PerWeekday,
];

/// The hours boxes of the week, as typed.
#[derive(Clone, Copy)]
struct Boxes {
    kind: RwSignal<Kind>,
    every_day: RwSignal<String>,
    weekdays: RwSignal<String>,
    weekend: RwSignal<String>,
    /// Monday first.
    days: [RwSignal<String>; 7],
}

/// Hours as a box shows them: "2", "2.5".
fn box_text(hours: f64) -> String {
    let text = format!("{hours:.2}");
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

impl Boxes {
    fn new() -> Self {
        Self {
            kind: RwSignal::new(Kind::NotSet),
            every_day: RwSignal::new(String::new()),
            weekdays: RwSignal::new(String::new()),
            weekend: RwSignal::new(String::new()),
            days: std::array::from_fn(|_| RwSignal::new(String::new())),
        }
    }

    /// Fills the boxes from the stored week.
    fn load(self, week: Option<Week>) {
        let (kind, days) = match week {
            None => (Kind::NotSet, [0.0; 7]),
            Some(Week::EveryDay { hours }) => (Kind::EveryDay, [hours; 7]),
            Some(Week::WeekdaysAndWeekend { weekdays, weekend }) => (
                Kind::WeekdaysAndWeekend,
                [
                    weekdays, weekdays, weekdays, weekdays, weekdays, weekend, weekend,
                ],
            ),
            Some(Week::PerWeekday {
                monday,
                tuesday,
                wednesday,
                thursday,
                friday,
                saturday,
                sunday,
            }) => (
                Kind::PerWeekday,
                [
                    monday, tuesday, wednesday, thursday, friday, saturday, sunday,
                ],
            ),
        };
        self.kind.set(kind);
        if kind != Kind::NotSet {
            self.every_day.set(box_text(days[0]));
            self.weekdays.set(box_text(days[0]));
            self.weekend.set(box_text(days[5]));
            for (day, hours) in self.days.iter().zip(days) {
                day.set(box_text(hours));
            }
        }
    }

    /// Switches how the week is set, carrying over what's typed.
    fn switch(self, kind: Kind) {
        let from = self.week().ok().flatten();
        self.kind.set(kind);
        if from.is_none() && kind != Kind::NotSet {
            // starting from nothing: two hours a day to change from
            self.load(Some(Week::EveryDay { hours: 2.0 }));
            self.kind.set(kind);
        } else if let Some(from) = from {
            self.load(Some(from));
            self.kind.set(kind);
        }
    }

    /// The week as typed; an error when a box doesn't hold 0 to 24 hours.
    fn week(self) -> Result<Option<Week>, ()> {
        let hours =
            |text: RwSignal<String>| effort::parse_day(&text.get()).map(effort::hours).ok_or(());
        Ok(match self.kind.get() {
            Kind::NotSet => None,
            Kind::EveryDay => Some(Week::EveryDay {
                hours: hours(self.every_day)?,
            }),
            Kind::WeekdaysAndWeekend => Some(Week::WeekdaysAndWeekend {
                weekdays: hours(self.weekdays)?,
                weekend: hours(self.weekend)?,
            }),
            Kind::PerWeekday => {
                let [
                    monday,
                    tuesday,
                    wednesday,
                    thursday,
                    friday,
                    saturday,
                    sunday,
                ] = self.days;
                Some(Week::PerWeekday {
                    monday: hours(monday)?,
                    tuesday: hours(tuesday)?,
                    wednesday: hours(wednesday)?,
                    thursday: hours(thursday)?,
                    friday: hours(friday)?,
                    saturday: hours(saturday)?,
                    sunday: hours(sunday)?,
                })
            }
        })
    }
}

/// The hours in a week.
fn week_hours(week: Week) -> f64 {
    match week {
        Week::EveryDay { hours } => hours * 7.0,
        Week::WeekdaysAndWeekend { weekdays, weekend } => weekdays * 5.0 + weekend * 2.0,
        Week::PerWeekday {
            monday,
            tuesday,
            wednesday,
            thursday,
            friday,
            saturday,
            sunday,
        } => monday + tuesday + wednesday + thursday + friday + saturday + sunday,
    }
}

/// Why a date override can't be added.
#[derive(Debug, Clone, PartialEq)]
enum AddProblem {
    Incomplete,
    Backwards,
    Overlap(FreeTimeOverride),
}

/// Reads the override typed into the add row, checked against the ones already there.
fn new_override(
    first: &str,
    last: &str,
    hours: &str,
    existing: &[FreeTimeOverride],
) -> Result<FreeTimeOverride, AddProblem> {
    let first: Date = first.parse().map_err(|_| AddProblem::Incomplete)?;
    let last: Date = if last.trim().is_empty() {
        first
    } else {
        last.parse().map_err(|_| AddProblem::Incomplete)?
    };
    let minutes = effort::parse_day(hours).ok_or(AddProblem::Incomplete)?;
    if last < first {
        return Err(AddProblem::Backwards);
    }
    if let Some(other) = existing
        .iter()
        .find(|other| other.first <= last && first <= other.last)
    {
        return Err(AddProblem::Overlap(*other));
    }
    Ok(FreeTimeOverride {
        first,
        last,
        hours: effort::hours(minutes),
    })
}

/// The dates of an override: "Thu 29 Oct", or "Sat 31 Oct – Sun 1 Nov".
fn dates(date: &FreeTimeOverride, today: Date, locale: &str) -> String {
    if date.first == date.last {
        format::date(date.first, today, locale)
    } else {
        format!(
            "{} – {}",
            format::date(date.first, today, locale),
            format::date(date.last, today, locale)
        )
    }
}

/// Free time: the usual week, set one of three ways or not at all, and the dates that differ.
#[component]
pub(crate) fn FreeTimeSection() -> impl IntoView {
    let i18n = use_i18n();
    let app = use_app();
    let boxes = Boxes::new();
    let overrides = RwSignal::new(Vec::<FreeTimeOverride>::new());
    let error = RwSignal::new(None::<ApiError>);
    let saved = RwSignal::new(None::<bool>);
    let stored = LocalResource::new(api::free_time);
    Effect::new(move || {
        if let Some(Ok(free_time)) = stored.get() {
            boxes.load(free_time.week);
            overrides.set(free_time.overrides);
        }
    });

    let autosave = Autosave::new(
        move || {
            let week = boxes.week().ok()?;
            Some(FreeTime {
                week,
                overrides: if week.is_some() {
                    overrides.get_untracked()
                } else {
                    Vec::new()
                },
            })
        },
        move |free_time: FreeTime| async move {
            match api::set_free_time(&free_time).await {
                Ok(stored) => {
                    error.set(None);
                    saved.set(Some(stored.week.is_some()));
                    overrides.set(stored.overrides);
                    app.tasks_changed();
                    true
                }
                Err(failure) => {
                    error.set(Some(failure));
                    false
                }
            }
        },
    );
    let hours_problem = move || boxes.week().is_err();
    let sum = move || {
        boxes.week().ok().flatten().map(|week| {
            let hours = words::exact(i18n, week_hours(week));
            view! { <p class="free-time-sum">{t!(i18n, settings.week_sum, <b> = <b />, hours)}</p> }
        })
    };
    let message = move || {
        saved.get().map(|set| {
            if set {
                t!(i18n, settings.free_time_saved).into_any()
            } else {
                t!(i18n, settings.free_time_cleared).into_any()
            }
        })
    };

    view! {
        <section class="form-section" id="free-time" aria-labelledby="free-time-heading">
            <h2 class="form-section-heading" id="free-time-heading">
                {t!(i18n, settings.free_time_heading)}
            </h2>
            <p>{t!(i18n, settings.free_time_intro)}</p>
            <AutosaveForm autosave>
                <fieldset class="form-field form-options">
                    <legend class="form-label">{t!(i18n, settings.week_label)}</legend>
                    <KindTabs boxes saved />
                    <WeekBoxes boxes saved />
                    {sum}
                    <Show when=hours_problem>
                        <p class="free-time-problem" id="hours-problem" role="alert">{t!(i18n, settings.hours_problem, <b> = <b />)}</p>
                    </Show>
                </fieldset>
                <Overrides boxes overrides saved />
                <ErrorLine error />
                <p class="form-message" role="status">{message}</p>
            </AutosaveForm>
        </section>
    }
}

/// The ways the usual week can be set, as text tabs.
#[component]
fn KindTabs(boxes: Boxes, saved: RwSignal<Option<bool>>) -> impl IntoView {
    let i18n = use_i18n();
    let kinds = KINDS
        .into_iter()
        .map(|kind| {
            let label = move || match kind {
                Kind::NotSet => t!(i18n, settings.not_set).into_any(),
                Kind::EveryDay => t!(i18n, settings.every_day).into_any(),
                Kind::WeekdaysAndWeekend => t!(i18n, settings.weekdays_and_weekend).into_any(),
                Kind::PerWeekday => t!(i18n, settings.per_weekday).into_any(),
            };
            view! {
                <label class="form-option">
                    <input
                        type="radio"
                        name="free-time-kind"
                        prop:checked=move || boxes.kind.get() == kind
                        on:change=move |_| {
                            boxes.switch(kind);
                            saved.set(None);
                        }
                    />
                    {label}
                </label>
            }
        })
        .collect_view();
    view! { <div class="form-options-row">{kinds}</div> }
}

/// One hours box with its "h", dashed while it doesn't hold 0 to 24.
#[component]
fn HoursBox(
    text: RwSignal<String>,
    #[prop(into)] label: Signal<String>,
    saved: RwSignal<Option<bool>>,
) -> impl IntoView {
    let i18n = use_i18n();
    let problem = move || effort::parse_day(&text.get()).is_none();
    view! {
        <label class="form-hours is-set" class:is-problem=problem>
            <input
                type="text"
                inputmode="decimal"
                aria-label=label
                aria-invalid=move || problem().to_string()
                aria-describedby="hours-problem"
                prop:value=text
                on:input=move |event| {
                    text.set(event_target_value(&event));
                    saved.set(None);
                }
            />
            <span aria-hidden="true">{t!(i18n, settings.hours_suffix)}</span>
        </label>
    }
}

/// The boxes of the way the week is set; a note while it isn't.
#[component]
fn WeekBoxes(boxes: Boxes, saved: RwSignal<Option<bool>>) -> impl IntoView {
    let i18n = use_i18n();
    let named = move |label: &'static str, text: RwSignal<String>| {
        view! {
            <div class="free-time-day">
                <span class="free-time-day-name" aria-hidden="true">{label}</span>
                <HoursBox text label=Signal::stored(label.to_owned()) saved />
            </div>
        }
    };
    move || match boxes.kind.get() {
        Kind::NotSet => view! {
            <p class="free-time-unset">{t!(i18n, settings.unset, <b> = <b />)}</p>
        }
        .into_any(),
        Kind::EveryDay => view! {
            <div class="free-time-week">
                {named(t_string!(i18n, settings.hours_a_day), boxes.every_day)}
            </div>
        }
        .into_any(),
        Kind::WeekdaysAndWeekend => view! {
            <div class="free-time-week">
                {named(t_string!(i18n, settings.weekdays), boxes.weekdays)}
                {named(t_string!(i18n, settings.weekend), boxes.weekend)}
            </div>
        }
        .into_any(),
        Kind::PerWeekday => {
            let names = [
                t_string!(i18n, settings.monday),
                t_string!(i18n, settings.tuesday),
                t_string!(i18n, settings.wednesday),
                t_string!(i18n, settings.thursday),
                t_string!(i18n, settings.friday),
                t_string!(i18n, settings.saturday),
                t_string!(i18n, settings.sunday),
            ];
            let days = names
                .into_iter()
                .zip(boxes.days)
                .enumerate()
                .map(|(index, (label, text))| {
                    view! {
                        <div class="free-time-day">
                            <span class="free-time-day-name" class:is-weekend={index >= 5} aria-hidden="true">
                                {label}
                            </span>
                            <HoursBox text label=Signal::stored(label.to_owned()) saved />
                        </div>
                    }
                })
                .collect_view();
            view! { <div class="free-time-days">{days}</div> }.into_any()
        }
    }
}

/// The dates with other free time than usual, and a row to add one.
#[component]
fn Overrides(
    boxes: Boxes,
    overrides: RwSignal<Vec<FreeTimeOverride>>,
    saved: RwSignal<Option<bool>>,
) -> impl IntoView {
    let i18n = use_i18n();
    let app = use_app();
    let first = RwSignal::new(String::new());
    let last = RwSignal::new(String::new());
    let hours = RwSignal::new("0".to_owned());
    let problem = RwSignal::new(None::<AddProblem>);
    let today = app.today();
    let locale = date_locale(i18n.get_locale_untracked());

    let add = move |_| {
        let existing = overrides.get_untracked();
        match new_override(
            &first.get_untracked(),
            &last.get_untracked(),
            &hours.get_untracked(),
            &existing,
        ) {
            Ok(date) => {
                overrides.update(|list| {
                    list.push(date);
                    list.sort_by_key(|date| date.first);
                });
                first.set(String::new());
                last.set(String::new());
                problem.set(None);
                saved.set(None);
            }
            Err(why) => problem.set(Some(why)),
        }
    };
    let rows = move || {
        overrides
            .get()
            .into_iter()
            .map(|date| {
                let text = dates(&date, today, locale);
                let remove_label = {
                    let dates = text.clone();
                    t_string!(i18n, settings.override_remove_named, dates).to_string()
                };
                let off = date.hours == 0.0;
                let amount = if off {
                    t_string!(i18n, settings.override_off).to_owned()
                } else {
                    words::exact(i18n, date.hours)
                };
                view! {
                    <li class="free-time-override">
                        <span class="free-time-dates">{text}</span>
                        <span class="free-time-hours" class:is-off=off>{amount}</span>
                        <button
                            type="button"
                            class="action"
                            aria-label=remove_label
                            on:click=move |_| {
                                overrides.update(|list| list.retain(|other| *other != date));
                                saved.set(None);
                            }
                        >
                            {t!(i18n, settings.override_remove)}
                        </button>
                    </li>
                }
            })
            .collect_view()
    };
    let problem_line = move || {
        problem.get().map(|why| {
            let why = match why {
                AddProblem::Incomplete => t_string!(i18n, settings.override_incomplete).to_owned(),
                AddProblem::Backwards => t_string!(i18n, settings.override_backwards).to_owned(),
                AddProblem::Overlap(other) => {
                    let dates = dates(&other, today, locale);
                    t_string!(i18n, settings.override_overlap, dates).to_string()
                }
            };
            view! { <p class="free-time-problem" id="override-problem" role="alert">{t!(i18n, settings.override_problem, <b> = <b />, why)}</p> }
        })
    };
    let date_input = move |text: RwSignal<String>, id: &'static str| {
        view! {
            <input
                class="form-input"
                type="date"
                id=id
                aria-invalid=move || problem.with(Option::is_some).to_string()
                aria-describedby="override-problem"
                prop:value=text
                on:input=move |event| {
                    text.set(event_target_value(&event));
                    problem.set(None);
                }
            />
        }
    };
    view! {
        <fieldset class="form-field form-options">
            <legend class="form-label">{t!(i18n, settings.overrides_heading)}</legend>
            <Show
                when=move || boxes.kind.get() != Kind::NotSet
                fallback=move || view! { <span class="form-hint">{t!(i18n, settings.overrides_need_week)}</span> }
            >
                <span class="form-hint">{t!(i18n, settings.overrides_hint)}</span>
                <Show
                    when=move || !overrides.with(Vec::is_empty)
                    fallback=move || view! { <p class="form-hint">{t!(i18n, settings.overrides_none)}</p> }
                >
                    <ul class="free-time-overrides">{rows}</ul>
                </Show>
                <div class="free-time-add" class:is-problem=move || problem.get().is_some()>
                    <div class="form-field">
                        <label class="form-label" for="override-first">{t!(i18n, settings.override_from)}</label>
                        {date_input(first, "override-first")}
                    </div>
                    <div class="form-field">
                        <label class="form-label" for="override-last">{t!(i18n, settings.override_to)}</label>
                        {date_input(last, "override-last")}
                    </div>
                    <div class="form-field">
                        <label class="form-label" for="override-hours">{t!(i18n, settings.override_hours)}</label>
                        <label class="form-hours is-set">
                            <input
                                type="text"
                                inputmode="decimal"
                                id="override-hours"
                                aria-invalid=move || problem.with(Option::is_some).to_string()
                                aria-describedby="override-problem"
                                prop:value=hours
                                on:input=move |event| {
                                    hours.set(event_target_value(&event));
                                    problem.set(None);
                                }
                            />
                            <span aria-hidden="true">{t!(i18n, settings.hours_suffix)}</span>
                        </label>
                    </div>
                    <button type="button" class="action" on:click=add>{t!(i18n, settings.override_add)}</button>
                </div>
                {problem_line}
            </Show>
        </fieldset>
    }
}

/// Quick wins: whether the list is shown, and the longest first estimate it takes (P12).
#[component]
pub(crate) fn QuickWinsSection() -> impl IntoView {
    let i18n = use_i18n();
    let app = use_app();
    let user = app.user.get_untracked();
    let on = RwSignal::new(user.as_ref().is_some_and(|user| user.quick_wins));
    let limit = RwSignal::new(Some(effort::minutes(
        user.as_ref().map_or(0.5, |user| user.quick_win_limit),
    )));
    let touched = RwSignal::new(false);
    let error = RwSignal::new(None::<ApiError>);
    let saved = RwSignal::new(false);

    let autosave = Autosave::new(
        move || {
            Some(UpdateProfile {
                quick_wins: Some(on.get_untracked()),
                quick_win_limit: limit.get_untracked().map(effort::hours),
                ..UpdateProfile::default()
            })
        },
        move |update: UpdateProfile| async move {
            match api::update_me(&update).await {
                Ok(user) => {
                    error.set(None);
                    saved.set(true);
                    app.user.set(Some(user));
                    true
                }
                Err(failure) => {
                    error.set(Some(failure));
                    false
                }
            }
        },
    );
    let message = move || {
        saved.get().then(|| {
            app.user.with(|user| match user {
                Some(user) if user.quick_wins => {
                    let limit = words::rounded(i18n, user.quick_win_limit);
                    t!(i18n, settings.quick_wins_saved_on, <b> = <b />, limit).into_any()
                }
                _ => t!(i18n, settings.quick_wins_saved_off).into_any(),
            })
        })
    };
    view! {
        <section class="form-section" id="quick-wins" aria-labelledby="quick-wins-heading">
            <h2 class="form-section-heading" id="quick-wins-heading">
                {t!(i18n, settings.quick_wins_heading)}
            </h2>
            <AutosaveForm autosave>
                <label class="form-choice">
                    <input
                        type="checkbox"
                        prop:checked=on
                        on:change=move |event| {
                            on.set(event_target_checked(&event));
                            saved.set(false);
                        }
                    />
                    {t!(i18n, settings.quick_wins_show)}
                </label>
                <EffortField
                    name="quick-win-limit"
                    label=Signal::derive(move || t_string!(i18n, settings.quick_wins_limit).to_owned())
                    hours_label=Signal::derive(move || t_string!(i18n, settings.quick_wins_limit).to_owned())
                    value=limit
                    touched
                    hint=Signal::derive(move || Some(t_string!(i18n, settings.quick_wins_hint).to_owned()))
                />
                <ErrorLine error />
                <p class="form-message" role="status">{message}</p>
            </AutosaveForm>
        </section>
    }
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;

    use super::*;

    fn day(first: Date, last: Date) -> FreeTimeOverride {
        FreeTimeOverride {
            first,
            last,
            hours: 0.0,
        }
    }

    #[test]
    fn overrides_are_checked_before_they_are_added() {
        let trip = day(date(2026, 10, 31), date(2026, 11, 1));
        assert_eq!(
            new_override("2026-10-29", "", "0,5", &[trip]),
            Ok(FreeTimeOverride {
                first: date(2026, 10, 29),
                last: date(2026, 10, 29),
                hours: 0.5
            })
        );
        assert_eq!(new_override("", "", "1", &[]), Err(AddProblem::Incomplete));
        assert_eq!(
            new_override("2026-10-29", "2026-10-28", "1", &[]),
            Err(AddProblem::Backwards)
        );
        assert_eq!(
            new_override("2026-10-30", "2026-11-02", "1", &[trip]),
            Err(AddProblem::Overlap(trip))
        );
    }

    #[test]
    fn a_week_adds_up() {
        assert!(
            (week_hours(Week::WeekdaysAndWeekend {
                weekdays: 2.0,
                weekend: 5.0
            }) - 20.0)
                .abs()
                < 1e-9
        );
        assert_eq!(box_text(2.5), "2.5");
        assert_eq!(box_text(2.0), "2");
    }
}
