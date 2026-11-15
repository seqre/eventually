//! Effort, deadlines and tasks in words, through the locale's strings: "8 h", "1 h 30 min",
//! "next week", "Fri 30 Oct", "**Sort the garage** and **Clear out the loft**".

use eventually_api::{Deadline, Nth, RecurrenceUnit, Schedule, SoftWindow, Weekday};
use jiff::civil::Date;
use leptos::prelude::*;
use leptos_i18n::I18nContext;

use crate::deadline::{Phrase, SoftChoice};
use crate::effort::{self, Amount};
use crate::format;
use crate::i18n::{Locale, t, t_string, use_i18n};
use crate::recurrence;
use crate::state::date_locale;

pub(crate) fn amount(i18n: I18nContext<Locale>, amount: Amount) -> String {
    match amount {
        Amount::Minutes(n) => t_string!(i18n, effort.minutes, n).to_string(),
        Amount::Hours(n) => t_string!(i18n, effort.hours, n).to_string(),
        Amount::HoursMinutes(hours, minutes) => {
            t_string!(i18n, effort.hours_minutes, hours, minutes).to_string()
        }
    }
}

/// People's names in a sentence: "Ben", "Ben and Carol", "Ben, Carol and Dana".
pub(crate) fn people(i18n: I18nContext<Locale>, names: &[String]) -> String {
    match names {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => {
            let first = rest.join(", ");
            t_string!(i18n, person.and, first, last = last.clone()).to_string()
        }
    }
}

/// An estimate or remaining effort, given in hours, rounded the way it is shown (T2).
pub(crate) fn rounded(i18n: I18nContext<Locale>, hours: f64) -> String {
    amount(i18n, effort::rounded(effort::minutes(hours)))
}

/// Logged time, given in hours, to the minute.
pub(crate) fn exact(i18n: I18nContext<Locale>, hours: f64) -> String {
    amount(i18n, effort::exact(effort::minutes(hours)))
}

/// Hours to one decimal, such as "2.4 h", for pacing's figures (F4).
pub(crate) fn tenths(i18n: I18nContext<Locale>, hours: f64) -> String {
    let n = format::tenths(hours, date_locale(i18n.get_locale_untracked()));
    t_string!(i18n, effort.hours, n).to_string()
}

/// Hours a day, such as "2.4 h" or, under an hour, "20 min" to the nearest 5 minutes.
pub(crate) fn per_day(i18n: I18nContext<Locale>, hours: f64) -> String {
    if hours >= 1.0 {
        return tenths(i18n, hours);
    }
    let n = ((effort::minutes(hours) + 2) / 5 * 5).max(5);
    t_string!(i18n, effort.minutes, n).to_string()
}

/// A soft deadline as a phrase, such as "next week" or "in December".
pub(crate) fn soft(
    i18n: I18nContext<Locale>,
    window: SoftWindow,
    start: Date,
    today: Date,
) -> String {
    let locale = date_locale(i18n.get_locale_untracked());
    match Phrase::of(window, start, today) {
        Phrase::Today => t_string!(i18n, deadline.today).to_owned(),
        Phrase::Tomorrow => t_string!(i18n, deadline.tomorrow).to_owned(),
        Phrase::Day(day) => format::date(day, today, locale),
        Phrase::NextThreeDays => t_string!(i18n, deadline.next_3_days).to_owned(),
        Phrase::Days(first, last) => format::day_range(first, last, today, locale),
        Phrase::ThisWeek => t_string!(i18n, deadline.this_week).to_owned(),
        Phrase::NextWeek => t_string!(i18n, deadline.next_week).to_owned(),
        Phrase::WeekOf(monday) => {
            let day = format::short_date(monday, today, locale);
            t_string!(i18n, deadline.week_of, day).to_string()
        }
        Phrase::ThisMonth => t_string!(i18n, deadline.this_month).to_owned(),
        Phrase::NextMonth => t_string!(i18n, deadline.next_month).to_owned(),
        Phrase::Month(first) => {
            let month = format::month(first, today, locale);
            t_string!(i18n, deadline.in_month, month).to_string()
        }
    }
}

/// The label of a soft deadline choice on the task page.
pub(crate) fn soft_choice(i18n: I18nContext<Locale>, choice: SoftChoice) -> &'static str {
    match choice {
        SoftChoice::Today => t_string!(i18n, deadline.today),
        SoftChoice::Tomorrow => t_string!(i18n, deadline.tomorrow),
        SoftChoice::OnDay => t_string!(i18n, deadline.on_a_day),
        SoftChoice::NextThreeDays => t_string!(i18n, deadline.next_3_days),
        SoftChoice::ThisWeek => t_string!(i18n, deadline.this_week),
        SoftChoice::NextWeek => t_string!(i18n, deadline.next_week),
        SoftChoice::ThisMonth => t_string!(i18n, deadline.this_month),
        SoftChoice::NextMonth => t_string!(i18n, deadline.next_month),
        SoftChoice::InMonth => t_string!(i18n, deadline.in_a_month),
    }
}

/// A schedule in words, such as "every Mon and Thu", "every first Fri" or "5 days after the
/// last time" (T12).
pub(crate) fn schedule(i18n: I18nContext<Locale>, schedule: &Schedule) -> String {
    let locale = date_locale(i18n.get_locale_untracked());
    match schedule {
        &Schedule::Days { every } => t_string!(i18n, schedule.days, count = every).to_string(),
        Schedule::Weeks { every: 1, on } if recurrence::is_workweek(on) => {
            t_string!(i18n, schedule.workweek).to_owned()
        }
        Schedule::Weeks { every: 1, on } if recurrence::is_weekend(on) => {
            t_string!(i18n, schedule.weekend).to_owned()
        }
        Schedule::Weeks { every, on } => {
            let days: Vec<String> = on.iter().map(|&day| weekday(i18n, day, false)).collect();
            let days = people(i18n, &days);
            t_string!(i18n, schedule.weeks, count = *every, days).to_string()
        }
        &Schedule::MonthDay { every, day } => {
            let day = day_ordinal(i18n, day);
            t_string!(i18n, schedule.month_day, count = every, day).to_string()
        }
        &Schedule::MonthWeekday {
            every,
            nth: which,
            weekday: day,
        } => {
            let nth = nth(i18n, which);
            let weekday = weekday(i18n, day, false);
            t_string!(i18n, schedule.month_weekday, count = every, nth, weekday).to_string()
        }
        &Schedule::Years { every, month, day } => {
            let date = recurrence::day_of_year(month, day)
                .map(|date| format::short_date(date, date, locale))
                .unwrap_or_default();
            t_string!(i18n, schedule.years, count = every, date).to_string()
        }
        &Schedule::After { count, unit } => match unit {
            RecurrenceUnit::Days => t_string!(i18n, schedule.after_days, count).to_string(),
            RecurrenceUnit::Weeks => t_string!(i18n, schedule.after_weeks, count).to_string(),
            RecurrenceUnit::Months => t_string!(i18n, schedule.after_months, count).to_string(),
        },
    }
}

/// A weekday by its name, such as "Mon", or "Monday" when `long`.
pub(crate) fn weekday(i18n: I18nContext<Locale>, day: Weekday, long: bool) -> String {
    let locale = date_locale(i18n.get_locale_untracked());
    format::weekday_name(recurrence::sample(day), long, locale)
}

/// Which of a month's weekdays, such as "first" or "last".
pub(crate) fn nth(i18n: I18nContext<Locale>, nth: Nth) -> &'static str {
    match nth {
        Nth::First => t_string!(i18n, schedule.first),
        Nth::Second => t_string!(i18n, schedule.second),
        Nth::Third => t_string!(i18n, schedule.third),
        Nth::Fourth => t_string!(i18n, schedule.fourth),
        Nth::Last => t_string!(i18n, schedule.last),
    }
}

/// A day of the month as an ordinal, such as "15th".
pub(crate) fn day_ordinal(i18n: I18nContext<Locale>, day: u8) -> String {
    t_string!(i18n, schedule.day, count = day).to_string()
}

/// Task titles in a sentence, in bold: one, two, or the first and how many others.
pub(crate) fn names(i18n: I18nContext<Locale>, titles: &[String]) -> AnyView {
    match titles {
        [] => ().into_any(),
        [name] => {
            let name = name.clone();
            t!(i18n, order.one_name, <b> = <b />, name).into_any()
        }
        [first, second] => {
            let (first, second) = (first.clone(), second.clone());
            t!(i18n, order.two_names, <b> = <b />, first, second).into_any()
        }
        [first, rest @ ..] => {
            let (first, others) = (first.clone(), rest.len());
            t!(i18n, order.more_names, <b> = <b />, first, others).into_any()
        }
    }
}

/// A deadline next to a task: a hard date upright, a soft one as an italic phrase (T9).
#[component]
pub(crate) fn DeadlineText(deadline: Deadline, today: Date) -> impl IntoView {
    let i18n = use_i18n();
    match deadline {
        Deadline::Hard { date } => {
            let locale = date_locale(i18n.get_locale_untracked());
            format::date(date, today, locale).into_any()
        }
        Deadline::Soft { window, start } => {
            view! { <span class="soft">{soft(i18n, window, start, today)}</span> }.into_any()
        }
    }
}
