//! The personal safety margin (M1–M8): a share of a task's remaining effort, turned into days
//! before its deadline through the user's free time, which moves the deadline the user's own
//! rankings and pacing count with (the effective deadline) earlier.

use jiff::ToSpan;
use jiff::civil::Date;

use crate::free_time::FreeTime;

/// The highest percentage a range can have.
pub const MAX_PERCENT: u32 = 100;

/// One row of a margin table: from this much remaining effort up to the next row's, this share
/// of it is kept free before the deadline (M2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Range {
    /// The least remaining effort the row is for, in minutes.
    pub from: i64,
    /// The percentage of the remaining effort; 0 for no margin.
    pub percent: u32,
}

/// A user's margin table, the rows sorted by where they start. Below the first row there is no
/// margin, and the table is empty by default (M3).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Margin {
    ranges: Vec<Range>,
}

/// Why a margin table isn't valid.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum MarginError {
    /// A row starts below no effort.
    #[error("a range starts at 0 hours or more")]
    Negative,
    /// A row's percentage is above [`MAX_PERCENT`].
    #[error("a margin is at most {MAX_PERCENT}% of the remaining effort")]
    TooMuch,
    /// Two rows start at the same effort.
    #[error("two ranges start at the same effort")]
    Duplicate,
}

impl Margin {
    /// A margin table with these rows, in any order.
    ///
    /// # Errors
    ///
    /// Returns an error if a row starts below no effort or has more than [`MAX_PERCENT`], or two
    /// rows start at the same effort.
    pub fn new(mut ranges: Vec<Range>) -> Result<Self, MarginError> {
        if ranges.iter().any(|range| range.from < 0) {
            return Err(MarginError::Negative);
        }
        if ranges.iter().any(|range| range.percent > MAX_PERCENT) {
            return Err(MarginError::TooMuch);
        }
        ranges.sort_by_key(|range| range.from);
        if ranges.windows(2).any(|pair| pair[0].from == pair[1].from) {
            return Err(MarginError::Duplicate);
        }
        Ok(Self { ranges })
    }

    /// The rows, sorted by where they start.
    #[must_use]
    pub fn ranges(&self) -> &[Range] {
        &self.ranges
    }

    /// Whether the table has no rows, so there is no margin at all.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.ranges.is_empty()
    }

    /// The percentage of `remaining` minutes the margin keeps: the last row that starts at or
    /// below it, and 0 below the first row.
    #[must_use]
    pub fn percent(&self, remaining: i64) -> u32 {
        self.ranges
            .iter()
            .rev()
            .find(|range| range.from <= remaining)
            .map_or(0, |range| range.percent)
    }

    /// The minutes of `remaining` the margin keeps, rounded to the nearest minute.
    #[must_use]
    pub fn share(&self, remaining: i64) -> i64 {
        let percent = i64::from(self.percent(remaining));
        (remaining.max(0) * percent + 50) / 100
    }

    /// The day that counts as the deadline due on `due` for a task with `remaining` minutes
    /// left, on `today` (M2). The margin's share of the effort is counted back from the due date
    /// through the free time of each day until it is covered, rounded to the nearest whole day:
    /// days without free time, like a vacation, count without covering anything. It never goes
    /// back further than today, and a deadline that has passed stays as it is.
    #[must_use]
    pub fn effective_due(&self, remaining: i64, due: Date, today: Date, free: &FreeTime) -> Date {
        let mut left = self.share(remaining);
        let mut day = due;
        // the day before the effective deadline, counted back from the due date
        while left > 0 && day > today {
            let minutes = free.on(day);
            if minutes >= left {
                // the rest is covered on this day: it counts if it takes at least half of it
                return if 2 * left >= minutes {
                    day.saturating_sub(1.day())
                } else {
                    day
                };
            }
            left -= minutes;
            day = day.saturating_sub(1.day());
        }
        day
    }
}

/// Whether the margin applies in a category (M4, M5): its own switch if it has one, otherwise
/// its nearest parent's, and on for a top-level category without one. `parent` gives a
/// category's parent, and `switch` a category's own switch.
pub fn applies_in(
    category: i64,
    parent: impl Fn(i64) -> Option<i64>,
    switch: impl Fn(i64) -> Option<bool>,
) -> bool {
    let mut next = Some(category);
    // a category tree is never deeper than this; it stops a broken one from looping
    for _ in 0..1_000 {
        let Some(id) = next else { break };
        if let Some(on) = switch(id) {
            return on;
        }
        next = parent(id);
    }
    true
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use jiff::civil::date;

    use super::*;
    use crate::free_time::{Override, Week};

    // 2026-10-28 is a Wednesday
    const TODAY: Date = date(2026, 10, 28);

    fn hours(hours: i64) -> i64 {
        hours * 60
    }

    fn table(rows: &[(i64, u32)]) -> Margin {
        Margin::new(
            rows.iter()
                .map(|&(from, percent)| Range {
                    from: hours(from),
                    percent,
                })
                .collect(),
        )
        .unwrap()
    }

    #[test]
    fn the_row_for_the_remaining_effort() {
        let margin = table(&[(40, 20), (10, 10), (100, 0)]);
        assert_eq!(margin.ranges()[0].from, hours(10));
        assert_eq!(margin.percent(hours(5)), 0);
        assert_eq!(margin.percent(hours(10)), 10);
        assert_eq!(margin.percent(hours(39)), 10);
        assert_eq!(margin.percent(hours(80)), 20);
        assert_eq!(margin.percent(hours(120)), 0);
        assert_eq!(margin.share(hours(80)), hours(16));
        assert_eq!(Margin::default().share(hours(80)), 0);
    }

    #[test]
    fn invalid_tables() {
        let row = |from, percent| Range { from, percent };
        assert_eq!(Margin::new(vec![row(-1, 10)]), Err(MarginError::Negative));
        assert_eq!(Margin::new(vec![row(0, 101)]), Err(MarginError::TooMuch));
        assert_eq!(
            Margin::new(vec![row(60, 10), row(60, 20)]),
            Err(MarginError::Duplicate)
        );
    }

    #[test]
    fn the_share_is_counted_back_through_free_time() {
        // the M2 example: ≥ 40 h → 20%, 80 h left and 4 h a day of free time
        let margin = table(&[(40, 20)]);
        let free = FreeTime::new(Week::EveryDay(hours(4)), vec![]).unwrap();
        let due = date(2026, 11, 20);
        assert_eq!(
            margin.effective_due(hours(80), due, TODAY, &free),
            date(2026, 11, 16)
        );
        // a small task keeps its real deadline
        assert_eq!(margin.effective_due(hours(2), due, TODAY, &free), due);
    }

    #[test]
    fn days_without_free_time_make_the_margin_longer() {
        let margin = table(&[(40, 20)]);
        let vacation = Override {
            first: date(2026, 11, 17),
            last: date(2026, 11, 19),
            minutes: 0,
        };
        let free = FreeTime::new(Week::EveryDay(hours(4)), vec![vacation]).unwrap();
        // the 20th covers 4 h, the vacation nothing, and the 16th, 15th and 14th the rest
        assert_eq!(
            margin.effective_due(hours(80), date(2026, 11, 20), TODAY, &free),
            date(2026, 11, 13)
        );
    }

    #[test]
    fn part_of_a_day_rounds_to_the_nearest_day() {
        let margin = table(&[(0, 10)]);
        let free = FreeTime::new(Week::EveryDay(hours(4)), vec![]).unwrap();
        let due = date(2026, 11, 20);
        // 10% of 50 h is 5 h: one day and a quarter
        assert_eq!(
            margin.effective_due(hours(50), due, TODAY, &free),
            date(2026, 11, 19)
        );
        // 10% of 60 h is 6 h: one day and a half
        assert_eq!(
            margin.effective_due(hours(60), due, TODAY, &free),
            date(2026, 11, 18)
        );
    }

    #[test]
    fn the_margin_stops_at_today() {
        let margin = table(&[(40, 20)]);
        let free = FreeTime::new(Week::EveryDay(hours(4)), vec![]).unwrap();
        // a 4-day margin on a task due in 2 days
        let due = date(2026, 10, 30);
        assert_eq!(margin.effective_due(hours(80), due, TODAY, &free), TODAY);
        // without any free time it would count back forever
        let none = FreeTime::new(Week::EveryDay(0), vec![]).unwrap();
        assert_eq!(margin.effective_due(hours(80), due, TODAY, &none), TODAY);
        // a deadline that has passed stays
        let passed = date(2026, 10, 20);
        assert_eq!(
            margin.effective_due(hours(80), passed, TODAY, &free),
            passed
        );
    }

    #[test]
    fn switches_are_inherited_from_parent_categories() {
        // 1 → 2 → 3, and 4 on its own
        let parents = HashMap::from([(2, 1), (3, 2)]);
        let parent = |id| parents.get(&id).copied();
        let none: HashMap<i64, bool> = HashMap::new();
        assert!(applies_in(3, parent, |id| none.get(&id).copied()));
        // off for 1 is off for 2 and 3 too
        let off = HashMap::from([(1, false)]);
        assert!(!applies_in(3, parent, |id| off.get(&id).copied()));
        assert!(applies_in(4, parent, |id| off.get(&id).copied()));
        // and it can be turned back on for 3
        let back_on = HashMap::from([(1, false), (3, true)]);
        assert!(!applies_in(2, parent, |id| back_on.get(&id).copied()));
        assert!(applies_in(3, parent, |id| back_on.get(&id).copied()));
    }
}
