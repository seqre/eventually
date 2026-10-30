//! Pacing (F4, F5): the hours a day a task needs to be done by its deadline, compared with the
//! user's free time, the same for all of their tasks together, and the nudges when the hours
//! needed get close to or above the free time, or a big task hasn't moved for a while.

use jiff::civil::Date;

use crate::free_time::{FreeTime, days_between};

/// A user's limits for the pacing nudges (F5).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// The percentage of the free time from which the hours needed count as tight.
    pub tight_percent: u32,
    /// The least remaining effort, in minutes, a task needs to count as big.
    pub stalled_effort: i64,
    /// How many days without anything logged a big task has to go to count as stalled.
    pub stalled_days: i64,
    /// The least estimate, in minutes, a recurring task needs to get pacing nudges (F6).
    pub recurring_effort: i64,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            tight_percent: 80,
            stalled_effort: 8 * 60,
            stalled_days: 7,
            recurring_effort: 4 * 60,
        }
    }
}

/// How the hours needed compare with the free time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Status {
    /// Below the tight limit.
    OnTrack,
    /// At or above the tight limit, below all of the free time.
    Tight,
    /// All of the free time or more, or the deadline has passed with effort left.
    Over,
}

impl Status {
    /// The status of needing `needed` of `free` minutes; `free` is 0 when there is no free time
    /// or no day left.
    #[must_use]
    pub fn of(needed: i64, free: i64, limits: Limits) -> Self {
        if needed <= 0 {
            Self::OnTrack
        } else if needed >= free {
            Self::Over
        } else if needed * 100 >= free * i64::from(limits.tight_percent) {
            Self::Tight
        } else {
            Self::OnTrack
        }
    }
}

/// How a task with a deadline is paced (F4).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pacing {
    /// The remaining effort in minutes.
    pub remaining: i64,
    /// Days from today, or the start date if it's later, through the deadline; 0 once it has
    /// passed.
    pub days_left: i64,
    /// The free minutes in those days; `None` while the user hasn't set their free time.
    pub free: Option<i64>,
    /// How that compares; `None` without free time.
    pub status: Option<Status>,
}

impl Pacing {
    /// The pacing of a task with `remaining` minutes left, due on `due` and not started before
    /// `start`, on `today`.
    #[must_use]
    pub fn of(
        remaining: i64,
        start: Option<Date>,
        due: Date,
        today: Date,
        free_time: Option<&FreeTime>,
        limits: Limits,
    ) -> Self {
        let from = start.map_or(today, |start| start.max(today));
        let days_left = days_between(from, due).unwrap_or(0);
        let free = free_time.map(|free_time| free_time.between(from, due));
        Self {
            remaining,
            days_left,
            free,
            status: free.map(|free| Status::of(remaining, free, limits)),
        }
    }

    /// The minutes a day the task needs: its remaining effort spread over the days left, or all
    /// of it when none are.
    #[must_use]
    pub fn needed_per_day(&self) -> f64 {
        per_day(self.remaining, self.days_left)
    }

    /// The free minutes a day in the days left, on average.
    #[must_use]
    pub fn free_per_day(&self) -> Option<f64> {
        self.free.map(|free| per_day(free, self.days_left))
    }
}

#[expect(
    clippy::cast_precision_loss,
    reason = "minutes and days are far below 2^52"
)]
fn per_day(minutes: i64, days: i64) -> f64 {
    minutes as f64 / days.max(1) as f64
}

/// A stretch from today through a deadline, with everything due by then (F4).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stretch {
    /// Its last day: an upcoming deadline, or today for the tasks already overdue.
    pub until: Date,
    /// The days in it, today included.
    pub days: i64,
    /// The remaining minutes of the tasks due by its last day, overdue ones included.
    pub needed: i64,
    /// How many tasks those are.
    pub tasks: u32,
    /// The free minutes in it; `None` while the user hasn't set their free time.
    pub free: Option<i64>,
    /// How that compares; `None` without free time.
    pub status: Option<Status>,
}

impl Stretch {
    /// The minutes a day the stretch needs.
    #[must_use]
    pub fn needed_per_day(&self) -> f64 {
        per_day(self.needed, self.days)
    }

    /// The free minutes a day in the stretch, on average.
    #[must_use]
    pub fn free_per_day(&self) -> Option<f64> {
        self.free.map(|free| per_day(free, self.days))
    }
}

/// The tightest stretch of all of a user's tasks together (F4): for each upcoming deadline, the
/// remaining effort of everything due by then compared with the free time from today until then,
/// and the one that needs the largest share of it, the earliest of equal ones. Without free time,
/// the one that needs the most hours a day. `tasks` are the remaining minutes of each task and
/// the day it is due; `None` when there are none.
#[must_use]
pub fn tightest(
    tasks: &[(i64, Date)],
    today: Date,
    free_time: Option<&FreeTime>,
    limits: Limits,
) -> Option<Stretch> {
    let mut due: Vec<(i64, Date)> = tasks
        .iter()
        .map(|&(remaining, due)| (remaining, due.max(today)))
        .collect();
    due.sort_by_key(|&(_, due)| due);
    let mut tightest: Option<Stretch> = None;
    let mut needed = 0;
    for (index, &(remaining, until)) in due.iter().enumerate() {
        needed += remaining;
        // every task due on the same day goes into one stretch
        if due.get(index + 1).is_some_and(|&(_, next)| next == until) {
            continue;
        }
        let free = free_time.map(|free_time| free_time.between(today, until));
        let stretch = Stretch {
            until,
            days: days_between(today, until).unwrap_or(1),
            needed,
            tasks: u32::try_from(index + 1).unwrap_or(u32::MAX),
            free,
            status: free.map(|free| Status::of(needed, free, limits)),
        };
        if tightest.is_none_or(|tightest| tighter(&stretch, &tightest)) {
            tightest = Some(stretch);
        }
    }
    tightest
}

/// Whether stretch `a`, which ends later, is tighter than `b`.
fn tighter(a: &Stretch, b: &Stretch) -> bool {
    match (a.free, b.free) {
        // compares a.needed / a.free with b.needed / b.free without dividing by 0
        (Some(a_free), Some(b_free)) => {
            i128::from(a.needed) * i128::from(b_free) > i128::from(b.needed) * i128::from(a_free)
        }
        _ => i128::from(a.needed) * i128::from(b.days) > i128::from(b.needed) * i128::from(a.days),
    }
}

/// A day of a user's plan (F4): their free time on it and the share of each task's remaining
/// effort that falls on it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Day<T> {
    /// The day.
    pub date: Date,
    /// The free minutes on it; `None` while the user hasn't set their free time.
    pub free: Option<i64>,
    /// The minutes of each task that fall on it, for the tasks with any, in the order given.
    pub shares: Vec<(T, i64)>,
}

impl<T> Day<T> {
    /// The minutes of all tasks on the day.
    #[must_use]
    pub fn planned(&self) -> i64 {
        self.shares.iter().map(|&(_, minutes)| minutes).sum()
    }
}

/// A task to spread over its days in a plan.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Planned<T> {
    /// What the task is known by.
    pub id: T,
    /// The remaining effort in minutes.
    pub remaining: i64,
    /// The earliest day it can be worked on; `None` for any day.
    pub start: Option<Date>,
    /// The day it is due by.
    pub due: Date,
}

/// The plan for `count` days from today (F4): each task's remaining effort spread over the days
/// from today, or its start date, through its due date, in proportion to the free time on each
/// of them. A task already overdue falls on today, and a task without any free time in its days,
/// or every task while the user hasn't set their free time, is spread evenly over them.
#[must_use]
pub fn plan<T: Copy>(
    tasks: &[Planned<T>],
    today: Date,
    count: i64,
    free_time: Option<&FreeTime>,
) -> Vec<Day<T>> {
    let mut days: Vec<Day<T>> = (0..count.max(0))
        .map(|offset| {
            let date = today.saturating_add(jiff::Span::new().days(offset));
            Day {
                date,
                free: free_time.map(|free_time| free_time.on(date)),
                shares: Vec::new(),
            }
        })
        .collect();
    for task in tasks.iter().filter(|task| task.remaining > 0) {
        let first = task.start.map_or(today, |start| start.max(today));
        let last = task.due.max(first);
        let total_free = free_time.map_or(0, |free_time| free_time.between(first, last));
        let total_days = days_between(first, last).unwrap_or(1);
        // the part of the task's days through `date`, as a numerator over `whole`
        let through = |date: Date| match free_time {
            Some(free_time) if total_free > 0 => free_time.between(first, date),
            _ => days_between(first, date).unwrap_or(0),
        };
        let whole = if total_free > 0 {
            total_free
        } else {
            total_days
        };
        // rounding the running total keeps the shares adding up to the remaining effort
        let share_through = |date: Date| {
            let part = i128::from(task.remaining) * i128::from(through(date)) / i128::from(whole);
            i64::try_from(part).unwrap_or(i64::MAX)
        };
        for day in days
            .iter_mut()
            .filter(|day| first <= day.date && day.date <= last)
        {
            let before = share_through(day.date.saturating_sub(jiff::Span::new().days(1)));
            let minutes = share_through(day.date) - before;
            if minutes > 0 {
                day.shares.push((task.id, minutes));
            }
        }
    }
    days
}

/// Whether a task with `remaining` minutes left and nothing logged for `idle_days` counts as
/// stalled (F5).
#[must_use]
pub fn is_stalled(remaining: i64, idle_days: i64, limits: Limits) -> bool {
    remaining > 0 && remaining >= limits.stalled_effort && idle_days >= limits.stalled_days
}

#[cfg(test)]
mod tests {
    use jiff::ToSpan;
    use jiff::civil::date;

    use super::*;
    use crate::free_time::{Override, Week};

    // 2026-10-28 is a Wednesday
    const TODAY: Date = date(2026, 10, 28);

    fn hours(hours: i64) -> i64 {
        hours * 60
    }

    fn every_day(minutes: i64) -> FreeTime {
        FreeTime::new(Week::EveryDay(minutes), vec![]).unwrap()
    }

    #[test]
    fn statuses() {
        let limits = Limits::default();
        assert_eq!(Status::of(hours(7), hours(10), limits), Status::OnTrack);
        assert_eq!(Status::of(hours(8), hours(10), limits), Status::Tight);
        assert_eq!(Status::of(hours(10), hours(10), limits), Status::Over);
        assert_eq!(Status::of(1, 0, limits), Status::Over);
        assert_eq!(Status::of(0, 0, limits), Status::OnTrack);
    }

    #[test]
    fn a_task_needs_its_remaining_effort_spread_over_the_days_left() {
        // the F5 example: 24 h left, 12 days to the deadline, about 3 h a day free
        let free = every_day(hours(3));
        let due = TODAY + 11.days();
        let pacing = Pacing::of(hours(24), None, due, TODAY, Some(&free), Limits::default());
        assert_eq!(pacing.days_left, 12);
        assert!((pacing.needed_per_day() - 120.0).abs() < 1e-9);
        assert_eq!(pacing.free, Some(hours(36)));
        assert_eq!(pacing.free_per_day(), Some(180.0));
        assert_eq!(pacing.status, Some(Status::OnTrack));

        // from its start date, and without free time
        let start = TODAY + 5.days();
        let later = Pacing::of(hours(24), Some(start), due, TODAY, None, Limits::default());
        assert_eq!(later.days_left, 7);
        assert_eq!(later.status, None);

        // once the deadline has passed it needs everything now
        let overdue = Pacing::of(
            hours(3),
            None,
            TODAY - 2.days(),
            TODAY,
            Some(&free),
            Limits::default(),
        );
        assert_eq!(overdue.days_left, 0);
        assert!((overdue.needed_per_day() - 180.0).abs() < 1e-9);
        assert_eq!(overdue.status, Some(Status::Over));
    }

    #[test]
    fn the_tightest_stretch() {
        let free = every_day(hours(4));
        let limits = Limits::default();
        let tasks = [
            // 10 h by Friday: 10 of 12 free hours
            (hours(6), TODAY + 2.days()),
            (hours(4), TODAY + 2.days()),
            // 22 h by next Wednesday: 22 of 32
            (hours(12), TODAY + 7.days()),
        ];
        let stretch = tightest(&tasks, TODAY, Some(&free), limits).unwrap();
        assert_eq!(stretch.until, TODAY + 2.days());
        assert_eq!(
            (stretch.days, stretch.needed, stretch.tasks),
            (3, hours(10), 2)
        );
        assert_eq!(stretch.free, Some(hours(12)));
        assert_eq!(stretch.status, Some(Status::Tight));

        // a vacation before next Wednesday makes that stretch the tighter one
        let vacation = Override {
            first: TODAY + 3.days(),
            last: TODAY + 6.days(),
            minutes: 0,
        };
        let away = FreeTime::new(Week::EveryDay(hours(4)), vec![vacation]).unwrap();
        let stretch = tightest(&tasks, TODAY, Some(&away), limits).unwrap();
        assert_eq!(stretch.until, TODAY + 7.days());
        assert_eq!(stretch.free, Some(hours(16)));
        assert_eq!(stretch.status, Some(Status::Over));

        // overdue tasks count from today
        let overdue = [(hours(2), TODAY - 3.days())];
        let stretch = tightest(&overdue, TODAY, Some(&free), limits).unwrap();
        assert_eq!((stretch.until, stretch.days), (TODAY, 1));
        assert_eq!(stretch.status, Some(Status::OnTrack));

        assert_eq!(tightest(&[], TODAY, Some(&free), limits), None);
    }

    #[test]
    fn without_free_time_the_most_hours_a_day() {
        let tasks = [(hours(3), TODAY), (hours(10), TODAY + 1.days())];
        let stretch = tightest(&tasks, TODAY, None, Limits::default()).unwrap();
        // 13 h over 2 days is more a day than 3 h over 1
        assert_eq!(stretch.until, TODAY + 1.days());
        assert_eq!(stretch.status, None);
    }

    #[test]
    fn a_plan_spreads_tasks_by_free_time() {
        // two hours on weekdays, five at the weekend; Saturday is the 31st
        let week = Week::WeekdaysAndWeekend {
            weekdays: hours(2),
            weekend: hours(5),
        };
        let free = FreeTime::new(week, vec![]).unwrap();
        let tasks = [
            // 9 h through Saturday: 2 + 2 + 2 + 5 = 11 free hours
            Planned {
                id: 1,
                remaining: hours(9),
                start: None,
                due: TODAY + 3.days(),
            },
            // overdue: all of it today
            Planned {
                id: 2,
                remaining: 30,
                start: None,
                due: TODAY - 1.days(),
            },
            // starts on Saturday, due on Sunday
            Planned {
                id: 3,
                remaining: hours(2),
                start: Some(TODAY + 3.days()),
                due: TODAY + 4.days(),
            },
        ];
        let days = plan(&tasks, TODAY, 5, Some(&free));
        assert_eq!(days.len(), 5);
        assert_eq!(days[0].free, Some(hours(2)));
        let shares = |id| -> Vec<i64> {
            days.iter()
                .map(|day| {
                    day.shares
                        .iter()
                        .find(|&&(task, _)| task == id)
                        .map_or(0, |&(_, minutes)| minutes)
                })
                .collect()
        };
        // 9 h × 2/11 a weekday and 9 h × 5/11 on Saturday, adding up to 9 h
        assert_eq!(shares(1), [98, 98, 98, 246, 0]);
        assert_eq!(shares(1).iter().sum::<i64>(), hours(9));
        assert_eq!(shares(2), [30, 0, 0, 0, 0]);
        assert_eq!(shares(3), [0, 0, 0, 60, 60]);
        assert_eq!(days[0].planned(), 128);

        // without free time, evenly over the days
        let days = plan(&tasks[..1], TODAY, 2, None);
        assert_eq!(days[0].free, None);
        assert_eq!(days[0].shares, [(1, 135)]);
    }

    #[test]
    fn big_tasks_stall() {
        let limits = Limits::default();
        assert!(is_stalled(hours(8), 7, limits));
        assert!(!is_stalled(hours(8), 6, limits));
        assert!(!is_stalled(hours(7), 30, limits));
    }
}
