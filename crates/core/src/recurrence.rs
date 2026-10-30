//! Recurring tasks (T12–T14): the schedules a task can recur on, and the day each next
//! occurrence lands on.
//!
//! Only one occurrence of a recurring task is open at a time, and the next one is made when it
//! is closed. On a fixed schedule, the next one lands on the first scheduled day after both the
//! occurrence's own day and the day it was closed, so missed occurrences never pile up and
//! closing one early never brings the next forward. A fixed schedule counts its days, weeks,
//! months or years from the occurrence's day, so "every 2 weeks" keeps its rhythm. A relative
//! schedule counts from the day the occurrence was closed.

use jiff::ToSpan;
use jiff::civil::{Date, Weekday};

/// The most days, weeks, months or years a schedule can repeat after.
pub const MAX_EVERY: u32 = 999;

/// When a recurring task comes back (T12).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Schedule {
    /// Every `every` days.
    Days {
        /// How many days apart.
        every: u32,
    },
    /// Every `every` weeks, on these weekdays.
    Weeks {
        /// How many weeks apart.
        every: u32,
        /// The weekdays, at least one.
        on: Weekdays,
    },
    /// Every `every` months, on a day of the month. A day the month doesn't have falls on its
    /// last day, so the 31st is the 30th in November.
    MonthDay {
        /// How many months apart.
        every: u32,
        /// The day of the month, from 1 to 31.
        day: i8,
    },
    /// Every `every` months, on the first to fourth or the last of a weekday in the month.
    MonthWeekday {
        /// How many months apart.
        every: u32,
        /// Which of the month's weekdays.
        nth: Nth,
        /// The weekday.
        weekday: Weekday,
    },
    /// Every `every` years, on a date. The 29th of February is the 28th in other years.
    Years {
        /// How many years apart.
        every: u32,
        /// The month, from 1 to 12.
        month: i8,
        /// The day of the month.
        day: i8,
    },
    /// `count` days, weeks or months after the day the last occurrence was closed.
    After {
        /// How many.
        count: u32,
        /// Of what.
        unit: Unit,
    },
}

/// Which of a month's weekdays a [`Schedule::MonthWeekday`] lands on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Nth {
    /// The first.
    First,
    /// The second.
    Second,
    /// The third.
    Third,
    /// The fourth.
    Fourth,
    /// The last, which is the fourth or the fifth.
    Last,
}

impl Nth {
    /// Every one, first to last.
    pub const ALL: [Self; 5] = [
        Self::First,
        Self::Second,
        Self::Third,
        Self::Fourth,
        Self::Last,
    ];

    /// The name it is stored and sent under.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::First => "first",
            Self::Second => "second",
            Self::Third => "third",
            Self::Fourth => "fourth",
            Self::Last => "last",
        }
    }

    /// The one called `name`, the inverse of [`Nth::name`].
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|nth| nth.name() == name)
    }

    /// As jiff counts the weekdays of a month: 1 to 4, or -1 for the last.
    fn jiff(self) -> i8 {
        match self {
            Self::First => 1,
            Self::Second => 2,
            Self::Third => 3,
            Self::Fourth => 4,
            Self::Last => -1,
        }
    }
}

/// What a relative schedule counts in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unit {
    /// Days.
    Days,
    /// Weeks.
    Weeks,
    /// Calendar months; from the 31st, a month later is the last day of a shorter month.
    Months,
}

impl Unit {
    /// Every unit, shortest first.
    pub const ALL: [Self; 3] = [Self::Days, Self::Weeks, Self::Months];

    /// The name it is stored and sent under.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Days => "days",
            Self::Weeks => "weeks",
            Self::Months => "months",
        }
    }

    /// The unit called `name`, the inverse of [`Unit::name`].
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|unit| unit.name() == name)
    }
}

/// A set of weekdays.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct Weekdays(u8);

impl Weekdays {
    /// Monday to Friday.
    pub const WORKDAYS: Self = Self(0b001_1111);
    /// Saturday and Sunday.
    pub const WEEKEND: Self = Self(0b110_0000);

    /// The set of these weekdays.
    #[must_use]
    pub fn of(weekdays: impl IntoIterator<Item = Weekday>) -> Self {
        Self(weekdays.into_iter().fold(0, |bits, day| bits | bit(day)))
    }

    /// Whether the set has `weekday` in it.
    #[must_use]
    pub fn contains(self, weekday: Weekday) -> bool {
        self.0 & bit(weekday) != 0
    }

    /// Whether the set is empty.
    #[must_use]
    pub fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// The weekdays in the set, Monday first.
    pub fn iter(self) -> impl Iterator<Item = Weekday> {
        WEEK.into_iter().filter(move |&day| self.contains(day))
    }
}

/// The week, Monday first.
const WEEK: [Weekday; 7] = [
    Weekday::Monday,
    Weekday::Tuesday,
    Weekday::Wednesday,
    Weekday::Thursday,
    Weekday::Friday,
    Weekday::Saturday,
    Weekday::Sunday,
];

fn bit(weekday: Weekday) -> u8 {
    1 << weekday.to_monday_zero_offset()
}

/// The short name a weekday is stored under, such as `mon`.
#[must_use]
pub fn weekday_name(weekday: Weekday) -> &'static str {
    match weekday {
        Weekday::Monday => "mon",
        Weekday::Tuesday => "tue",
        Weekday::Wednesday => "wed",
        Weekday::Thursday => "thu",
        Weekday::Friday => "fri",
        Weekday::Saturday => "sat",
        Weekday::Sunday => "sun",
    }
}

fn weekday_from_name(name: &str) -> Option<Weekday> {
    WEEK.into_iter().find(|&day| weekday_name(day) == name)
}

/// Why a schedule can't be used.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum ScheduleError {
    /// It repeats after 0 or too many days, weeks, months or years.
    #[error("a schedule repeats after 1 to {MAX_EVERY} days, weeks, months or years")]
    Every,
    /// A weekly schedule has no weekdays.
    #[error("a weekly schedule needs at least one weekday")]
    NoWeekdays,
    /// A day of the month out of range.
    #[error("a day of the month is from 1 to 31")]
    Day,
    /// A yearly schedule on a day that isn't in its month.
    #[error("a yearly schedule needs a date that is in the calendar, such as 14 February")]
    Date,
}

impl Schedule {
    /// The schedule, if it can be used.
    ///
    /// # Errors
    ///
    /// Returns an error if it repeats after 0 or more than [`MAX_EVERY`] units, a weekly one has
    /// no weekdays, or a day isn't in its month.
    pub fn checked(self) -> Result<Self, ScheduleError> {
        let every = match self {
            Self::Days { every }
            | Self::Weeks { every, .. }
            | Self::MonthDay { every, .. }
            | Self::MonthWeekday { every, .. }
            | Self::Years { every, .. } => every,
            Self::After { count, .. } => count,
        };
        if !(1..=MAX_EVERY).contains(&every) {
            return Err(ScheduleError::Every);
        }
        match self {
            Self::Weeks { on, .. } if on.is_empty() => Err(ScheduleError::NoWeekdays),
            Self::MonthDay { day, .. } if !(1..=31).contains(&day) => Err(ScheduleError::Day),
            // 2024 is a leap year, so the 29th of February is a date
            Self::Years { month, day, .. } if Date::new(2024, month, day).is_err() => {
                Err(ScheduleError::Date)
            }
            _ => Ok(self),
        }
    }

    /// Whether the schedule is fixed rather than relative to the last time.
    #[must_use]
    pub fn is_fixed(self) -> bool {
        !matches!(self, Self::After { .. })
    }

    /// The day the next occurrence lands on, after an occurrence of the day `occurrence` was
    /// closed on `closed` (T14): on a fixed schedule the first scheduled day after both, and on a
    /// relative one the time after whichever is later.
    ///
    /// # Panics
    ///
    /// Panics if the schedule isn't [checked](Schedule::checked), such as a weekly one without
    /// weekdays.
    #[must_use]
    pub fn next(self, occurrence: Date, closed: Date) -> Date {
        let base = occurrence.max(closed);
        match self {
            Self::Days { every } => {
                let every = i64::from(every);
                let periods = days_apart(occurrence, base) / every + 1;
                occurrence.saturating_add((periods * every).days())
            }
            Self::Weeks { every, on } => {
                let every = i64::from(every);
                let anchor = monday(occurrence);
                let first = days_apart(anchor, monday(base)) / 7 / every;
                (first..=first + 1)
                    .flat_map(|period| {
                        let week = anchor.saturating_add((period * every).weeks());
                        on.iter().map(move |day| {
                            week.saturating_add(i64::from(day.to_monday_zero_offset()).days())
                        })
                    })
                    .find(|&date| date > base)
                    .expect("a weekly schedule has a weekday")
            }
            Self::MonthDay { every, .. } | Self::MonthWeekday { every, .. } => {
                let every = i64::from(every);
                let anchor = month_index(occurrence);
                let first = (month_index(base) - anchor) / every;
                (first..=first + 1)
                    .map(|period| self.in_month(anchor + period * every))
                    .find(|&date| date > base)
                    .expect("every month has the day")
            }
            Self::Years {
                every, month, day, ..
            } => {
                let every = i64::from(every);
                let anchor = i64::from(occurrence.year());
                let first = (i64::from(base.year()) - anchor) / every;
                (first..=first + 1)
                    .map(|period| in_year(anchor + period * every, month, day))
                    .find(|&date| date > base)
                    .expect("every year has the date")
            }
            Self::After { count, unit } => {
                let count = i64::from(count);
                match unit {
                    Unit::Days => base.saturating_add(count.days()),
                    Unit::Weeks => base.saturating_add(count.weeks()),
                    Unit::Months => base.saturating_add(count.months()),
                }
            }
        }
    }

    /// The first scheduled day on or after `date`, ignoring how many units apart the schedule
    /// is: the day a new recurring task's first occurrence lands on. On a relative schedule,
    /// `date` itself.
    ///
    /// # Panics
    ///
    /// Panics if the schedule isn't [checked](Schedule::checked), such as a weekly one without
    /// weekdays.
    #[must_use]
    pub fn first_from(self, date: Date) -> Date {
        match self {
            Self::Days { .. } | Self::After { .. } => date,
            Self::Weeks { on, .. } => (0..7)
                .map(|offset| date.saturating_add(offset.days()))
                .find(|day| on.contains(day.weekday()))
                .expect("a weekly schedule has a weekday"),
            Self::MonthDay { .. } | Self::MonthWeekday { .. } => {
                let month = month_index(date);
                let this = self.in_month(month);
                if this >= date {
                    this
                } else {
                    self.in_month(month + 1)
                }
            }
            Self::Years { month, day, .. } => {
                let year = i64::from(date.year());
                let this = in_year(year, month, day);
                if this >= date {
                    this
                } else {
                    in_year(year + 1, month, day)
                }
            }
        }
    }

    /// The last scheduled day on or before `date`, ignoring how many units apart the schedule
    /// is. On a relative schedule, `date` itself.
    ///
    /// # Panics
    ///
    /// Panics if the schedule isn't [checked](Schedule::checked), such as a weekly one without
    /// weekdays.
    #[must_use]
    pub fn last_until(self, date: Date) -> Date {
        match self {
            Self::Days { .. } | Self::After { .. } => date,
            Self::Weeks { on, .. } => (0..7)
                .map(|offset| date.saturating_sub(offset.days()))
                .find(|day| on.contains(day.weekday()))
                .expect("a weekly schedule has a weekday"),
            Self::MonthDay { .. } | Self::MonthWeekday { .. } => {
                let month = month_index(date);
                let this = self.in_month(month);
                if this <= date {
                    this
                } else {
                    self.in_month(month - 1)
                }
            }
            Self::Years { month, day, .. } => {
                let year = i64::from(date.year());
                let this = in_year(year, month, day);
                if this <= date {
                    this
                } else {
                    in_year(year - 1, month, day)
                }
            }
        }
    }

    /// The day of the first occurrence of a task that starts recurring on `today` without a
    /// start date (T12): the first scheduled day from today, or, if the task is due before that,
    /// the last scheduled day by its due day, so the deadline keeps a sensible offset from it.
    #[must_use]
    pub fn first_occurrence(self, today: Date, due: Option<Date>) -> Date {
        let first = self.first_from(today);
        match due {
            Some(due) if first > due => self.last_until(due),
            _ => first,
        }
    }

    /// The schedule's day in the month with this index (see [`month_index`]).
    fn in_month(self, index: i64) -> Date {
        let first = month_start(index);
        match self {
            Self::MonthDay { day, .. } => first
                .with()
                .day(day.min(first.days_in_month()))
                .build()
                .expect("the day is in the month"),
            Self::MonthWeekday { nth, weekday, .. } => first
                .nth_weekday_of_month(nth.jiff(), weekday)
                .expect("every month has four of each weekday"),
            _ => unreachable!("only monthly schedules land in a month"),
        }
    }

    /// The text the schedule is stored as, such as `weeks/1/mon,thu`; the inverse of
    /// [`Schedule::from_code`].
    #[must_use]
    pub fn code(self) -> String {
        match self {
            Self::Days { every } => format!("days/{every}"),
            Self::Weeks { every, on } => {
                let days: Vec<&str> = on.iter().map(weekday_name).collect();
                format!("weeks/{every}/{}", days.join(","))
            }
            Self::MonthDay { every, day } => format!("month_day/{every}/{day}"),
            Self::MonthWeekday {
                every,
                nth,
                weekday,
            } => format!(
                "month_weekday/{every}/{}/{}",
                nth.name(),
                weekday_name(weekday)
            ),
            Self::Years { every, month, day } => format!("years/{every}/{month}-{day}"),
            Self::After { count, unit } => format!("after/{count}/{}", unit.name()),
        }
    }

    /// The schedule stored as `code`, if it is one.
    #[must_use]
    pub fn from_code(code: &str) -> Option<Self> {
        let parts: Vec<&str> = code.split('/').collect();
        let number = |text: &str| text.parse::<u32>().ok();
        let schedule = match parts.as_slice() {
            ["days", every] => Self::Days {
                every: number(every)?,
            },
            ["weeks", every, days] => Self::Weeks {
                every: number(every)?,
                on: Weekdays::of(
                    days.split(',')
                        .map(weekday_from_name)
                        .collect::<Option<Vec<_>>>()?,
                ),
            },
            ["month_day", every, day] => Self::MonthDay {
                every: number(every)?,
                day: day.parse().ok()?,
            },
            ["month_weekday", every, nth, weekday] => Self::MonthWeekday {
                every: number(every)?,
                nth: Nth::from_name(nth)?,
                weekday: weekday_from_name(weekday)?,
            },
            ["years", every, date] => {
                let (month, day) = date.split_once('-')?;
                Self::Years {
                    every: number(every)?,
                    month: month.parse().ok()?,
                    day: day.parse().ok()?,
                }
            }
            ["after", count, unit] => Self::After {
                count: number(count)?,
                unit: Unit::from_name(unit)?,
            },
            _ => return None,
        };
        schedule.checked().ok()
    }
}

/// The days from `from` to `to`, fewer than 0 when `to` is earlier.
///
/// # Panics
///
/// Never: jiff can count the days between any two of its dates.
#[must_use]
pub fn days_apart(from: Date, to: Date) -> i64 {
    i64::from(
        from.until(to)
            .expect("dates are within jiff's range")
            .get_days(),
    )
}

/// The Monday of the week `date` is in.
fn monday(date: Date) -> Date {
    date.saturating_sub(i64::from(date.weekday().to_monday_zero_offset()).days())
}

/// A month counted from year 0, so months can be counted apart.
fn month_index(date: Date) -> i64 {
    i64::from(date.year()) * 12 + i64::from(date.month()) - 1
}

/// The first day of the month with this index.
fn month_start(index: i64) -> Date {
    let year = i16::try_from(index.div_euclid(12)).expect("within jiff's range");
    let month = i8::try_from(index.rem_euclid(12) + 1).expect("a month is 1 to 12");
    Date::new(year, month, 1).expect("the first of a month is a date")
}

/// The date in `year`, with the 29th of February on the 28th outside leap years.
fn in_year(year: i64, month: i8, day: i8) -> Date {
    let first = Date::new(i16::try_from(year).expect("within jiff's range"), month, 1)
        .expect("the first of a month is a date");
    first
        .with()
        .day(day.min(first.days_in_month()))
        .build()
        .expect("the day is in the month")
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;
    use proptest::prelude::*;

    use super::*;

    // 2026-11-02 is a Monday
    const MONDAY: Date = date(2026, 11, 2);

    fn weekly(on: &[Weekday]) -> Schedule {
        Schedule::Weeks {
            every: 1,
            on: Weekdays::of(on.iter().copied()),
        }
    }

    #[test]
    fn relative_schedules_count_from_the_day_it_was_closed() {
        let schedule = Schedule::After {
            count: 5,
            unit: Unit::Days,
        };
        // made on day 0, done on day 3, back on day 8
        let day = |n: i64| date(2026, 11, 1).saturating_add(n.days());
        assert_eq!(schedule.next(day(0), day(3)), day(8));
        let monthly = Schedule::After {
            count: 1,
            unit: Unit::Months,
        };
        assert_eq!(
            monthly.next(date(2026, 1, 2), date(2026, 1, 31)),
            date(2026, 2, 28)
        );
    }

    #[test]
    fn a_weekly_task_left_open_comes_back_once_after_it_is_closed() {
        let schedule = weekly(&[Weekday::Monday]);
        // left open for two weeks, closed on a Wednesday
        assert_eq!(
            schedule.next(MONDAY, date(2026, 11, 18)),
            date(2026, 11, 23)
        );
        // closed on its own Monday
        assert_eq!(schedule.next(MONDAY, MONDAY), date(2026, 11, 9));
    }

    #[test]
    fn closing_early_never_brings_the_next_one_forward() {
        let schedule = weekly(&[Weekday::Monday]);
        // the Monday task done on the Sunday before comes back a week after that Monday
        assert_eq!(
            schedule.next(date(2026, 11, 9), date(2026, 11, 8)),
            date(2026, 11, 16)
        );
    }

    #[test]
    fn fixed_schedules_keep_their_rhythm() {
        let fortnightly = Schedule::Weeks {
            every: 2,
            on: Weekdays::of([Weekday::Tuesday, Weekday::Thursday]),
        };
        let tuesday = date(2026, 11, 3);
        assert_eq!(fortnightly.next(tuesday, tuesday), date(2026, 11, 5));
        assert_eq!(
            fortnightly.next(date(2026, 11, 5), date(2026, 11, 5)),
            date(2026, 11, 17)
        );
        // left open into the week off, it waits for the next week on
        assert_eq!(
            fortnightly.next(date(2026, 11, 5), date(2026, 11, 12)),
            date(2026, 11, 17)
        );

        let every_three_days = Schedule::Days { every: 3 };
        assert_eq!(
            every_three_days.next(MONDAY, date(2026, 11, 7)),
            date(2026, 11, 8)
        );
        assert_eq!(every_three_days.next(MONDAY, MONDAY), date(2026, 11, 5));
    }

    #[test]
    fn monthly_schedules() {
        let on_the_31st = Schedule::MonthDay { every: 1, day: 31 };
        assert_eq!(
            on_the_31st.next(date(2026, 10, 31), date(2026, 10, 31)),
            date(2026, 11, 30)
        );
        assert_eq!(
            on_the_31st.next(date(2026, 11, 30), date(2026, 11, 30)),
            date(2026, 12, 31)
        );
        let quarterly = Schedule::MonthDay { every: 3, day: 1 };
        assert_eq!(
            quarterly.next(date(2026, 1, 1), date(2026, 5, 20)),
            date(2026, 7, 1)
        );

        let first_monday = Schedule::MonthWeekday {
            every: 1,
            nth: Nth::First,
            weekday: Weekday::Monday,
        };
        assert_eq!(first_monday.next(MONDAY, MONDAY), date(2026, 12, 7));
        let last_friday = Schedule::MonthWeekday {
            every: 1,
            nth: Nth::Last,
            weekday: Weekday::Friday,
        };
        assert_eq!(
            last_friday.next(date(2026, 10, 30), date(2026, 10, 30)),
            date(2026, 11, 27)
        );
    }

    #[test]
    fn yearly_schedules() {
        let valentines = Schedule::Years {
            every: 1,
            month: 2,
            day: 14,
        };
        assert_eq!(
            valentines.next(date(2026, 2, 14), date(2026, 3, 1)),
            date(2027, 2, 14)
        );
        let leap = Schedule::Years {
            every: 1,
            month: 2,
            day: 29,
        };
        assert_eq!(
            leap.next(date(2028, 2, 29), date(2028, 2, 29)),
            date(2029, 2, 28)
        );
    }

    #[test]
    fn first_occurrences() {
        let wednesday = date(2026, 10, 28);
        let mondays = weekly(&[Weekday::Monday]);
        assert_eq!(mondays.first_occurrence(wednesday, None), MONDAY);
        assert_eq!(mondays.first_occurrence(MONDAY, None), MONDAY);
        // due on Friday: this week's Monday, so the deadline stays 4 days after it
        assert_eq!(
            mondays.first_occurrence(wednesday, Some(date(2026, 10, 30))),
            date(2026, 10, 26)
        );
        let rent = Schedule::MonthDay { every: 1, day: 1 };
        assert_eq!(
            rent.first_occurrence(wednesday, Some(date(2026, 11, 5))),
            date(2026, 11, 1)
        );
        assert_eq!(
            rent.first_occurrence(date(2026, 11, 15), Some(date(2026, 11, 20))),
            date(2026, 11, 1)
        );
        let relative = Schedule::After {
            count: 5,
            unit: Unit::Days,
        };
        assert_eq!(relative.first_occurrence(wednesday, None), wednesday);
    }

    #[test]
    fn schedules_are_checked() {
        assert_eq!(
            Schedule::Days { every: 0 }.checked(),
            Err(ScheduleError::Every)
        );
        assert_eq!(
            Schedule::Weeks {
                every: 1,
                on: Weekdays::default()
            }
            .checked(),
            Err(ScheduleError::NoWeekdays)
        );
        assert_eq!(
            Schedule::MonthDay { every: 1, day: 32 }.checked(),
            Err(ScheduleError::Day)
        );
        assert_eq!(
            Schedule::Years {
                every: 1,
                month: 2,
                day: 30
            }
            .checked(),
            Err(ScheduleError::Date)
        );
    }

    #[test]
    fn codes_round_trip() {
        for schedule in [
            Schedule::Days { every: 5 },
            Schedule::Weeks {
                every: 2,
                on: Weekdays::of([Weekday::Tuesday, Weekday::Thursday]),
            },
            Schedule::MonthDay { every: 1, day: 31 },
            Schedule::MonthWeekday {
                every: 1,
                nth: Nth::Last,
                weekday: Weekday::Friday,
            },
            Schedule::Years {
                every: 1,
                month: 2,
                day: 14,
            },
            Schedule::After {
                count: 3,
                unit: Unit::Weeks,
            },
        ] {
            assert_eq!(Schedule::from_code(&schedule.code()), Some(schedule));
        }
        assert_eq!(
            weekly(&[Weekday::Thursday, Weekday::Monday]).code(),
            "weeks/1/mon,thu"
        );
        assert_eq!(Schedule::from_code("weeks/0/mon"), None);
        assert_eq!(Schedule::from_code("fortnightly"), None);
    }

    fn schedules() -> impl Strategy<Value = Schedule> {
        let every = 1..=12u32;
        let weekday = (0..7usize).prop_map(|index| WEEK[index]);
        prop_oneof![
            every.clone().prop_map(|every| Schedule::Days { every }),
            (every.clone(), 1..128u8).prop_map(|(every, bits)| Schedule::Weeks {
                every,
                on: Weekdays(bits),
            }),
            (every.clone(), 1..=31i8).prop_map(|(every, day)| Schedule::MonthDay { every, day }),
            (every.clone(), 0..5usize, weekday).prop_map(|(every, nth, weekday)| {
                Schedule::MonthWeekday {
                    every,
                    nth: Nth::ALL[nth],
                    weekday,
                }
            }),
            (every.clone(), 1..=12i8, 1..=28i8).prop_map(|(every, month, day)| Schedule::Years {
                every,
                month,
                day
            }),
            (every, 0..3usize).prop_map(|(count, unit)| Schedule::After {
                count,
                unit: Unit::ALL[unit],
            }),
        ]
    }

    proptest! {
        #[test]
        fn the_next_occurrence_is_after_both_days(
            schedule in schedules(),
            occurrence in 0..3000i64,
            closed in 0..3000i64,
        ) {
            let start = date(2024, 1, 1);
            let occurrence = schedule.first_from(start.saturating_add(occurrence.days()));
            let closed = start.saturating_add(closed.days());
            let next = schedule.next(occurrence, closed);
            prop_assert!(next > occurrence && next > closed);
            if schedule.is_fixed() {
                // it lands on the schedule, so the one after it follows the same rhythm
                prop_assert_eq!(schedule.first_from(next), next);
            }
        }
    }
}
