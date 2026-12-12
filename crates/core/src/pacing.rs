//! Pacing (F4, F5, F8, F9): the plan that gives a user's free time to their earliest deadlines
//! first, the hours a day a task needs in it, compared with the free time left for it, the same
//! for all of their tasks together, and the nudges when the hours needed get close to or above
//! the free time, or a big task hasn't moved for a while.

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
    /// The smallest part, in minutes, a plan splits a task into (F9); 0 for no limit.
    pub min_part: i64,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            tight_percent: 80,
            stalled_effort: 8 * 60,
            stalled_days: 7,
            recurring_effort: 4 * 60,
            min_part: 30,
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

/// How a task with a deadline is paced (F4, F8).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pacing {
    /// The remaining effort in minutes.
    pub remaining: i64,
    /// Days from today, or the start date if it's later, through the deadline; 0 once it has
    /// passed.
    pub days_left: i64,
    /// The days of those the plan puts the task on, at least 1.
    pub work_days: i64,
    /// The free minutes earlier deadlines leave for it in those days; `None` while the user
    /// hasn't set their free time.
    pub free: Option<i64>,
    /// The free minutes earlier deadlines take in those days; `None` without free time.
    pub taken: Option<i64>,
    /// The days of those with any free time left for it, at least 1.
    pub free_days: i64,
    /// How the remaining effort compares with the free time left for it; `None` without free
    /// time.
    pub status: Option<Status>,
}

impl Pacing {
    /// The minutes a day the task needs, on the days the plan puts it on.
    #[must_use]
    pub fn needed_per_day(&self) -> f64 {
        per_day(self.remaining, self.work_days)
    }

    /// The free minutes a day left for the task, on average over the days with any.
    #[must_use]
    pub fn free_per_day(&self) -> Option<f64> {
        self.free.map(|free| per_day(free, self.free_days))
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
    /// The free minutes the plan has on it; `None` while the user hasn't set their free time.
    pub free: Option<i64>,
    /// The minutes of each task that fall on it, for the tasks with any, in the order given.
    pub shares: Vec<(T, i64)>,
    /// Of those, the minutes of each task that can't wait for a later day, for the tasks with
    /// any, in the order given: what the free time of the days after it can't hold before the
    /// deadlines, when the days before it went as planned. `None` while the user hasn't set
    /// their free time.
    pub must: Option<Vec<(T, i64)>>,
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

/// How many days from today a plan looks ahead. Days after that don't count, which matters only
/// for a task due in more than ten years.
const HORIZON: i64 = 3660;

/// A user's plan (F4, F8, F9): each task's remaining effort spread over the days from today, or
/// its start date, through its due date. Tasks get the free time in the order of their due dates,
/// those given first of equal ones, so later ones get what is left. A task takes each day in
/// proportion to the free time left on it, or, where that would make parts below the smallest
/// allowed, in parts of about that size on the soonest days. What doesn't fit goes on top of the
/// days it has room on, or, with none, of its days with free time, in proportion to their free
/// time, or evenly without any, as does every task while the user hasn't set their free time.
#[derive(Debug, Clone)]
pub struct Plan<T> {
    today: Date,
    free_time: Option<FreeTime>,
    min_part: i64,
    tasks: Vec<Planned<T>>,
    /// When each task, by its index in `tasks`, gets the free time.
    turns: Vec<usize>,
    /// The minutes on each day from today, as indexes into `tasks`.
    days: Vec<Vec<(usize, i64)>>,
}

/// Where a task's effort goes, given the time taken before it.
#[derive(Debug)]
struct Placement {
    /// The free minutes left for it.
    free: i64,
    /// The free minutes taken before it.
    taken: i64,
    /// How many days have any free time left for it.
    free_days: i64,
    /// How many days it can be worked on.
    days: i64,
    /// Its minutes on each of the days from today it falls on, soonest first.
    shares: Vec<(usize, i64)>,
}

impl<T: Copy + PartialEq> Plan<T> {
    /// The plan of these tasks from `today` on, none split into parts below `min_part` minutes.
    #[must_use]
    pub fn new(
        tasks: Vec<Planned<T>>,
        today: Date,
        free_time: Option<FreeTime>,
        min_part: i64,
    ) -> Self {
        let mut order: Vec<usize> = (0..tasks.len()).collect();
        order.sort_by_key(|&index| window(&tasks[index], today).1);
        let mut turns = vec![0; tasks.len()];
        for (turn, &index) in order.iter().enumerate() {
            turns[index] = turn;
        }
        let mut plan = Self {
            today,
            free_time,
            min_part,
            tasks,
            turns,
            days: Vec::new(),
        };
        for (turn, index) in order.into_iter().enumerate() {
            let shares = plan
                .place(&plan.tasks[index], |other| plan.turns[other] < turn)
                .shares;
            for (offset, minutes) in shares {
                if plan.days.len() <= offset {
                    plan.days.resize(offset + 1, Vec::new());
                }
                plan.days[offset].push((index, minutes));
            }
        }
        plan
    }

    /// The tasks of the plan, as they were given.
    #[must_use]
    pub fn tasks(&self) -> &[Planned<T>] {
        &self.tasks
    }

    /// The first `count` days of the plan, from today.
    #[must_use]
    pub fn days(&self, count: i64) -> Vec<Day<T>> {
        (0..count.max(0))
            .map(|offset| self.day(self.today.saturating_add(jiff::Span::new().days(offset))))
            .collect()
    }

    /// A day of the plan, with the tasks on it in the order they were given; a day before today
    /// has none.
    #[must_use]
    pub fn day(&self, date: Date) -> Day<T> {
        let offset = usize::try_from((date - self.today).get_days()).ok();
        let mut shares = offset
            .and_then(|offset| self.days.get(offset))
            .cloned()
            .unwrap_or_default();
        shares.sort_unstable_by_key(|&(index, _)| index);
        let must = self.free_time.as_ref().map(|free_time| {
            let Some(offset) = offset.filter(|&offset| offset < self.days.len()) else {
                return Vec::new();
            };
            let waiting = self.waiting_after(offset, free_time);
            let mut must: Vec<(usize, i64)> = shares
                .iter()
                .map(|&(index, minutes)| (index, minutes.min(waiting[index])))
                .collect();
            // what a task's own share can't cover is still due before the days after this one:
            // any other work that competes for them makes room, the earliest deadlines' first
            let mut more = waiting.iter().sum::<i64>() - must.iter().map(|&(_, m)| m).sum::<i64>();
            let mut by_turn: Vec<usize> = (0..must.len()).collect();
            by_turn.sort_by_key(|&at| self.turns[must[at].0]);
            for at in by_turn {
                let add = more.min(shares[at].1 - must[at].1);
                must[at].1 += add;
                more -= add;
            }
            must.into_iter()
                .filter(|&(_, minutes)| minutes > 0)
                .map(|(index, minutes)| (self.tasks[index].id, minutes))
                .collect()
        });
        Day {
            date,
            free: self.free_time.as_ref().map(|free_time| free_time.on(date)),
            shares: shares
                .into_iter()
                .map(|(index, minutes)| (self.tasks[index].id, minutes))
                .collect(),
            must,
        }
    }

    /// The minutes of each task, by its index, that the days after the one at `offset` can't
    /// hold before its deadline, when the days up to that one went as planned. What is left of
    /// each task is put off as late as the free time allows, latest days first, each going to
    /// the task that can start latest, then the one due latest, so what can't wait is the
    /// earliest deadlines'.
    fn waiting_after(&self, offset: usize, free_time: &FreeTime) -> Vec<i64> {
        let mut left = vec![0; self.tasks.len()];
        for shares in &self.days[offset..] {
            for &(index, minutes) in shares {
                left[index] += minutes;
            }
        }
        let windows: Vec<(usize, usize)> = self
            .tasks
            .iter()
            .map(|task| {
                let (first, last) = window(task, self.today);
                (offset_of(self.today, first), offset_of(self.today, last))
            })
            .collect();
        let mut order: Vec<usize> = (0..self.tasks.len())
            .filter(|&index| left[index] > 0 && windows[index].1 > offset)
            .collect();
        order.sort_by_key(|&index| {
            (
                std::cmp::Reverse(windows[index].0),
                std::cmp::Reverse(windows[index].1),
                std::cmp::Reverse(index),
            )
        });
        let last = order
            .iter()
            .map(|&index| windows[index].1)
            .max()
            .unwrap_or(offset);
        for later in (offset + 1..=last).rev() {
            let date = self
                .today
                .saturating_add(jiff::Span::new().days(i64::try_from(later).unwrap_or(0)));
            let mut room = free_time.on(date);
            for &index in &order {
                if room == 0 {
                    break;
                }
                let (first, due) = windows[index];
                if first <= later && later <= due {
                    let put_off = left[index].min(room);
                    left[index] -= put_off;
                    room -= put_off;
                }
            }
        }
        left
    }

    /// The last day anything falls on; today when nothing does.
    #[must_use]
    pub fn last_day(&self) -> Date {
        let days = i64::try_from(self.days.len()).unwrap_or(0);
        self.today
            .saturating_add(jiff::Span::new().days((days - 1).max(0)))
    }

    /// How `task` is paced in the plan: as it is placed there, or, for a task that isn't in it,
    /// as it would be after everything due by then. The tasks `part_of` says are part of it,
    /// its sub-tasks, whose effort it counts itself, leave their time to it.
    #[must_use]
    pub fn pacing(&self, task: &Planned<T>, limits: Limits, part_of: impl Fn(T) -> bool) -> Pacing {
        let last = window(task, self.today).1;
        let own = self.tasks.iter().position(|other| other.id == task.id);
        let placement = self.place(task, |other| {
            !part_of(self.tasks[other].id)
                && own.map_or_else(
                    || window(&self.tasks[other], self.today).1 <= last,
                    |own| self.turns[other] < self.turns[own],
                )
        });
        let from = task.start.map_or(self.today, |start| start.max(self.today));
        let has_free = self.free_time.is_some();
        Pacing {
            remaining: task.remaining,
            days_left: days_between(from, task.due).unwrap_or(0),
            work_days: i64::try_from(placement.shares.len()).unwrap_or(1).max(1),
            free: has_free.then_some(placement.free),
            taken: has_free.then_some(placement.taken),
            free_days: if placement.free_days > 0 {
                placement.free_days
            } else {
                placement.days
            },
            status: has_free.then(|| Status::of(task.remaining, placement.free, limits)),
        }
    }

    /// Where `task` goes when the tasks that `before` says come before it have theirs.
    fn place(&self, task: &Planned<T>, before: impl Fn(usize) -> bool) -> Placement {
        let (first, last) = window(task, self.today);
        let from = offset_of(self.today, first);
        let to = offset_of(self.today, last);
        let mut room = Vec::new();
        let mut on_top = Vec::new();
        let mut all_free = Vec::new();
        let mut taken = 0;
        for offset in from..=to {
            let minutes = self.free_time.as_ref().map_or(0, |free_time| {
                let date = self
                    .today
                    .saturating_add(jiff::Span::new().days(i64::try_from(offset).unwrap_or(0)));
                free_time.on(date)
            });
            let earlier: i64 = self.days.get(offset).map_or(0, |shares| {
                shares
                    .iter()
                    .filter(|&&(index, _)| before(index))
                    .map(|&(_, minutes)| minutes)
                    .sum()
            });
            let used = earlier.min(minutes);
            taken += used;
            if minutes > used {
                room.push((offset, minutes - used));
                on_top.push((offset, minutes));
            }
            if minutes > 0 {
                all_free.push((offset, minutes));
            }
        }
        // what doesn't fit stays off the days earlier deadlines fill, unless that's all of them
        if on_top.is_empty() {
            on_top = all_free;
        }
        if on_top.is_empty() {
            on_top = (from..=to).map(|offset| (offset, 1)).collect();
        }
        let left: i64 = room.iter().map(|&(_, minutes)| minutes).sum();
        let fits = task.remaining.max(0).min(left);
        let mut shares = spread(fits, &room, self.min_part, true);
        for (offset, minutes) in spread(task.remaining.max(0) - fits, &on_top, self.min_part, false)
        {
            match shares.iter_mut().find(|share| share.0 == offset) {
                Some(share) => share.1 += minutes,
                None => shares.push((offset, minutes)),
            }
        }
        shares.sort_unstable_by_key(|&(offset, _)| offset);
        Placement {
            free: left,
            taken,
            free_days: i64::try_from(room.len()).unwrap_or(0),
            days: i64::try_from(to - from + 1).unwrap_or(1),
            shares,
        }
    }
}

/// The days a task can be worked on, as far ahead as a plan looks: from today, or its start date,
/// through its due date. A task already overdue has today.
fn window<T>(task: &Planned<T>, today: Date) -> (Date, Date) {
    let horizon = today.saturating_add(jiff::Span::new().days(HORIZON));
    let first = task
        .start
        .map_or(today, |start| start.max(today))
        .min(horizon);
    (first, task.due.max(first).min(horizon))
}

/// How many days `date` is after `today`, which it isn't before.
fn offset_of(today: Date, date: Date) -> usize {
    usize::try_from((date - today).get_days()).unwrap_or(0)
}

/// `amount` minutes over `days`, soonest first, each an offset from today with a weight. That is
/// in proportion to the weights unless that makes a part below `min_part`. With `capped`, the
/// weights are also the most each day can take, and they add up to `amount` or more.
fn spread(amount: i64, days: &[(usize, i64)], min_part: i64, capped: bool) -> Vec<(usize, i64)> {
    if amount <= 0 || days.is_empty() {
        return Vec::new();
    }
    // a day that can't hold a part is left out while the others can take it all
    let big_enough: Vec<(usize, i64)> = days
        .iter()
        .copied()
        .filter(|&(_, weight)| !capped || weight >= min_part)
        .collect();
    let days = if big_enough.iter().map(|&(_, weight)| weight).sum::<i64>() >= amount {
        &big_enough
    } else {
        days
    };
    let shares = in_proportion(amount, days);
    if shares.iter().all(|&(_, minutes)| minutes >= min_part) {
        return shares;
    }
    in_parts(amount, days, min_part, capped)
}

/// `amount` minutes in proportion to the weights of these days. Rounding the running total keeps
/// the shares adding up to it.
fn in_proportion(amount: i64, days: &[(usize, i64)]) -> Vec<(usize, i64)> {
    let whole: i64 = days.iter().map(|&(_, weight)| weight).sum();
    let mut through = 0;
    let mut given = 0;
    let mut shares = Vec::with_capacity(days.len());
    for &(offset, weight) in days {
        through += weight;
        let part = i128::from(amount) * i128::from(through) / i128::from(whole);
        let part = i64::try_from(part).unwrap_or(i64::MAX);
        if part > given {
            shares.push((offset, part - given));
        }
        given = part;
    }
    shares
}

/// `amount` minutes in as many equal parts of at least `min_part` as fit it, on the soonest days
/// that can hold one. What still has no place then goes wherever there is room, soonest first.
fn in_parts(amount: i64, days: &[(usize, i64)], min_part: i64, capped: bool) -> Vec<(usize, i64)> {
    let room = |weight: i64| if capped { weight } else { i64::MAX };
    let mut given = vec![0; days.len()];
    let mut parts = (amount / min_part).max(1);
    let mut left = amount;
    for (day, &(_, weight)) in days.iter().enumerate() {
        if left > 0 && room(weight) >= min_part.min(left) {
            let count = parts.max(1);
            given[day] = ((left + count - 1) / count).min(room(weight));
            left -= given[day];
            parts -= 1;
        }
    }
    for (day, &(_, weight)) in days.iter().enumerate() {
        let more = left.min(room(weight) - given[day]);
        given[day] += more;
        left -= more;
    }
    days.iter()
        .zip(given)
        .filter(|&(_, minutes)| minutes > 0)
        .map(|(&(offset, _), minutes)| (offset, minutes))
        .collect()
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

    fn planned(id: i64, remaining: i64, start: Option<Date>, due: Date) -> Planned<i64> {
        Planned {
            id,
            remaining,
            start,
            due,
        }
    }

    /// The minutes of the task `id` on each of the first `count` days of the plan.
    fn shares(plan: &Plan<i64>, id: i64, count: i64) -> Vec<i64> {
        plan.days(count)
            .iter()
            .map(|day| {
                day.shares
                    .iter()
                    .find(|&&(task, _)| task == id)
                    .map_or(0, |&(_, minutes)| minutes)
            })
            .collect()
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
        let limits = Limits::default();
        let plan = Plan::new(vec![], TODAY, Some(free.clone()), limits.min_part);
        let pacing = plan.pacing(&planned(1, hours(24), None, due), limits, |_| false);
        assert_eq!(pacing.days_left, 12);
        assert_eq!(pacing.work_days, 12);
        assert!((pacing.needed_per_day() - 120.0).abs() < 1e-9);
        assert_eq!(pacing.free, Some(hours(36)));
        assert_eq!(pacing.free_per_day(), Some(180.0));
        assert_eq!(pacing.status, Some(Status::OnTrack));

        // from its start date, and without free time
        let start = TODAY + 5.days();
        let calendar = Plan::<i64>::new(vec![], TODAY, None, limits.min_part);
        let later = calendar.pacing(&planned(1, hours(24), Some(start), due), limits, |_| false);
        assert_eq!(later.days_left, 7);
        assert_eq!(later.status, None);

        // once the deadline has passed it needs everything now
        let overdue = plan.pacing(
            &planned(1, hours(3), None, TODAY - 2.days()),
            limits,
            |_| false,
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
        let day_plan = Plan::new(tasks.to_vec(), TODAY, Some(free), 0);
        let days = day_plan.days(5);
        assert_eq!(days.len(), 5);
        assert_eq!(days[0].free, Some(hours(2)));
        // the overdue task comes first, and leaves 1.5 h of today: 9 h of the 10.5 h left
        assert_eq!(shares(&day_plan, 2, 5), [30, 0, 0, 0, 0]);
        assert_eq!(shares(&day_plan, 1, 5), [77, 103, 102, 258, 0]);
        assert_eq!(shares(&day_plan, 1, 5).iter().sum::<i64>(), hours(9));
        // the 42 minutes left of Saturday and all of Sunday, in proportion
        assert_eq!(shares(&day_plan, 3, 5), [0, 0, 0, 14, 106]);
        assert_eq!(days[0].planned(), 107);
        // the tasks of a day stay in the order given
        assert_eq!(days[0].shares, [(1, 77), (2, 30)]);

        // without free time, evenly over the days
        let calendar = Plan::new(tasks[..1].to_vec(), TODAY, None, 0);
        let days = calendar.days(2);
        assert_eq!(days[0].free, None);
        assert_eq!(days[0].shares, [(1, 135)]);
    }

    #[test]
    fn earlier_deadlines_get_the_free_time_first() {
        let free = every_day(hours(4));
        // given in the order of a list, the later deadline first: 14 days and only 3 of them for
        // 16 h, so nothing is left before the 4th day
        let later = planned(1, hours(4), None, TODAY + 13.days());
        let exam = planned(2, hours(16), None, TODAY + 2.days());
        let plan = Plan::new(vec![later, exam], TODAY, Some(free), 30);
        // 16 h don't fit into 12: all of the free time, and the rest on top
        assert_eq!(shares(&plan, 2, 4), [320, 320, 320, 0]);
        assert_eq!(shares(&plan, 1, 5), [0, 0, 0, 30, 30]);
        assert_eq!(shares(&plan, 1, 14).iter().sum::<i64>(), hours(4));
        // only what fits counts as taken from those after it
        let limits = Limits::default();
        let pacing = plan.pacing(&later, limits, |_| false);
        assert_eq!(pacing.taken, Some(hours(12)));
        assert_eq!(pacing.free, Some(hours(44)));
        assert_eq!(pacing.free_days, 11);
        assert_eq!(pacing.days_left, 14);
        assert_eq!(pacing.work_days, 8);
        assert!((pacing.needed_per_day() - 30.0).abs() < 1e-9);
        assert_eq!(pacing.status, Some(Status::OnTrack));
        // a later task that doesn't fit either stays off the days earlier deadlines fill
        let too_big = planned(3, hours(5), None, TODAY + 3.days());
        let squeezed = Plan::new(
            vec![exam, too_big],
            TODAY,
            Some(every_day(hours(4))),
            limits.min_part,
        );
        assert_eq!(shares(&squeezed, 3, 4), [0, 0, 0, hours(5)]);
        let pacing = plan.pacing(&exam, limits, |_| false);
        assert_eq!(pacing.taken, Some(0));
        assert_eq!(pacing.free, Some(hours(12)));
        assert_eq!(pacing.status, Some(Status::Over));
        assert!((pacing.needed_per_day() - 320.0).abs() < 1e-9);
    }

    #[test]
    fn work_that_fits_shares_the_days() {
        let free = every_day(hours(4));
        // 6 h by the 3rd day leave 2 h a day, then 4 h: 9 h go over the 18 h left in proportion
        let first = planned(1, hours(6), None, TODAY + 2.days());
        let second = planned(2, hours(9), None, TODAY + 5.days());
        let plan = Plan::new(vec![first, second], TODAY, Some(free), 30);
        assert_eq!(shares(&plan, 1, 6), [120, 120, 120, 0, 0, 0]);
        assert_eq!(shares(&plan, 2, 6), [60, 60, 60, 120, 120, 120]);
        // the figures say what the plan does
        let pacing = plan.pacing(&second, Limits::default(), |_| false);
        assert_eq!(pacing.free, Some(hours(18)));
        assert_eq!(pacing.taken, Some(hours(6)));
        assert_eq!(pacing.work_days, 6);
    }

    #[test]
    fn equal_deadlines_go_in_the_order_given() {
        let free = every_day(hours(2));
        let due = TODAY + 1.days();
        let tasks = vec![
            planned(1, hours(4), None, due),
            planned(2, hours(1), None, due),
        ];
        let plan = Plan::new(tasks.clone(), TODAY, Some(free), 30);
        assert_eq!(shares(&plan, 1, 2), [120, 120]);
        // nothing is left for the second, so it goes on top, as two parts
        assert_eq!(shares(&plan, 2, 2), [30, 30]);
        let limits = Limits::default();
        assert_eq!(
            plan.pacing(&tasks[0], limits, |_| false).status,
            Some(Status::Over)
        );
        assert_eq!(plan.pacing(&tasks[1], limits, |_| false).free, Some(0));
    }

    #[test]
    fn a_task_that_is_not_in_the_plan_comes_after_what_is_due_by_then() {
        let free = every_day(hours(4));
        let mine = planned(1, hours(6), None, TODAY + 1.days());
        let plan = Plan::new(vec![mine], TODAY, Some(free), 30);
        let limits = Limits::default();
        let later = plan.pacing(
            &planned(2, hours(1), None, TODAY + 1.days()),
            limits,
            |_| false,
        );
        assert_eq!(later.free, Some(hours(2)));
        let earlier = plan.pacing(&planned(2, hours(1), None, TODAY), limits, |_| false);
        assert_eq!(earlier.free, Some(hours(4)));
    }

    #[test]
    fn the_sub_tasks_of_a_task_leave_their_time_to_it() {
        let free = every_day(hours(2));
        // 2 h of the parent are in a sub-task due first, whose time the parent counts itself
        let sub_task = planned(1, hours(2), None, TODAY);
        let parent = planned(2, hours(1), None, TODAY + 1.days());
        let plan = Plan::new(vec![sub_task, parent], TODAY, Some(free), 30);
        let whole = planned(2, hours(3), None, TODAY + 1.days());
        let limits = Limits::default();
        let pacing = plan.pacing(&whole, limits, |id| id == 1 || id == 2);
        assert_eq!(pacing.free, Some(hours(4)));
        assert_eq!(pacing.taken, Some(0));
        let alone = plan.pacing(&whole, limits, |id| id == 2);
        assert_eq!(alone.free, Some(hours(2)));
    }

    /// The minutes of the task `id` that can't wait on each of the first `count` days.
    fn musts(plan: &Plan<i64>, id: i64, count: i64) -> Vec<i64> {
        plan.days(count)
            .iter()
            .map(|day| {
                day.must
                    .as_ref()
                    .expect("the plan has free time")
                    .iter()
                    .find(|&&(task, _)| task == id)
                    .map_or(0, |&(_, minutes)| minutes)
            })
            .collect()
    }

    #[test]
    fn what_can_wait_for_a_later_day() {
        // 4 h free a day, 6 h due on the 3rd day and 8 h on the 5th
        let first = planned(1, hours(6), None, TODAY + 2.days());
        let second = planned(2, hours(8), None, TODAY + 4.days());
        let plan = Plan::new(vec![first, second], TODAY, Some(every_day(hours(4))), 30);
        assert_eq!(shares(&plan, 1, 5), [120, 120, 120, 0, 0]);
        assert_eq!(shares(&plan, 2, 5), [68, 69, 68, 137, 138]);
        // kept to, any of the first two days could be skipped; the first task's last day is
        // its deadline, and the 4th day can put off only 4 h of the 4 h 35 min left
        assert_eq!(musts(&plan, 1, 5), [0, 0, 120, 0, 0]);
        assert_eq!(musts(&plan, 2, 5), [0, 0, 0, 35, 138]);

        // too much: what doesn't fit later has to be done now, the earliest deadline's first
        let tight = Plan::new(
            vec![
                planned(1, hours(5), None, TODAY + 1.days()),
                planned(2, hours(4), None, TODAY + 1.days()),
            ],
            TODAY,
            Some(every_day(hours(4))),
            30,
        );
        // 9 h for 8 h free: tomorrow takes 4 h, so all of today's 4 h 30 min can't wait
        let today = tight.day(TODAY);
        assert_eq!(today.planned(), 270);
        assert_eq!(today.must.as_ref(), Some(&today.shares));

        // a task that can only start later takes the later days first
        let starts_later = planned(2, hours(4), Some(TODAY + 2.days()), TODAY + 2.days());
        let plan = Plan::new(
            vec![planned(1, hours(4), None, TODAY + 2.days()), starts_later],
            TODAY,
            Some(every_day(hours(4))),
            30,
        );
        // the plan has the first over all three days and the second over the last on top; the
        // last day holds only the second, so skipping the 2nd day would leave 6 h 40 min for it
        assert_eq!(shares(&plan, 1, 3), [80, 80, 80]);
        assert_eq!(musts(&plan, 1, 3), [0, 80, 80]);
        assert_eq!(musts(&plan, 2, 3), [0, 0, hours(4)]);

        // overdue: all of it, and nothing without free time or on a day with nothing planned
        let overdue = Plan::new(
            vec![planned(1, hours(2), None, TODAY - 1.days())],
            TODAY,
            Some(every_day(hours(4))),
            30,
        );
        assert_eq!(musts(&overdue, 1, 2), [hours(2), 0]);
        assert_eq!(overdue.day(TODAY + 9.days()).must, Some(vec![]));
        let calendar = Plan::new(vec![first], TODAY, None, 30);
        assert_eq!(calendar.day(TODAY).must, None);
    }

    #[test]
    fn small_tasks_are_not_split_below_the_smallest_part() {
        let free = every_day(hours(4));
        let due = TODAY + 4.days();
        let split = |remaining, min_part| {
            let task = planned(1, remaining, None, due);
            shares(
                &Plan::new(vec![task], TODAY, Some(free.clone()), min_part),
                1,
                5,
            )
        };
        // the example: an hour over 5 days is two parts of 30 minutes, not 12 minutes a day
        assert_eq!(split(60, 0), [12, 12, 12, 12, 12]);
        assert_eq!(split(60, 30), [30, 30, 0, 0, 0]);
        assert_eq!(split(60, 15), [15, 15, 15, 15, 0]);
        // never below it, and whole when it isn't twice that
        assert_eq!(split(50, 30), [50, 0, 0, 0, 0]);
        assert_eq!(split(70, 30), [35, 35, 0, 0, 0]);
        assert_eq!(split(91, 30), [31, 30, 30, 0, 0]);
        assert_eq!(split(15, 30), [15, 0, 0, 0, 0]);
        // big enough to spread over all of its days as it is
        assert_eq!(split(150, 30), [30, 30, 30, 30, 30]);
        assert_eq!(split(hours(10), 30), [120, 120, 120, 120, 120]);

        // the figures follow
        let task = planned(1, 60, None, due);
        let plan = Plan::new(vec![task], TODAY, Some(free.clone()), 30);
        let limits = Limits::default();
        let pacing = plan.pacing(&task, limits, |_| false);
        assert_eq!(pacing.work_days, 2);
        assert!((pacing.needed_per_day() - 30.0).abs() < 1e-9);
        assert_eq!(pacing.days_left, 5);

        // without free time too
        let calendar = Plan::new(vec![task], TODAY, None, 30);
        assert_eq!(shares(&calendar, 1, 5), [30, 30, 0, 0, 0]);
    }

    #[test]
    fn parts_go_where_they_fit() {
        // the first task leaves 10 minutes today, then 1 h and 1 h
        let free = every_day(60);
        let first = planned(1, 50, None, TODAY);
        let second = planned(2, 60, None, TODAY + 2.days());
        let plan = Plan::new(vec![first, second], TODAY, Some(free), 30);
        assert_eq!(shares(&plan, 2, 3), [0, 30, 30]);

        // with no day that holds a part, it goes wherever there's room
        let free = every_day(20);
        let task = planned(1, 50, None, TODAY + 2.days());
        let plan = Plan::new(vec![task], TODAY, Some(free), 30);
        assert_eq!(shares(&plan, 1, 3).iter().sum::<i64>(), 50);
        assert!(shares(&plan, 1, 3).iter().all(|&minutes| minutes <= 20));

        // a day too small for a part is passed over while the others can take it
        let vacation = Override {
            first: TODAY + 1.days(),
            last: TODAY + 1.days(),
            minutes: 10,
        };
        let free = FreeTime::new(Week::EveryDay(hours(4)), vec![vacation]).unwrap();
        let task = planned(1, 200, None, TODAY + 2.days());
        let plan = Plan::new(vec![task], TODAY, Some(free), 30);
        assert_eq!(shares(&plan, 1, 3), [100, 0, 100]);
    }

    #[test]
    fn a_plan_with_nothing_free_spreads_evenly() {
        let vacation = Override {
            first: TODAY,
            last: TODAY + 1.days(),
            minutes: 0,
        };
        let free = FreeTime::new(Week::EveryDay(hours(4)), vec![vacation]).unwrap();
        let task = planned(1, hours(2), None, TODAY + 1.days());
        let plan = Plan::new(vec![task], TODAY, Some(free), 30);
        assert_eq!(shares(&plan, 1, 2), [60, 60]);
        let pacing = plan.pacing(&task, Limits::default(), |_| false);
        assert_eq!(pacing.free, Some(0));
        assert_eq!(pacing.free_days, 2);
        assert_eq!(pacing.status, Some(Status::Over));
    }

    #[test]
    fn a_plan_stops_at_its_horizon() {
        let free = every_day(hours(4));
        let task = planned(1, hours(1), None, TODAY + 200_000.days());
        let plan = Plan::new(vec![task], TODAY, Some(free), 30);
        assert_eq!(shares(&plan, 1, 2), [30, 30]);
    }

    #[test]
    fn time_used_today_moves_the_plan_on() {
        let free = every_day(hours(4)).with_used(TODAY, hours(3));
        let task = planned(
            1,
            hours(5),
            None,
            TODAY.saturating_add(jiff::Span::new().days(4)),
        );
        let plan = Plan::new(vec![task], TODAY, Some(free.clone()), 30);
        // an hour is left today, and what is left of the free time pays for the task
        assert_eq!(plan.days(1)[0].free, Some(hours(1)));
        assert_eq!(shares(&plan, 1, 5).iter().sum::<i64>(), hours(5));
        assert!(shares(&plan, 1, 5)[0] <= hours(1));
        let pacing = plan.pacing(&task, Limits::default(), |_| false);
        assert_eq!(pacing.free, Some(hours(17)));
        // a day used up has nothing on it, unless it's the last there is
        let spent = every_day(hours(4)).with_used(TODAY, hours(4));
        let plan = Plan::new(vec![task], TODAY, Some(spent.clone()), 30);
        assert_eq!(shares(&plan, 1, 2)[0], 0);
        let due_today = planned(2, hours(1), None, TODAY);
        let plan = Plan::new(vec![due_today], TODAY, Some(spent), 30);
        assert_eq!(shares(&plan, 2, 1), [hours(1)]);
        // the plan knows about the days around it
        assert_eq!(plan.last_day(), TODAY);
        assert!(
            plan.day(TODAY.saturating_sub(jiff::Span::new().days(1)))
                .shares
                .is_empty()
        );
    }

    #[test]
    fn big_tasks_stall() {
        let limits = Limits::default();
        assert!(is_stalled(hours(8), 7, limits));
        assert!(!is_stalled(hours(8), 6, limits));
        assert!(!is_stalled(hours(7), 30, limits));
    }
}
