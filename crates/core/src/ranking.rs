//! Ranking with explanations (P1–P8): tasks with a deadline by deadline pressure, and tasks
//! without one by merging the categories' orders. Every ranking is computed when a list is read,
//! for the user reading it, and says why a task is where it is (P6).

use std::cmp::Ordering;
use std::collections::VecDeque;

use jiff::Timestamp;
use jiff::civil::Date;

use crate::free_time::{FreeTime, days_between};

/// The named ranking weights, one set for the whole server (P4, P5).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Weights {
    /// How much deadline pressure counts.
    pub deadline_pressure: f64,
    /// How many times more a hard deadline's pressure counts than a soft one's (P2).
    pub hard_deadline: f64,
    /// How much each task a task unblocks counts.
    pub unblocking: f64,
}

impl Default for Weights {
    fn default() -> Self {
        Self {
            deadline_pressure: 1.0,
            hard_deadline: 1.5,
            unblocking: 0.25,
        }
    }
}

/// What a task's remaining effort is compared with (P3).
#[derive(Debug, Clone, Copy)]
pub enum Capacity<'a> {
    /// The free time of the user the list is for: in their private categories, or in Next up.
    FreeTime(&'a FreeTime),
    /// The calendar days left: in a shared category, or for a user who hasn't set their free
    /// time.
    Calendar,
}

/// A task with a deadline, as ranking sees it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeadlineTask {
    /// The day that counts as the deadline.
    pub due: Date,
    /// Whether the deadline is hard (P2).
    pub hard: bool,
    /// The earliest day the task can be worked on (T8).
    pub start: Option<Date>,
    /// The remaining effort in minutes; `None` for an unestimated task.
    pub remaining: Option<i64>,
    /// How many tasks it unblocks.
    pub unblocks: u32,
}

/// How urgent a task with a deadline is (P1).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Urgency {
    /// The deadline has passed.
    Overdue {
        /// Days since the due date.
        days: i64,
    },
    /// There's effort left but no free time before the deadline.
    NoFreeTime {
        /// The remaining effort in minutes.
        remaining: i64,
        /// Days from today, or the start date if it's later, through the due date.
        days_left: i64,
    },
    /// The share of the time left that the remaining effort needs.
    Pressure {
        /// The remaining effort in minutes.
        remaining: i64,
        /// Days from today, or the start date if it's later, through the due date.
        days_left: i64,
        /// The free minutes in those days; `None` when the calendar days are counted instead.
        free: Option<i64>,
        /// The remaining effort divided by the free time in those days, or, counting calendar
        /// days, the hours a day it needs.
        pressure: f64,
    },
    /// The task has no estimate, so it ranks after the estimated ones, by its due date.
    Unestimated {
        /// Days from today, or the start date if it's later, through the due date.
        days_left: i64,
    },
}

/// Why a task with a deadline is where it is in a list (P6).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Why {
    /// How urgent it is.
    pub urgency: Urgency,
    /// Whether its deadline is hard, which weighs its pressure more (P2).
    pub hard: bool,
    /// How many tasks it unblocks.
    pub unblocks: u32,
    /// What the list is sorted by within the urgency's kind, higher first: the weighted pressure
    /// and tasks unblocked.
    pub score: f64,
}

impl Why {
    /// Why the task ranks where it does, on `today`.
    #[must_use]
    pub fn of(task: DeadlineTask, today: Date, capacity: Capacity<'_>, weights: Weights) -> Self {
        let unblocking = weights.unblocking * f64::from(task.unblocks);
        let why = |urgency, score| Self {
            urgency,
            hard: task.hard,
            unblocks: task.unblocks,
            score,
        };
        if task.due < today {
            let days = days_between(task.due, today).map_or(0, |days| days - 1);
            return why(Urgency::Overdue { days }, unblocking);
        }
        let from = task.start.map_or(today, |start| start.max(today));
        let days_left = days_between(from, task.due).unwrap_or(0);
        let Some(remaining) = task.remaining else {
            return why(Urgency::Unestimated { days_left }, unblocking);
        };
        #[expect(clippy::cast_precision_loss, reason = "minutes are far below 2^52")]
        let (free, pressure) = match capacity {
            Capacity::FreeTime(free_time) => {
                let free = free_time.between(from, task.due);
                if free == 0 && remaining > 0 {
                    return why(
                        Urgency::NoFreeTime {
                            remaining,
                            days_left,
                        },
                        unblocking,
                    );
                }
                let pressure = if remaining == 0 {
                    0.0
                } else {
                    remaining as f64 / free as f64
                };
                (Some(free), pressure)
            }
            Capacity::Calendar if days_left == 0 && remaining > 0 => {
                return why(
                    Urgency::NoFreeTime {
                        remaining,
                        days_left,
                    },
                    unblocking,
                );
            }
            Capacity::Calendar if remaining == 0 => (None, 0.0),
            Capacity::Calendar => (None, remaining as f64 / 60.0 / days_left as f64),
        };
        let hard = if task.hard {
            weights.hard_deadline
        } else {
            1.0
        };
        why(
            Urgency::Pressure {
                remaining,
                days_left,
                free,
                pressure,
            },
            weights.deadline_pressure * pressure * hard + unblocking,
        )
    }

    /// The order of two tasks in a list: overdue ones first, the longest overdue first; then
    /// those without free time left, the soonest due first; then the rest by score; and the
    /// unestimated ones last, the soonest due first. Within the same score the sooner due date
    /// goes first, and then a hard deadline.
    #[must_use]
    pub fn cmp_rank(&self, other: &Self) -> Ordering {
        let kind = |why: &Self| match why.urgency {
            Urgency::Overdue { .. } => 0,
            Urgency::NoFreeTime { .. } => 1,
            Urgency::Pressure { .. } => 2,
            Urgency::Unestimated { .. } => 3,
        };
        // further from now is later: more days left, or fewer days overdue
        let distance = |why: &Self| match why.urgency {
            Urgency::Overdue { days } => -days,
            Urgency::NoFreeTime { days_left, .. }
            | Urgency::Pressure { days_left, .. }
            | Urgency::Unestimated { days_left } => days_left,
        };
        kind(self)
            .cmp(&kind(other))
            .then_with(|| other.score.total_cmp(&self.score))
            .then_with(|| distance(self).cmp(&distance(other)))
            .then_with(|| other.hard.cmp(&self.hard))
    }
}

/// A task without a deadline, as Whenever sees it (P8).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Placed {
    /// Where its category is in the user's category tree, so equal ranks from different
    /// categories always come in the same order.
    pub category: usize,
    /// Its rank in its category's order; `None` for a task in Unranked.
    pub rank: Option<u32>,
    /// When it went into Unranked, for a task there.
    pub unranked_since: Timestamp,
    /// How many tasks it unblocks.
    pub unblocks: u32,
}

/// Whenever (P8): merges the lists of tasks without a deadline of several categories, each in
/// its category's order with Unranked tasks last, into one list. Every category keeps its order.
/// The ordered tasks of every category come first: of the tasks next in line in each category,
/// the one that unblocks more goes first, then the one with the better rank, then the one whose
/// category comes first. The Unranked tasks follow the same way, the longest waiting first.
#[must_use]
pub fn whenever<T>(lists: Vec<Vec<(T, Placed)>>) -> Vec<(T, Placed)> {
    let mut ordered = Vec::with_capacity(lists.len());
    let mut unranked = Vec::with_capacity(lists.len());
    for list in lists {
        let (placed, waiting): (VecDeque<_>, VecDeque<_>) =
            list.into_iter().partition(|(_, task)| task.rank.is_some());
        ordered.push(placed);
        unranked.push(waiting);
    }
    let mut merged = merge(ordered, |a, b| {
        b.unblocks
            .cmp(&a.unblocks)
            .then(a.rank.cmp(&b.rank))
            .then(a.category.cmp(&b.category))
    });
    merged.extend(merge(unranked, |a, b| {
        b.unblocks
            .cmp(&a.unblocks)
            .then(a.unranked_since.cmp(&b.unranked_since))
            .then(a.category.cmp(&b.category))
    }));
    merged
}

/// Merges queues, each already in order, by taking the best of their first tasks each time.
fn merge<T>(
    mut queues: Vec<VecDeque<(T, Placed)>>,
    better: impl Fn(&Placed, &Placed) -> Ordering,
) -> Vec<(T, Placed)> {
    let mut merged = Vec::with_capacity(queues.iter().map(VecDeque::len).sum());
    loop {
        let best = queues
            .iter()
            .enumerate()
            .filter_map(|(index, queue)| queue.front().map(|(_, task)| (index, task)))
            .min_by(|(_, a), (_, b)| better(a, b))
            .map(|(index, _)| index);
        let Some(index) = best else {
            return merged;
        };
        merged.extend(queues[index].pop_front());
    }
}

#[cfg(test)]
mod tests {
    use jiff::ToSpan;
    use jiff::civil::date;

    use super::*;
    use crate::free_time::{Override, Week};

    const TODAY: Date = date(2026, 10, 28);

    fn task(due_in: i64, hard: bool, remaining: Option<i64>) -> DeadlineTask {
        DeadlineTask {
            due: TODAY + due_in.days(),
            hard,
            start: None,
            remaining,
            unblocks: 0,
        }
    }

    fn two_hours() -> FreeTime {
        FreeTime::new(Week::EveryDay(120), vec![]).unwrap()
    }

    fn why(task: DeadlineTask) -> Why {
        Why::of(
            task,
            TODAY,
            Capacity::FreeTime(&two_hours()),
            Weights::default(),
        )
    }

    #[test]
    fn a_big_task_due_in_a_week_beats_a_small_one_due_in_two_days() {
        // with 2 h a day, the M4a scenario: due in a week means 7 days, today included
        let big = why(task(6, false, Some(40 * 60)));
        let small = why(task(1, false, Some(5)));
        assert_eq!(
            big.urgency,
            Urgency::Pressure {
                remaining: 40 * 60,
                days_left: 7,
                free: Some(7 * 120),
                pressure: 40.0 / 14.0,
            }
        );
        assert_eq!(big.cmp_rank(&small), Ordering::Less);
    }

    #[test]
    fn hard_deadlines_weigh_more() {
        let hard = why(task(6, true, Some(120)));
        let soft = why(task(6, false, Some(120)));
        assert!((hard.score - 1.5 * soft.score).abs() < 1e-9);
        assert_eq!(hard.cmp_rank(&soft), Ordering::Less);
    }

    #[test]
    fn free_time_counts_from_the_start_date() {
        let mut later = task(6, false, Some(120));
        later.start = Some(TODAY + 4.days());
        let Urgency::Pressure {
            days_left, free, ..
        } = why(later).urgency
        else {
            panic!("expected pressure");
        };
        assert_eq!((days_left, free), (3, Some(360)));
    }

    #[test]
    fn overdue_and_out_of_time_tasks_go_first_and_unestimated_ones_last() {
        let vacation = FreeTime::new(
            Week::EveryDay(120),
            vec![Override {
                first: TODAY,
                last: TODAY + 2.days(),
                minutes: 0,
            }],
        )
        .unwrap();
        let rank = |task| {
            Why::of(
                task,
                TODAY,
                Capacity::FreeTime(&vacation),
                Weights::default(),
            )
        };
        let overdue = rank(task(-2, false, Some(5)));
        let no_time = rank(task(2, false, Some(5)));
        let pressed = rank(task(10, true, Some(20 * 60)));
        let unestimated = rank(task(1, true, None));
        assert_eq!(overdue.urgency, Urgency::Overdue { days: 2 });
        assert_eq!(
            no_time.urgency,
            Urgency::NoFreeTime {
                remaining: 5,
                days_left: 3
            }
        );
        assert_eq!(unestimated.urgency, Urgency::Unestimated { days_left: 2 });
        let mut list = [unestimated, pressed, no_time, overdue];
        list.sort_by(Why::cmp_rank);
        assert_eq!(list, [overdue, no_time, pressed, unestimated]);
    }

    #[test]
    fn without_free_time_calendar_days_count() {
        let why = Why::of(
            task(6, false, Some(7 * 60)),
            TODAY,
            Capacity::Calendar,
            Weights::default(),
        );
        assert_eq!(
            why.urgency,
            Urgency::Pressure {
                remaining: 7 * 60,
                days_left: 7,
                free: None,
                pressure: 1.0,
            }
        );
    }

    #[test]
    fn a_finished_estimate_has_no_pressure() {
        let done = why(task(0, true, Some(0)));
        assert!(done.score.abs() < f64::EPSILON);
        assert!(
            matches!(done.urgency, Urgency::Pressure { pressure, .. } if pressure.abs() < f64::EPSILON)
        );
    }

    fn placed(category: usize, rank: Option<u32>, since: i64) -> (&'static str, Placed) {
        let name = match (category, rank, since) {
            (0, Some(1), _) => "a1",
            (0, Some(2), _) => "a2",
            (0, Some(3), _) => "a3",
            (0, None, _) => "a?",
            (1, Some(1), _) => "b1",
            (1, None, 1) => "b?1",
            (1, None, _) => "b?2",
            _ => "c1",
        };
        (
            name,
            Placed {
                category,
                rank,
                unranked_since: Timestamp::from_second(since).unwrap(),
                unblocks: 0,
            },
        )
    }

    #[test]
    fn whenever_interleaves_the_orders_and_puts_unranked_last() {
        let lists = vec![
            vec![
                placed(0, Some(1), 0),
                placed(0, Some(2), 0),
                placed(0, Some(3), 0),
                placed(0, None, 5),
            ],
            vec![
                placed(1, Some(1), 0),
                placed(1, None, 1),
                placed(1, None, 9),
            ],
            vec![placed(2, Some(2), 0)],
        ];
        let names: Vec<_> = whenever(lists).into_iter().map(|(name, _)| name).collect();
        assert_eq!(names, ["a1", "b1", "a2", "c1", "a3", "b?1", "a?", "b?2"]);
    }

    #[test]
    fn whenever_keeps_each_categorys_order_when_unblocking_differs() {
        let (first, mut a1) = placed(0, Some(1), 0);
        let (second, mut a2) = placed(0, Some(2), 0);
        let (other, b1) = placed(1, Some(1), 0);
        a2.unblocks = 3;
        a1.unblocks = 0;
        let names: Vec<_> = whenever(vec![vec![(first, a1), (second, a2)], vec![(other, b1)]])
            .into_iter()
            .map(|(name, _)| name)
            .collect();
        // a2 unblocks more, so it goes ahead of b1, but not of a1 ahead of it in its category
        assert_eq!(names, ["a1", "a2", "b1"]);
    }
}
