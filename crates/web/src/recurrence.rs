//! Schedules of recurring tasks on the page (T12): the weekdays and months the Repeats field
//! offers, and the schedule its controls describe.

use eventually_api::{Nth, Weekday};
use jiff::civil::Date;

/// The weekdays, Monday first, as the API sends them.
pub(crate) const WEEKDAYS: [Weekday; 7] = [
    Weekday::Monday,
    Weekday::Tuesday,
    Weekday::Wednesday,
    Weekday::Thursday,
    Weekday::Friday,
    Weekday::Saturday,
    Weekday::Sunday,
];

/// Which of a month's weekdays, in order.
pub(crate) const NTHS: [Nth; 5] = [Nth::First, Nth::Second, Nth::Third, Nth::Fourth, Nth::Last];

/// The weekday's place in the week, from 0 for Monday.
pub(crate) fn index(day: Weekday) -> usize {
    WEEKDAYS
        .iter()
        .position(|&d| d == day)
        .expect("every weekday is in the week")
}

/// The weekday of a date.
pub(crate) fn weekday_of(date: Date) -> Weekday {
    let from_monday = usize::try_from(date.weekday().to_monday_zero_offset()).unwrap_or(0);
    WEEKDAYS[from_monday]
}

/// A day that falls on `day`, to name it through `Intl`: in the week of Monday 1 January 2024.
pub(crate) fn sample(day: Weekday) -> Date {
    let offset = i8::try_from(index(day)).unwrap_or(0);
    jiff::civil::date(2024, 1, 1 + offset)
}

/// A day of the year, to name it through `Intl`; in 2024, which has a 29 February.
pub(crate) fn day_of_year(month: u8, day: u8) -> Option<Date> {
    let month = i8::try_from(month).ok()?;
    let day = i8::try_from(day).ok()?;
    Date::new(2024, month, day).ok()
}

/// Whether the weekdays are Monday to Friday.
pub(crate) fn is_workweek(days: &[Weekday]) -> bool {
    days.len() == 5 && WEEKDAYS[..5].iter().all(|day| days.contains(day))
}

/// Whether the weekdays are Saturday and Sunday.
pub(crate) fn is_weekend(days: &[Weekday]) -> bool {
    days.len() == 2 && WEEKDAYS[5..].iter().all(|day| days.contains(day))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn samples_fall_on_their_weekday() {
        for day in WEEKDAYS {
            assert_eq!(weekday_of(sample(day)), day);
        }
    }

    #[test]
    fn workweek_and_weekend() {
        assert!(is_workweek(&WEEKDAYS[..5]));
        assert!(!is_workweek(&WEEKDAYS[..4]));
        assert!(is_weekend(&[Weekday::Sunday, Weekday::Saturday]));
        assert!(!is_weekend(&[Weekday::Saturday]));
    }

    #[test]
    fn days_of_the_year_include_leap_day() {
        assert_eq!(day_of_year(2, 29), Some(jiff::civil::date(2024, 2, 29)));
        assert_eq!(day_of_year(2, 30), None);
    }
}
