//! Statistics: how the work went over time, counted by the week or the month (R1–R9).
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

/// A task's estimate in minutes (T1), the first one set on it and the one it has now (R5).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Estimate {
    /// The first estimate it was given, as the history of changes keeps it (H1).
    pub first: i64,
    /// The estimate it has now.
    pub current: i64,
}

/// A task as the statistics count it: the days it was created, could be started and was closed
/// on, its deadline, its estimate and the time logged on it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Fact {
    /// The day it was created.
    pub created: Date,
    /// The day it was closed and how, while it is closed.
    pub closed: Option<(Date, Outcome)>,
    /// Its start date (T8), the first day it could be worked on, if it has one.
    pub start: Option<Date>,
    /// The day of its deadline (T9), the last day of a soft one's window, if it has one.
    pub due: Option<Date>,
    /// Its estimate, if it has one.
    pub estimate: Option<Estimate>,
    /// The time logged on it, in minutes (T5).
    pub spent: i64,
    /// The effort still left on it, in minutes (T4); 0 without an estimate.
    pub remaining: i64,
}

impl Fact {
    /// A task created on `created` and closed as `closed` says, with nothing else known of it.
    #[must_use]
    pub fn new(created: Date, closed: Option<(Date, Outcome)>) -> Self {
        Self {
            created,
            closed,
            start: None,
            due: None,
            estimate: None,
            spent: 0,
            remaining: 0,
        }
    }

    /// Whether it was open at the end of `day`: created by then and not yet closed.
    fn is_open_after(&self, day: Date) -> bool {
        self.created <= day && self.closed.is_none_or(|(closed, _)| closed > day)
    }

    /// Whether it is open now.
    fn is_open(&self) -> bool {
        self.closed.is_none()
    }

    /// The day it was completed on, if it was.
    fn completed(&self) -> Option<Date> {
        match self.closed {
            Some((day, Outcome::Completed)) => Some(day),
            _ => None,
        }
    }

    /// The day its age counts from (R7): the day it was created, or its start date when that is
    /// later, since it couldn't be worked on before.
    fn waiting_since(&self) -> Date {
        self.start
            .map_or(self.created, |start| start.max(self.created))
    }

    /// The days from the day it could be worked on to `day`, none when `day` is before it.
    fn days_waited(&self, day: Date) -> Option<i32> {
        let since = self.waiting_since();
        (since <= day).then(|| (day - since).get_days())
    }
}

/// How the time logged on completed tasks compares with their estimate (R5): only tasks with an
/// estimate and some time logged count, since a task done without logging any says nothing.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Ratios {
    /// The tasks counted.
    pub tasks: u32,
    /// Those that took longer than their estimate.
    pub over: u32,
    /// The median of the time logged on each divided by its estimate; none without a task.
    pub median: Option<f64>,
}

/// [`Ratios`] against the first estimate and against the current one.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Estimates {
    /// Against the first estimate each task was given.
    pub first: Ratios,
    /// Against the estimate each has now.
    pub current: Ratios,
}

/// How long some tasks waited, in days (R7): the median and the average, since a few very old
/// tasks pull an average a long way.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Spread {
    /// The tasks counted.
    pub tasks: u32,
    /// The median; none without a task.
    pub median: Option<f64>,
    /// The average; none without a task.
    pub average: Option<f64>,
}

/// What happened in a week or a month (R2, R3, R5–R7).
#[derive(Debug, Clone, Copy, PartialEq)]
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
    /// The tasks with a deadline completed in it by their deadline (R8).
    pub on_time: u32,
    /// The tasks with a deadline completed in it after their deadline (R8).
    pub late: u32,
    /// How the time logged on the tasks completed in it compares with their estimates (R5).
    pub estimates: Estimates,
    /// How long the tasks completed in it took, from the day they could be worked on (R7).
    pub lifetime: Spread,
}

fn count(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

fn within(day: Date, first: Date, last: Date) -> bool {
    first <= day && day <= last
}

/// The median of `values`, none without any.
fn median(mut values: Vec<f64>) -> Option<f64> {
    values.sort_by(f64::total_cmp);
    let middle = values.len() / 2;
    match values.len() {
        0 => None,
        n if n % 2 == 1 => Some(values[middle]),
        _ => Some(f64::midpoint(values[middle - 1], values[middle])),
    }
}

#[expect(clippy::cast_precision_loss, reason = "a few thousand tasks")]
fn spread(values: Vec<f64>) -> Spread {
    let tasks = values.len();
    let average = (tasks > 0).then(|| values.iter().sum::<f64>() / tasks as f64);
    Spread {
        tasks: count(tasks),
        median: median(values),
        average,
    }
}

/// How the time logged on the completed tasks among `facts` compares with their estimates.
#[must_use]
pub fn estimates<'a>(facts: impl IntoIterator<Item = &'a Fact>) -> Estimates {
    #[expect(clippy::cast_precision_loss, reason = "minutes in a lifetime")]
    let ratio = |spent: i64, estimate: i64| spent as f64 / estimate as f64;
    let (mut first, mut current) = (Vec::new(), Vec::new());
    for fact in facts {
        if let (Some(_), Some(estimate)) = (fact.completed(), fact.estimate)
            && fact.spent > 0
        {
            if estimate.first > 0 {
                first.push(ratio(fact.spent, estimate.first));
            }
            if estimate.current > 0 {
                current.push(ratio(fact.spent, estimate.current));
            }
        }
    }
    let ratios = |ratios: Vec<f64>| Ratios {
        tasks: count(ratios.len()),
        over: count(ratios.iter().filter(|&&ratio| ratio > 1.0).count()),
        median: median(ratios),
    };
    Estimates {
        first: ratios(first),
        current: ratios(current),
    }
}

/// What happened in each of `buckets`, from `facts`.
#[must_use]
pub fn tally(buckets: &[Bucket], facts: &[Fact]) -> Vec<Tally> {
    buckets
        .iter()
        .map(|bucket| {
            let inside = |day: Date| within(day, bucket.first, bucket.last);
            let closed = |outcome: Outcome| {
                count(
                    facts
                        .iter()
                        .filter(|fact| {
                            fact.closed
                                .is_some_and(|(day, how)| how == outcome && inside(day))
                        })
                        .count(),
                )
            };
            let completed: Vec<&Fact> = facts
                .iter()
                .filter(|fact| fact.completed().is_some_and(inside))
                .collect();
            let met = |on_time: bool| {
                count(
                    completed
                        .iter()
                        .filter(|fact| {
                            fact.due.is_some_and(|due| {
                                fact.completed().is_some_and(|day| (day <= due) == on_time)
                            })
                        })
                        .count(),
                )
            };
            Tally {
                bucket: *bucket,
                created: count(facts.iter().filter(|fact| inside(fact.created)).count()),
                completed: count(completed.len()),
                rejected: closed(Outcome::Rejected),
                skipped: closed(Outcome::Skipped),
                open: count(
                    facts
                        .iter()
                        .filter(|fact| fact.is_open_after(bucket.last))
                        .count(),
                ),
                on_time: met(true),
                late: met(false),
                estimates: estimates(completed.iter().copied()),
                lifetime: spread(
                    completed
                        .iter()
                        // completed before the day it could start, it took no time at all
                        .map(|fact| {
                            fact.completed()
                                .and_then(|day| fact.days_waited(day))
                                .map_or(0.0, f64::from)
                        })
                        .collect(),
                ),
            }
        })
        .collect()
}

/// The upper ends of the bands of age the open tasks are counted in, in days (R7): under a
/// week, under four weeks, then under 3, 6 and 12 months, and a year or more.
pub const AGE_BANDS: [i32; 5] = [7, 28, 91, 182, 365];

/// How long the open tasks have waited (R7).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Age {
    /// Their median and average age, in days.
    pub spread: Spread,
    /// How many are in each band of [`AGE_BANDS`], the youngest first, and a year or more last.
    pub bands: [u32; AGE_BANDS.len() + 1],
}

/// How long the open tasks among `facts` have waited by `today`, from the day they could be
/// worked on (R7). A task that can't be worked on yet hasn't started waiting, so it doesn't count.
#[must_use]
pub fn age(facts: &[Fact], today: Date) -> Age {
    let days: Vec<i32> = facts
        .iter()
        .filter(|fact| fact.is_open())
        .filter_map(|fact| fact.days_waited(today))
        .collect();
    let mut bands = [0; AGE_BANDS.len() + 1];
    for &age in &days {
        let band = AGE_BANDS
            .iter()
            .position(|&end| age < end)
            .unwrap_or(AGE_BANDS.len());
        bands[band] += 1;
    }
    Age {
        spread: spread(days.into_iter().map(f64::from).collect()),
        bands,
    }
}

/// A category's figures, with those of the categories inside it (R6).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Totals {
    /// The tasks open now.
    pub open: u32,
    /// The effort left on them, in minutes.
    pub remaining: i64,
    /// The tasks completed from `first` to `last`.
    pub completed: u32,
    /// How the time logged on those compares with their estimates (R5).
    pub estimates: Estimates,
}

/// The figures of `facts` for the period from `first` to `last`.
#[must_use]
pub fn totals<'a>(facts: impl IntoIterator<Item = &'a Fact>, first: Date, last: Date) -> Totals {
    let mut totals = Totals::default();
    let mut completed = Vec::new();
    for fact in facts {
        if fact.is_open() {
            totals.open += 1;
            totals.remaining += fact.remaining;
        } else if fact.completed().is_some_and(|day| within(day, first, last)) {
            completed.push(fact);
        }
    }
    totals.completed = count(completed.len());
    totals.estimates = estimates(completed);
    totals
}

/// The tasks among `facts` completed on each day of the week from `first` to `last`, Monday
/// first (R9).
#[must_use]
pub fn completed_by_weekday(facts: &[Fact], first: Date, last: Date) -> [u32; 7] {
    let mut days = [0; 7];
    for day in facts.iter().filter_map(Fact::completed) {
        if within(day, first, last) {
            days[weekday(day)] += 1;
        }
    }
    days
}

/// Where `day`'s day of the week is in a week from Monday.
fn weekday(day: Date) -> usize {
    usize::try_from(day.weekday().to_monday_zero_offset()).unwrap_or(0)
}

/// The minutes logged on each day of the week from `first` to `last`, Monday first (R9), from
/// the day and minutes of each check-in.
#[must_use]
pub fn logged_by_weekday(
    check_ins: impl IntoIterator<Item = (Date, i64)>,
    first: Date,
    last: Date,
) -> [i64; 7] {
    let mut days = [0; 7];
    for (day, minutes) in check_ins {
        if within(day, first, last) {
            days[weekday(day)] += minutes;
        }
    }
    days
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
            Fact::new(date(2026, 10, 7), None),
            Fact::new(
                date(2026, 11, 3),
                Some((date(2026, 11, 4), Outcome::Completed)),
            ),
        ];
        let weeks = buckets(Period::All, By::Week, TODAY, earliest(&facts));
        assert_eq!(weeks[0].first, date(2026, 10, 5));
        assert_eq!(weeks.len(), 7);
        let nothing = buckets(Period::All, By::Month, TODAY, earliest(&[]));
        assert_eq!(firsts(&nothing), [date(2026, 11, 1)]);
    }

    #[test]
    fn a_tally_counts_each_outcome_and_what_stays_open() {
        let fact = Fact::new;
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

    fn completed(created: Date, day: Date) -> Fact {
        Fact::new(created, Some((day, Outcome::Completed)))
    }

    #[test]
    fn estimates_count_completed_tasks_with_time_logged() {
        let estimated = |first, current, spent| Fact {
            estimate: Some(Estimate { first, current }),
            spent,
            ..completed(date(2026, 11, 2), date(2026, 11, 3))
        };
        let facts = [
            // twice the first estimate, on the current one
            estimated(60, 120, 120),
            estimated(60, 60, 30),
            estimated(60, 60, 90),
            // nothing logged, so it says nothing
            estimated(60, 60, 0),
            // never estimated
            Fact {
                spent: 60,
                ..completed(date(2026, 11, 2), date(2026, 11, 3))
            },
            // still open
            Fact {
                closed: None,
                ..estimated(60, 60, 600)
            },
        ];
        let ratios = estimates(&facts);
        assert_eq!(
            ratios.current,
            Ratios {
                tasks: 3,
                over: 1,
                median: Some(1.0)
            }
        );
        assert_eq!(
            ratios.first,
            Ratios {
                tasks: 3,
                over: 2,
                median: Some(1.5)
            }
        );
        assert_eq!(estimates(&[]).first.median, None);
    }

    #[test]
    fn a_tally_tells_deadlines_met_and_how_long_tasks_took() {
        let facts = [
            Fact {
                due: Some(date(2026, 11, 18)),
                ..completed(date(2026, 11, 11), date(2026, 11, 18))
            },
            Fact {
                due: Some(date(2026, 11, 17)),
                ..completed(date(2026, 11, 16), date(2026, 11, 19))
            },
            // started a week after it was created: it took 2 days, not 9
            Fact {
                start: Some(date(2026, 11, 18)),
                ..completed(date(2026, 11, 11), date(2026, 11, 20))
            },
            // rejected after its deadline: neither met nor missed
            Fact {
                due: Some(date(2026, 11, 16)),
                ..Fact::new(
                    date(2026, 11, 9),
                    Some((date(2026, 11, 17), Outcome::Rejected)),
                )
            },
        ];
        let weeks = buckets(Period::Weeks4, By::Week, TODAY, None);
        let this_week = tally(&weeks, &facts)[3];
        assert_eq!((this_week.on_time, this_week.late), (1, 1));
        assert_eq!(
            this_week.lifetime,
            Spread {
                tasks: 3,
                median: Some(3.0),
                average: Some(4.0)
            }
        );
        assert_eq!(tally(&weeks, &facts)[0].lifetime.median, None);
    }

    #[test]
    fn age_counts_open_tasks_from_when_they_could_start() {
        let open = |created| Fact::new(created, None);
        let facts = [
            open(date(2026, 11, 18)),
            open(date(2026, 10, 1)),
            open(date(2025, 6, 1)),
            // waited from its start date
            Fact {
                start: Some(date(2026, 11, 19)),
                ..open(date(2026, 1, 1))
            },
            // can't be worked on yet
            Fact {
                start: Some(date(2026, 12, 1)),
                ..open(date(2026, 11, 1))
            },
            completed(date(2020, 1, 1), date(2026, 11, 1)),
        ];
        let age = age(&facts, TODAY);
        assert_eq!(age.bands, [2, 0, 1, 0, 0, 1]);
        assert_eq!(age.spread.tasks, 4);
        assert_eq!(age.spread.median, Some(26.0));
    }

    #[test]
    fn totals_add_up_what_is_open_and_what_was_completed() {
        let facts = [
            Fact {
                remaining: 90,
                ..Fact::new(date(2026, 11, 1), None)
            },
            Fact::new(date(2026, 11, 1), None),
            completed(date(2026, 11, 1), date(2026, 11, 10)),
            // before the period
            completed(date(2026, 9, 1), date(2026, 9, 10)),
        ];
        let totals = totals(&facts, date(2026, 11, 1), TODAY);
        assert_eq!(
            (totals.open, totals.remaining, totals.completed),
            (2, 90, 1)
        );
    }

    #[test]
    fn weekdays_count_from_monday() {
        let facts = [
            // a Monday, a Friday and a Friday before the period
            completed(date(2026, 11, 1), date(2026, 11, 16)),
            completed(date(2026, 11, 1), date(2026, 11, 20)),
            completed(date(2026, 10, 1), date(2026, 10, 2)),
        ];
        assert_eq!(
            completed_by_weekday(&facts, date(2026, 11, 1), TODAY),
            [1, 0, 0, 0, 1, 0, 0]
        );
        let logged = [(date(2026, 11, 15), 30), (date(2026, 11, 15), 15)];
        assert_eq!(
            logged_by_weekday(logged, date(2026, 11, 1), TODAY),
            [0, 0, 0, 0, 0, 0, 45]
        );
    }
}
