//! The settings for notifications (N2, N3): the devices they're pushed to, when the
//! digests go out and the quiet hours, and how often each kind of reminder comes back. What
//! others do in a shared category is chosen on its sharing page. Styles:
//! `style/components/notifications.css`.

use eventually_api::{Cadence, NotificationSettings, QuietHours, Reminders};
use jiff::civil::Time;
use leptos::prelude::*;

use super::settings_devices::PushDevices;
use super::settings_pacing::NumberBox;
use crate::api::{self, ApiError};
use crate::autosave::{Autosave, AutosaveForm};
use crate::components::{ErrorLine, ServerError};
use crate::i18n::{t, t_string, use_i18n};

/// A time of day typed in a box, in whole minutes: "8", "08:30", "18.30" or "1830".
fn parse_time(text: &str) -> Option<Time> {
    let text = text.trim();
    let (hour, minute) = match text.split_once([':', '.']) {
        Some((hour, minute)) => (hour, minute),
        None if text.len() > 2 => text.split_at(text.len() - 2),
        None => (text, "0"),
    };
    let hour: i8 = hour.parse().ok()?;
    let minute: i8 = minute.parse().ok()?;
    Time::new(hour, minute, 0, 0).ok()
}

/// A time of day as a box shows it, such as "08:00".
fn time_text(time: Time) -> String {
    format!("{:02}:{:02}", time.hour(), time.minute())
}

/// What's wrong with the digest times as typed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TimesProblem {
    Unreadable,
    MorningAfterEvening,
    QuietWithoutEnd,
}

/// One time box as typed: whether its switch is on, and the text.
#[derive(Debug, Clone, Copy)]
struct Switched {
    on: RwSignal<bool>,
    text: RwSignal<String>,
}

impl Switched {
    fn new(time: Option<Time>, fallback: Time) -> Self {
        Self {
            on: RwSignal::new(time.is_some()),
            text: RwSignal::new(time_text(time.unwrap_or(fallback))),
        }
    }

    /// The time, `None` while switched off, or `Err` when it can't be read.
    fn time(self) -> Result<Option<Time>, TimesProblem> {
        if !self.on.get() {
            return Ok(None);
        }
        parse_time(&self.text.get())
            .map(Some)
            .ok_or(TimesProblem::Unreadable)
    }
}

/// The morning and evening digests' times and the quiet hours.
type Times = (Option<Time>, Option<Time>, Option<QuietHours>);

/// The digest times and quiet hours as typed, or what's wrong with them.
fn times(
    morning: Result<Option<Time>, TimesProblem>,
    evening: Result<Option<Time>, TimesProblem>,
    quiet: Option<(Result<Time, TimesProblem>, Result<Time, TimesProblem>)>,
) -> Result<Times, TimesProblem> {
    let (morning, evening) = (morning?, evening?);
    let quiet = match quiet {
        Some((from, to)) => Some(QuietHours {
            from: from?,
            to: to?,
        }),
        None => None,
    };
    if let (Some(morning), Some(evening)) = (morning, evening)
        && morning >= evening
    {
        return Err(TimesProblem::MorningAfterEvening);
    }
    if quiet.is_some_and(|quiet| quiet.from == quiet.to) {
        return Err(TimesProblem::QuietWithoutEnd);
    }
    Ok((morning, evening, quiet))
}

/// The two sections: when the digests go out, and how often reminders come back. Each saves
/// its own part over what the other last saved.
#[component]
pub(crate) fn NotificationSettingsSections() -> impl IntoView {
    let loaded = LocalResource::new(api::notification_settings);
    move || {
        loaded.get().map(|result| match result {
            Ok(settings) => {
                let current = RwSignal::new(settings);
                view! {
                    <DigestsSection current />
                    <RemindersSection current />
                }
                .into_any()
            }
            Err(_) => view! {
                <section class="form-section" id="notifications">
                    <h2 class="form-section-heading">{t!(use_i18n(), settings.notifications_heading)}</h2>
                    <p><ServerError /></p>
                </section>
            }
            .into_any(),
        })
    }
}

/// Browser notifications in this browser, the digest times and the quiet hours.
#[component]
fn DigestsSection(current: RwSignal<NotificationSettings>) -> impl IntoView {
    let i18n = use_i18n();
    let settings = current.get_untracked();
    let morning = Switched::new(settings.morning_digest, Time::constant(8, 0, 0, 0));
    let evening = Switched::new(settings.evening_digest, Time::constant(18, 0, 0, 0));
    let quiet_on = RwSignal::new(settings.quiet_hours.is_some());
    let quiet_from = Switched {
        on: quiet_on,
        text: RwSignal::new(time_text(
            settings
                .quiet_hours
                .map_or(Time::constant(22, 0, 0, 0), |quiet| quiet.from),
        )),
    };
    let quiet_to = Switched {
        on: quiet_on,
        text: RwSignal::new(time_text(
            settings
                .quiet_hours
                .map_or(Time::constant(7, 0, 0, 0), |quiet| quiet.to),
        )),
    };
    let error = RwSignal::new(None::<ApiError>);
    let saved = RwSignal::new(false);

    let typed = move || {
        let quiet = quiet_on.get().then(|| {
            let read = |time: Switched| {
                time.time()
                    .and_then(|time| time.ok_or(TimesProblem::Unreadable))
            };
            (read(quiet_from), read(quiet_to))
        });
        times(morning.time(), evening.time(), quiet)
    };
    let problem = move || typed().err();

    let autosave = Autosave::new(
        move || {
            let (morning_digest, evening_digest, quiet_hours) = typed().ok()?;
            Some(NotificationSettings {
                morning_digest,
                evening_digest,
                quiet_hours,
                ..current.get_untracked()
            })
        },
        move |settings: NotificationSettings| async move {
            match api::set_notification_settings(&settings).await {
                Ok(settings) => {
                    error.set(None);
                    saved.set(true);
                    current.set(settings);
                    true
                }
                Err(failure) => {
                    error.set(Some(failure));
                    false
                }
            }
        },
    );
    let unreadable = |time: Switched| {
        Signal::derive(move || time.on.get() && parse_time(&time.text.get()).is_none())
    };
    // the two digests are both marked when one comes after the other
    let order_problem =
        Signal::derive(move || problem() == Some(TimesProblem::MorningAfterEvening));
    let quiet_problem = Signal::derive(move || problem() == Some(TimesProblem::QuietWithoutEnd));

    view! {
        <section class="form-section" id="notifications" aria-labelledby="notifications-heading">
            <h2 class="form-section-heading" id="notifications-heading">
                {t!(i18n, settings.notifications_heading)}
            </h2>
            <p>{t!(i18n, settings.notifications_intro)}</p>
            <PushDevices />
            <AutosaveForm autosave>
                <div class="notify-lines">
                    <div class="notify-line">
                        <SwitchBox on=morning.on saved>
                            <b>{t!(i18n, settings.morning_digest)}</b>
                        </SwitchBox>
                        <span>{t!(i18n, settings.digest_at)}</span>
                        <TimeBox
                            time=morning
                            label=Signal::derive(move || t_string!(i18n, settings.morning_digest_label).to_owned())
                            problem=Signal::derive(move || unreadable(morning).get() || order_problem.get())
                            saved
                        />
                    </div>
                    <div class="notify-line">
                        <SwitchBox on=evening.on saved>
                            <b>{t!(i18n, settings.evening_digest)}</b>
                        </SwitchBox>
                        <span>{t!(i18n, settings.digest_at)}</span>
                        <TimeBox
                            time=evening
                            label=Signal::derive(move || t_string!(i18n, settings.evening_digest_label).to_owned())
                            problem=Signal::derive(move || unreadable(evening).get() || order_problem.get())
                            saved
                        />
                    </div>
                    <div class="notify-line">
                        <SwitchBox on=quiet_on saved>
                            <b>{t!(i18n, settings.quiet_hours)}</b>
                        </SwitchBox>
                        <span>{t!(i18n, settings.quiet_from)}</span>
                        <TimeBox
                            time=quiet_from
                            label=Signal::derive(move || t_string!(i18n, settings.quiet_from_label).to_owned())
                            problem=Signal::derive(move || unreadable(quiet_from).get() || quiet_problem.get())
                            saved
                        />
                        <span>{t!(i18n, settings.quiet_to)}</span>
                        <TimeBox
                            time=quiet_to
                            label=Signal::derive(move || t_string!(i18n, settings.quiet_to_label).to_owned())
                            problem=Signal::derive(move || unreadable(quiet_to).get() || quiet_problem.get())
                            saved
                        />
                    </div>
                </div>
                {move || problem().map(|problem| {
                    let line = match problem {
                        TimesProblem::Unreadable => t!(i18n, settings.time_unreadable, <b> = <b />).into_any(),
                        TimesProblem::MorningAfterEvening => t!(i18n, settings.morning_after_evening, <b> = <b />).into_any(),
                        TimesProblem::QuietWithoutEnd => t!(i18n, settings.quiet_without_end, <b> = <b />).into_any(),
                    };
                    view! { <p class="free-time-problem" id=TIMES_PROBLEM role="alert">{line}</p> }
                })}
                <p class="form-hint">{t!(i18n, settings.quiet_hint)}</p>
                <ErrorLine error />
                <p class="form-message" role="status">
                    {move || saved.get().then(|| t!(i18n, settings.digests_saved, <b> = <b />))}
                </p>
            </AutosaveForm>
        </section>
    }
}

/// A checkbox that switches a time on or off.
#[component]
fn SwitchBox(on: RwSignal<bool>, saved: RwSignal<bool>, children: Children) -> impl IntoView {
    view! {
        <label class="form-choice">
            <input
                type="checkbox"
                prop:checked=on
                on:change=move |event| {
                    on.set(event_target_checked(&event));
                    saved.set(false);
                }
            />
            {children()}
        </label>
    }
}

/// The lines that say why a time or the days before a reminder can't be read.
const TIMES_PROBLEM: &str = "times-problem";
const DUE_SOON_PROBLEM: &str = "due-soon-problem";

/// A box for a time of day, greyed out while its switch is off and dashed while it can't be
/// read.
#[component]
fn TimeBox(
    time: Switched,
    label: Signal<String>,
    problem: Signal<bool>,
    saved: RwSignal<bool>,
) -> impl IntoView {
    view! {
        <label class="form-hours" class:is-problem=problem>
            <input
                type="text"
                inputmode="numeric"
                autocomplete="off"
                aria-label=label
                aria-invalid=move || problem.get().to_string()
                aria-describedby=TIMES_PROBLEM
                prop:value=time.text
                disabled=move || !time.on.get()
                on:input=move |event| {
                    time.text.set(event_target_value(&event));
                    saved.set(false);
                }
            />
        </label>
    }
}

/// The cadences, in the order the tabs show them.
const CADENCES: [Cadence; 5] = [
    Cadence::EveryDigest,
    Cadence::Daily,
    Cadence::EveryThreeDays,
    Cadence::Weekly,
    Cadence::Never,
];

/// How often each kind of reminder comes back, and how early a deadline counts as due soon.
#[component]
fn RemindersSection(current: RwSignal<NotificationSettings>) -> impl IntoView {
    let i18n = use_i18n();
    let reminders = current.with_untracked(|settings| settings.reminders);
    let days = RwSignal::new(reminders.due_soon_days.to_string());
    let due_soon = RwSignal::new(reminders.due_soon);
    let overdue = RwSignal::new(reminders.overdue);
    let tight = RwSignal::new(reminders.tight);
    let over = RwSignal::new(reminders.over);
    let stalled = RwSignal::new(reminders.stalled);
    let error = RwSignal::new(None::<ApiError>);
    let saved = RwSignal::new(false);
    let typed_days = move || {
        days.get()
            .trim()
            .parse::<u32>()
            .ok()
            .filter(|&days| days <= 30)
    };

    let autosave = Autosave::new(
        move || {
            Some(NotificationSettings {
                reminders: Reminders {
                    due_soon_days: typed_days()?,
                    due_soon: due_soon.get_untracked(),
                    overdue: overdue.get_untracked(),
                    tight: tight.get_untracked(),
                    over: over.get_untracked(),
                    stalled: stalled.get_untracked(),
                },
                ..current.get_untracked()
            })
        },
        move |settings: NotificationSettings| async move {
            match api::set_notification_settings(&settings).await {
                Ok(settings) => {
                    error.set(None);
                    saved.set(true);
                    current.set(settings);
                    true
                }
                Err(failure) => {
                    error.set(Some(failure));
                    false
                }
            }
        },
    );
    let row = move |key: &'static str, name: AnyView, cadence: RwSignal<Cadence>| {
        let heading = format!("cadence-{key}");
        let options = CADENCES
            .into_iter()
            .map(|choice| {
                let label = match choice {
                    Cadence::EveryDigest => t_string!(i18n, settings.cadence_every_digest),
                    Cadence::Daily => t_string!(i18n, settings.cadence_daily),
                    Cadence::EveryThreeDays => t_string!(i18n, settings.cadence_every_three_days),
                    Cadence::Weekly => t_string!(i18n, settings.cadence_weekly),
                    Cadence::Never => t_string!(i18n, settings.cadence_never),
                };
                view! {
                    <label class="form-option">
                        <input
                            type="radio"
                            name=heading.clone()
                            prop:checked=move || cadence.get() == choice
                            on:change=move |_| {
                                cadence.set(choice);
                                saved.set(false);
                            }
                        />
                        {label}
                    </label>
                }
            })
            .collect_view();
        view! {
            <li class="cadence">
                <b id=heading.clone()>{name}</b>
                <div class="form-options-row" role="radiogroup" aria-labelledby=heading.clone()>
                    {options}
                </div>
            </li>
        }
    };

    view! {
        <section class="form-section" id="reminders" aria-labelledby="reminders-heading">
            <h2 class="form-section-heading" id="reminders-heading">{t!(i18n, settings.reminders_heading)}</h2>
            <p>{t!(i18n, settings.reminders_intro)}</p>
            <AutosaveForm autosave>
                <div class="settings-limit">
                    <span>{t!(i18n, settings.due_soon_before, <b> = <b />)}</span>
                    <NumberBox
                        text=days
                        label=Signal::derive(move || t_string!(i18n, settings.due_soon_label).to_owned())
                        suffix=Signal::stored(String::new())
                        problem=Signal::derive(move || typed_days().is_none())
                        problem_id=DUE_SOON_PROBLEM
                        saved
                    />
                    <span>{t!(i18n, settings.due_soon_after)}</span>
                </div>
                <ul class="cadences">
                    {row("due-soon", t!(i18n, settings.cadence_due_soon).into_any(), due_soon)}
                    {row("overdue", t!(i18n, settings.cadence_overdue).into_any(), overdue)}
                    {row("tight", t!(i18n, settings.cadence_tight).into_any(), tight)}
                    {row("over", t!(i18n, settings.cadence_over).into_any(), over)}
                    {row("stalled", t!(i18n, settings.cadence_stalled).into_any(), stalled)}
                </ul>
                <Show when=move || typed_days().is_none()>
                    <p class="free-time-problem" id=DUE_SOON_PROBLEM role="alert">{t!(i18n, settings.due_soon_unreadable, <b> = <b />)}</p>
                </Show>
                <p class="form-hint">{t!(i18n, settings.reminders_hint)}</p>
                <ErrorLine error />
                <p class="form-message" role="status">
                    {move || saved.get().then(|| t!(i18n, settings.reminders_saved, <b> = <b />))}
                </p>
            </AutosaveForm>
        </section>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(hour: i8, minute: i8) -> Time {
        Time::new(hour, minute, 0, 0).unwrap()
    }

    #[test]
    fn times_are_read_in_whole_minutes() {
        assert_eq!(parse_time("8"), Some(at(8, 0)));
        assert_eq!(parse_time("08:30"), Some(at(8, 30)));
        assert_eq!(parse_time(" 18.05 "), Some(at(18, 5)));
        assert_eq!(parse_time("1830"), Some(at(18, 30)));
        assert_eq!(parse_time("930"), Some(at(9, 30)));
        assert_eq!(parse_time("24:00"), None);
        assert_eq!(parse_time("8:60"), None);
        assert_eq!(parse_time("8 am"), None);
        assert_eq!(parse_time(""), None);
        assert_eq!(time_text(at(7, 5)), "07:05");
    }

    #[test]
    fn the_morning_digest_comes_first_and_quiet_hours_end() {
        let quiet = Some((Ok(at(22, 0)), Ok(at(7, 0))));
        assert_eq!(
            times(Ok(Some(at(8, 0))), Ok(Some(at(18, 0))), quiet),
            Ok((
                Some(at(8, 0)),
                Some(at(18, 0)),
                Some(QuietHours {
                    from: at(22, 0),
                    to: at(7, 0)
                })
            ))
        );
        assert_eq!(
            times(Ok(Some(at(19, 0))), Ok(Some(at(18, 0))), None),
            Err(TimesProblem::MorningAfterEvening)
        );
        assert_eq!(
            times(Ok(None), Ok(Some(at(6, 0))), None),
            Ok((None, Some(at(6, 0)), None))
        );
        assert_eq!(
            times(Ok(None), Ok(None), Some((Ok(at(7, 0)), Ok(at(7, 0))))),
            Err(TimesProblem::QuietWithoutEnd)
        );
        assert_eq!(
            times(Err(TimesProblem::Unreadable), Ok(None), None),
            Err(TimesProblem::Unreadable)
        );
    }
}
