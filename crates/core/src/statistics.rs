//! Statistics: how the work went over time, counted by the week or the month (R1–R4).
//!
//! A task counts here by the days it was created and closed on, as the user's days divide
//! (S8); the caller turns its moments into those days and leaves out what doesn't count.

use jiff::ToSpan;
use jiff::civil::Date;

/// What the statistics count by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum By {
    /// Weeks from Monday to Sunday.
    Week,
    /// Calendar months.
    Month,
}

impl By {
    /// The first day of the week or month `day` is in.
    #[must_use]
    pub fn start_of(self, day: Date) -> Date {
        match self {
            Self::Week => {
                day.saturating_sub(i64::from(day.weekday().to_monday_zero_offset()).days())
            }
            Self::Month => day.first_of_month(),
        }
    }

    /// The first day of the week or month after the one starting on `start`.
    fn next(self, start: Date) -> Date {
        match self {
            Self::Week => start.saturating_add(1.week()),
            Self::Month => start.saturating_add(1.month()),
        }
    }
}

/// How far back the statistics go (R1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Period {
    /// This week and the three before it.
    Weeks4,
    /// This month and the two before it.
    Months3,
    /// This month and the eleven before it.
    Year,
    /// Back to the first task.
    All,
}

impl Period {
    /// The first day of the period that ends today. `All` starts on the day of `earliest`, the
    /// earliest day anything counted happened on, or today without one.
    #[must_use]
    pub fn first_day(self, today: Date, earliest: Option<Date>) -> Date {
        match self {
            Self::Weeks4 => By::Week.start_of(today).saturating_sub(3.weeks()),
            Self::Months3 => today.first_of_month().saturating_sub(2.months()),
            Self::Year => today.first_of_month().saturating_sub(11.months()),
            Self::All => earliest.map_or(today, |earliest| earliest.min(today)),
        }
    }
}

/// A week or a month of the statistics, its first and last day included.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Bucket {
    /// Its first day: a Monday or the first of a month.
    pub first: Date,
    /// Its last day: a Sunday or the last of a month, or today for the one that is still going.
    pub last: Date,
}

/// The weeks or months of `period`, oldest first, through the one today is in, which ends today.
/// The first is the whole week or month the period starts in.
#[must_use]
pub fn buckets(period: Period, by: By, today: Date, earliest: Option<Date>) -> Vec<Bucket> {
    let mut buckets = Vec::new();
    let mut first = by.start_of(period.first_day(today, earliest));
    while first <= today {
        let next = by.next(first);
        buckets.push(Bucket {
            first,
            last: next.saturating_sub(1.day()).min(today),
        });
        first = next;
    }
    buckets
}

/// How a task was closed (K1, T12).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// Done.
    Completed,
    /// Turned down.
    Rejected,
    /// An occurrence of a recurring task let pass.
    Skipped,
}

/// A task as the statistics count it: the day it was created and, once closed, the day and how.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Fact {
    /// The day it was created.
    pub created: Date,
    /// The day it was closed and how, while it is closed.
    pub closed: Option<(Date, Outcome)>,
}

impl Fact {
    /// Whether it was open at the end of `day`: created by then and not yet closed.
    fn is_open_after(&self, day: Date) -> bool {
        self.created <= day && self.closed.is_none_or(|(closed, _)| closed > day)
    }
}

/// What happened in a week or a month (R2, R3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tally {
    /// The week or month.
    pub bucket: Bucket,
    /// The tasks created in it.
    pub created: u32,
    /// The tasks completed in it.
    pub completed: u32,
    /// The tasks rejected in it.
    pub rejected: u32,
    /// The occurrences skipped in it.
    pub skipped: u32,
    /// The tasks open at its end, counted from every task however long ago it was created.
    pub open: u32,
}

/// What happened in each of `buckets`, from `facts`.
#[must_use]
pub fn tally(buckets: &[Bucket], facts: &[Fact]) -> Vec<Tally> {
    let within = |day: Date, bucket: &Bucket| bucket.first <= day && day <= bucket.last;
    let count = |n: usize| u32::try_from(n).unwrap_or(u32::MAX);
    buckets
        .iter()
        .map(|bucket| {
            let closed = |outcome: Outcome| {
                count(
                    facts
                        .iter()
                        .filter(|fact| {
                            fact.closed
                                .is_some_and(|(day, how)| how == outcome && within(day, bucket))
                        })
                        .count(),
                )
            };
            Tally {
                bucket: *bucket,
                created: count(
                    facts
                        .iter()
                        .filter(|fact| within(fact.created, bucket))
                        .count(),
                ),
                completed: closed(Outcome::Completed),
                rejected: closed(Outcome::Rejected),
                skipped: closed(Outcome::Skipped),
                open: count(
                    facts
                        .iter()
                        .filter(|fact| fact.is_open_after(bucket.last))
                        .count(),
                ),
            }
        })
        .collect()
}

/// The earliest day anything in `facts` happened on, where `Period::All` starts.
#[must_use]
pub fn earliest(facts: &[Fact]) -> Option<Date> {
    facts
        .iter()
        .flat_map(|fact| [Some(fact.created), fact.closed.map(|(day, _)| day)])
        .flatten()
        .min()
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;

    use super::*;

    /// Friday, 20 November 2026.
    const TODAY: Date = date(2026, 11, 20);

    fn firsts(buckets: &[Bucket]) -> Vec<Date> {
        buckets.iter().map(|bucket| bucket.first).collect()
    }

    #[test]
    fn four_weeks_are_this_week_and_the_three_before() {
        let weeks = buckets(Period::Weeks4, By::Week, TODAY, None);
        assert_eq!(
            firsts(&weeks),
            [
                date(2026, 10, 26),
                date(2026, 11, 2),
                date(2026, 11, 9),
                date(2026, 11, 16)
            ]
        );
        assert_eq!(weeks[0].last, date(2026, 11, 1));
        assert_eq!(weeks[3].last, TODAY, "this week ends today");
    }

    #[test]
    fn four_weeks_by_the_month_take_the_months_they_touch() {
        let months = buckets(Period::Weeks4, By::Month, TODAY, None);
        assert_eq!(firsts(&months), [date(2026, 10, 1), date(2026, 11, 1)]);
        assert_eq!(months[0].last, date(2026, 10, 31));
    }

    #[test]
    fn three_months_and_a_year_are_whole_months() {
        let months = buckets(Period::Months3, By::Month, TODAY, None);
        assert_eq!(
            firsts(&months),
            [date(2026, 9, 1), date(2026, 10, 1), date(2026, 11, 1)]
        );
        let year = buckets(Period::Year, By::Month, TODAY, None);
        assert_eq!(year.len(), 12);
        assert_eq!(year[0].first, date(2025, 12, 1));
        assert_eq!(year[2].last, date(2026, 2, 28));

        let weeks = buckets(Period::Months3, By::Week, TODAY, None);
        // 1 September is a Tuesday: the week it is in starts on 31 August
        assert_eq!(weeks[0].first, date(2026, 8, 31));
        assert_eq!(weeks.last().unwrap().first, date(2026, 11, 16));
    }

    #[test]
    fn everything_starts_with_the_earliest_day() {
        let facts = [
            Fact {
                created: date(2026, 10, 7),
                closed: None,
            },
            Fact {
                created: date(2026, 11, 3),
                closed: Some((date(2026, 11, 4), Outcome::Completed)),
            },
        ];
        let weeks = buckets(Period::All, By::Week, TODAY, earliest(&facts));
        assert_eq!(weeks[0].first, date(2026, 10, 5));
        assert_eq!(weeks.len(), 7);
        let nothing = buckets(Period::All, By::Month, TODAY, earliest(&[]));
        assert_eq!(firsts(&nothing), [date(2026, 11, 1)]);
    }

    #[test]
    fn a_tally_counts_each_outcome_and_what_stays_open() {
        let fact = |created, closed| Fact { created, closed };
        let facts = [
            // created long before the period and still open
            fact(date(2026, 1, 5), None),
            // created before the period, completed in its first week
            fact(
                date(2026, 10, 1),
                Some((date(2026, 10, 27), Outcome::Completed)),
            ),
            fact(
                date(2026, 11, 2),
                Some((date(2026, 11, 8), Outcome::Rejected)),
            ),
            fact(
                date(2026, 11, 9),
                Some((date(2026, 11, 9), Outcome::Skipped)),
            ),
            fact(date(2026, 11, 20), None),
        ];
        let weeks = buckets(Period::Weeks4, By::Week, TODAY, None);
        let tallies = tally(&weeks, &facts);
        let row = |tally: &Tally| {
            (
                tally.created,
                tally.completed,
                tally.rejected,
                tally.skipped,
                tally.open,
            )
        };
        assert_eq!(
            tallies.iter().map(row).collect::<Vec<_>>(),
            [
                (0, 1, 0, 0, 1),
                (1, 0, 1, 0, 1),
                (1, 0, 0, 1, 1),
                (1, 0, 0, 0, 2)
            ]
        );
    }
}
