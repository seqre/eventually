//! Free time: about how many minutes a day a user has for tasks (F1–F3). Deadline pressure
//! counts how many of a task's remaining minutes fit into the free time before its deadline
//! (`ranking`).

use jiff::civil::{Date, Weekday};

/// The most free time a day can have, in minutes.
pub const MINUTES_PER_DAY: i64 = 24 * 60;

/// A user's usual free time in a week, in minutes per day (F1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Week {
    /// The same every day.
    EveryDay(i64),
    /// One amount on weekdays, Monday to Friday, and another on Saturday and Sunday.
    WeekdaysAndWeekend {
        /// Minutes on each weekday.
        weekdays: i64,
        /// Minutes on each weekend day.
        weekend: i64,
    },
    /// Set for each day of the week, Monday first.
    PerWeekday([i64; 7]),
}

impl Week {
    /// The minutes on each day of the week, Monday first.
    #[must_use]
    pub fn days(self) -> [i64; 7] {
        match self {
            Self::EveryDay(minutes) => [minutes; 7],
            Self::WeekdaysAndWeekend { weekdays, weekend } => [
                weekdays, weekdays, weekdays, weekdays, weekdays, weekend, weekend,
            ],
            Self::PerWeekday(days) => days,
        }
    }

    /// The minutes on a day of the week.
    #[must_use]
    pub fn on(self, weekday: Weekday) -> i64 {
        self.days()[weekday_index(weekday)]
    }

    /// The minutes from `first` through `last`, both included; 0 when `last` is before `first`.
    fn between(self, first: Date, last: Date) -> i64 {
        let Some(count) = days_between(first, last) else {
            return 0;
        };
        let days = self.days();
        let full_weeks = count / 7;
        let start = weekday_index(first.weekday());
        let rest: i64 = (0..count % 7)
            .map(|offset| days[(start + usize::try_from(offset).unwrap_or(0)) % 7])
            .sum();
        full_weeks * days.iter().sum::<i64>() + rest
    }
}

/// Free time for specific dates instead of the usual, such as a vacation or a busy day (F2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Override {
    /// The first day.
    pub first: Date,
    /// The last day, the same as `first` for a single day.
    pub last: Date,
    /// The minutes on each of these days; 0 for none.
    pub minutes: i64,
}

/// A user's free time: the usual week and the dates that differ from it (F1, F2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FreeTime {
    week: Week,
    /// Sorted by their first day; they don't overlap.
    overrides: Vec<Override>,
    /// A day with minutes of it already used up, and how many.
    used: Option<(Date, i64)>,
}

/// Why free time isn't valid.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum FreeTimeError {
    /// A day has less than none or more than [`MINUTES_PER_DAY`].
    #[error("a day can have between 0 and 24 hours of free time")]
    OutOfRange,
    /// An override ends before it starts.
    #[error("the dates from {first} to {last} end before they start")]
    Backwards {
        /// The override's first day.
        first: Date,
        /// The override's last day.
        last: Date,
    },
    /// Two overrides cover the same date.
    #[error("two date overrides both cover {0}")]
    Overlap(Date),
}

impl FreeTime {
    /// Free time with the usual `week` and these overrides, in any order.
    ///
    /// # Errors
    ///
    /// Returns an error if a day has less than none or more than 24 hours, or an override ends
    /// before it starts or overlaps another.
    pub fn new(week: Week, mut overrides: Vec<Override>) -> Result<Self, FreeTimeError> {
        let in_range = |minutes: i64| (0..=MINUTES_PER_DAY).contains(&minutes);
        if !week.days().into_iter().all(in_range) {
            return Err(FreeTimeError::OutOfRange);
        }
        for date in &overrides {
            if !in_range(date.minutes) {
                return Err(FreeTimeError::OutOfRange);
            }
            if date.last < date.first {
                return Err(FreeTimeError::Backwards {
                    first: date.first,
                    last: date.last,
                });
            }
        }
        overrides.sort_by_key(|date| date.first);
        if let Some(pair) = overrides
            .windows(2)
            .find(|pair| pair[1].first <= pair[0].last)
        {
            return Err(FreeTimeError::Overlap(pair[1].first));
        }
        Ok(Self {
            week,
            overrides,
            used: None,
        })
    }

    /// The free time that is left once `minutes` of `date` are used up (F10).
    #[must_use]
    pub fn with_used(&self, date: Date, minutes: i64) -> Self {
        Self {
            used: Some((date, minutes.max(0))),
            ..self.clone()
        }
    }

    /// The usual week.
    #[must_use]
    pub fn week(&self) -> Week {
        self.week
    }

    /// The overrides, earliest first.
    #[must_use]
    pub fn overrides(&self) -> &[Override] {
        &self.overrides
    }

    /// The free minutes on `date`.
    #[must_use]
    pub fn on(&self, date: Date) -> i64 {
        let free = self.before_used(date);
        match self.used {
            Some((day, minutes)) if day == date => (free - minutes).max(0),
            _ => free,
        }
    }

    /// The free minutes on `date`, with none of them used up.
    fn before_used(&self, date: Date) -> i64 {
        self.overrides
            .iter()
            .find(|other| other.first <= date && date <= other.last)
            .map_or_else(|| self.week.on(date.weekday()), |other| other.minutes)
    }

    /// The free minutes from `first` through `last`, both included; 0 when `last` is before
    /// `first` (F3).
    #[must_use]
    pub fn between(&self, first: Date, last: Date) -> i64 {
        let usual = self.week.between(first, last);
        let overridden: i64 = self
            .overrides
            .iter()
            .filter_map(|other| {
                let from = other.first.max(first);
                let to = other.last.min(last);
                let count = days_between(from, to)?;
                Some(other.minutes * count - self.week.between(from, to))
            })
            .sum();
        let used = self
            .used
            .filter(|&(day, _)| first <= day && day <= last)
            .map_or(0, |(day, minutes)| minutes.min(self.before_used(day)));
        usual + overridden - used
    }
}

/// How many days there are from `first` through `last`, both included; `None` when `last` is
/// before `first`.
#[must_use]
pub fn days_between(first: Date, last: Date) -> Option<i64> {
    (first <= last).then(|| i64::from((last - first).get_days()) + 1)
}

fn weekday_index(weekday: Weekday) -> usize {
    usize::try_from(weekday.to_monday_zero_offset()).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use jiff::ToSpan;
    use jiff::civil::date;
    use proptest::prelude::*;

    use super::*;

    // 2026-10-26 is a Monday
    const MONDAY: Date = date(2026, 10, 26);

    #[test]
    fn the_usual_week() {
        let week = Week::WeekdaysAndWeekend {
            weekdays: 60,
            weekend: 300,
        };
        assert_eq!(week.on(Weekday::Friday), 60);
        assert_eq!(week.on(Weekday::Saturday), 300);
        let free = FreeTime::new(week, vec![]).unwrap();
        // Monday to Sunday, and then Monday again
        assert_eq!(free.between(MONDAY, MONDAY + 6.days()), 5 * 60 + 2 * 300);
        assert_eq!(
            free.between(MONDAY, MONDAY + 7.days()),
            5 * 60 + 2 * 300 + 60
        );
        assert_eq!(free.between(MONDAY + 5.days(), MONDAY + 5.days()), 300);
        assert_eq!(free.between(MONDAY + 1.days(), MONDAY), 0);
    }

    #[test]
    fn overrides_replace_the_usual_free_time() {
        let vacation = Override {
            first: MONDAY + 2.days(),
            last: MONDAY + 4.days(),
            minutes: 0,
        };
        let busy = Override {
            first: MONDAY,
            last: MONDAY,
            minutes: 30,
        };
        let free = FreeTime::new(Week::EveryDay(120), vec![vacation, busy]).unwrap();
        assert_eq!(free.overrides(), [busy, vacation]);
        assert_eq!(free.on(MONDAY), 30);
        assert_eq!(free.on(MONDAY + 3.days()), 0);
        assert_eq!(free.on(MONDAY + 5.days()), 120);
        // 30 + 120 + 0 + 0 + 0 + 120 + 120
        assert_eq!(free.between(MONDAY, MONDAY + 6.days()), 390);
        // only part of the vacation is in range
        assert_eq!(free.between(MONDAY + 4.days(), MONDAY + 5.days()), 120);
    }

    #[test]
    fn invalid_free_time() {
        let day = |first: Date, last: Date| Override {
            first,
            last,
            minutes: 60,
        };
        assert_eq!(
            FreeTime::new(Week::EveryDay(MINUTES_PER_DAY + 1), vec![]),
            Err(FreeTimeError::OutOfRange)
        );
        assert_eq!(
            FreeTime::new(Week::EveryDay(60), vec![day(MONDAY + 1.days(), MONDAY)]),
            Err(FreeTimeError::Backwards {
                first: MONDAY + 1.days(),
                last: MONDAY
            })
        );
        assert_eq!(
            FreeTime::new(
                Week::EveryDay(60),
                vec![
                    day(MONDAY + 2.days(), MONDAY + 3.days()),
                    day(MONDAY, MONDAY + 2.days())
                ]
            ),
            Err(FreeTimeError::Overlap(MONDAY + 2.days()))
        );
    }

    #[test]
    fn used_time_comes_off_its_day_only() {
        let free = FreeTime::new(Week::EveryDay(120), vec![]).unwrap();
        let left = free.with_used(MONDAY, 90);
        assert_eq!(left.on(MONDAY), 30);
        assert_eq!(left.on(MONDAY + 1.days()), 120);
        assert_eq!(left.between(MONDAY, MONDAY + 1.days()), 150);
        assert_eq!(left.between(MONDAY + 1.days(), MONDAY + 2.days()), 240);
        // never below none
        let spent = free.with_used(MONDAY, 200);
        assert_eq!(spent.on(MONDAY), 0);
        assert_eq!(spent.between(MONDAY, MONDAY + 1.days()), 120);
    }

    proptest! {
        /// Counting the free time of a range at once gives the same as adding up its days.
        #[test]
        fn between_is_the_sum_of_the_days(
            days in prop::array::uniform7(0..=MINUTES_PER_DAY),
            starts in prop::collection::vec((0..60_i64, 0..10_i64, 0..=MINUTES_PER_DAY), 0..4),
            from in 0..60_i64,
            length in 0..90_i64,
        ) {
            let mut overrides = Vec::new();
            let mut next = 0;
            for (gap, length, minutes) in starts {
                let first = MONDAY + (next + gap).days();
                overrides.push(Override { first, last: first + length.days(), minutes });
                next += gap + length + 1;
            }
            let free = FreeTime::new(Week::PerWeekday(days), overrides).unwrap();
            let first = MONDAY + from.days();
            let last = first + length.days();
            let summed: i64 = (0..=length).map(|offset| free.on(first + offset.days())).sum();
            prop_assert_eq!(free.between(first, last), summed);
            let left = free.with_used(first + (length / 2).days(), 90);
            let summed: i64 = (0..=length).map(|offset| left.on(first + offset.days())).sum();
            prop_assert_eq!(left.between(first, last), summed);
        }
    }
}
