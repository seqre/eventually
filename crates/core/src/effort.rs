//! Effort: the estimate, the remaining effort and check-ins (T1, T3–T5), and a parent's effort
//! rolled up from its sub-tasks (T6).
//!
//! Effort is kept in whole minutes. The API speaks hours with fractions (T1), which are converted
//! at the edge with [`minutes_from_hours`] and [`hours_from_minutes`], so sums of check-ins never
//! drift the way sums of fractional hours would.

/// The most effort a single value can hold: 10 000 hours.
pub const MAX_MINUTES: i64 = 10_000 * 60;

/// Converts hours into whole minutes, rounded to the nearest minute.
///
/// Returns `None` for values that aren't a number between 0 and [`MAX_MINUTES`].
#[must_use]
pub fn minutes_from_hours(hours: f64) -> Option<i64> {
    let minutes = (hours * 60.0).round();
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_precision_loss,
        reason = "the value is checked to be a whole number within range first"
    )]
    (minutes.is_finite() && (0.0..=MAX_MINUTES as f64).contains(&minutes)).then_some(minutes as i64)
}

/// Converts minutes into hours.
#[must_use]
pub fn hours_from_minutes(minutes: i64) -> f64 {
    #[expect(
        clippy::cast_precision_loss,
        reason = "effort stays far below 2^52 minutes"
    )]
    let minutes = minutes as f64;
    minutes / 60.0
}

/// A task's estimate and its remaining effort, in minutes.
///
/// Either both are set, or the task is unestimated and neither is (T3). Time spent isn't part of
/// it: that is the sum of the task's check-ins.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Effort {
    estimate: Option<i64>,
    remaining: Option<i64>,
}

/// Remaining effort was set on a task without an estimate.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("the task has no estimate, so it has no remaining effort to set")]
pub struct Unestimated;

impl Effort {
    /// A task estimated at `estimate` minutes, all of which are still to do.
    #[must_use]
    pub fn estimated(estimate: i64) -> Self {
        Self {
            estimate: Some(estimate),
            remaining: Some(estimate),
        }
    }

    /// The effort as stored. A remaining effort without an estimate is dropped, and an estimate
    /// without a remaining effort counts as untouched.
    #[must_use]
    pub fn from_stored(estimate: Option<i64>, remaining: Option<i64>) -> Self {
        match estimate {
            Some(estimate) => Self {
                estimate: Some(estimate),
                remaining: Some(remaining.unwrap_or(estimate)),
            },
            None => Self::default(),
        }
    }

    /// The original estimate (T4); `None` for an unestimated task.
    #[must_use]
    pub fn estimate(self) -> Option<i64> {
        self.estimate
    }

    /// The effort still left (T4); `None` for an unestimated task.
    #[must_use]
    pub fn remaining(self) -> Option<i64> {
        self.remaining
    }

    /// Changes the estimate, or removes it with `None`.
    ///
    /// A first estimate is all still to do, even if time was already logged on the task. A
    /// changed estimate moves the remaining effort by the same amount, so the work done so far
    /// stays as it was, but never below zero.
    pub fn set_estimate(&mut self, estimate: Option<i64>) {
        *self = match (estimate, self.estimate, self.remaining) {
            (Some(new), Some(old), Some(remaining)) => Self {
                estimate: Some(new),
                remaining: Some(remaining.saturating_add(new - old).max(0)),
            },
            (Some(new), _, _) => Self::estimated(new),
            (None, _, _) => Self::default(),
        };
    }

    /// Overrides the remaining effort (T5). It may be more than the estimate.
    ///
    /// # Errors
    ///
    /// Returns [`Unestimated`] if the task has no estimate.
    pub fn set_remaining(&mut self, remaining: i64) -> Result<(), Unestimated> {
        if self.estimate.is_none() {
            return Err(Unestimated);
        }
        self.remaining = Some(remaining);
        Ok(())
    }

    /// Takes a check-in of `minutes` off the remaining effort, down to zero (T5), and returns how
    /// much it took off, so [`Effort::undo_check_in`] can give exactly that back. An unestimated
    /// task has nothing to take off.
    pub fn check_in(&mut self, minutes: i64) -> Option<i64> {
        let remaining = self.remaining.as_mut()?;
        let taken = minutes.min(*remaining).max(0);
        *remaining -= taken;
        Some(taken)
    }

    /// Gives back what a check-in took off the remaining effort.
    pub fn undo_check_in(&mut self, taken: Option<i64>) {
        if let (Some(remaining), Some(taken)) = (self.remaining.as_mut(), taken) {
            *remaining = remaining.saturating_add(taken);
        }
    }
}

/// A sub-task as its parent's effort counts it (T6).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SubTask {
    /// The sub-task's effort, itself rolled up if it has sub-tasks of its own.
    pub effort: Effort,
    /// Whether it is still open.
    pub open: bool,
    /// Whether it was rejected; a rejected sub-task's estimate no longer counts.
    pub rejected: bool,
}

impl Effort {
    /// The effort of a task with sub-tasks (T6), from its own effort and theirs. Its estimate is
    /// its own or the sum of its sub-tasks' estimates that aren't rejected, whichever is greater.
    /// Its remaining effort is the sum of its open sub-tasks' remaining effort plus the part of
    /// its own remaining effort that the sub-tasks' estimates don't cover yet. It is unestimated
    /// only when it and all its sub-tasks are.
    #[must_use]
    pub fn rolled_up(own: Self, sub_tasks: impl IntoIterator<Item = SubTask>) -> Self {
        let mut covered = None::<i64>;
        let mut remaining = None::<i64>;
        for sub_task in sub_tasks {
            if let Some(estimate) = sub_task.effort.estimate
                && !sub_task.rejected
            {
                covered = Some(covered.unwrap_or(0).saturating_add(estimate));
            }
            if let Some(left) = sub_task.effort.remaining
                && sub_task.open
            {
                remaining = Some(remaining.unwrap_or(0).saturating_add(left));
            }
        }
        let uncovered = own.remaining.map(|own| (own - covered.unwrap_or(0)).max(0));
        let estimate = match (own.estimate, covered) {
            (Some(own), Some(covered)) => Some(own.max(covered)),
            (own, covered) => own.or(covered),
        };
        match estimate {
            Some(estimate) => Self {
                estimate: Some(estimate),
                remaining: Some(
                    remaining
                        .unwrap_or(0)
                        .saturating_add(uncovered.unwrap_or(0)),
                ),
            },
            None => Self::default(),
        }
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    #[test]
    fn hours_are_rounded_to_whole_minutes() {
        assert_eq!(minutes_from_hours(10.0), Some(600));
        assert_eq!(minutes_from_hours(0.25), Some(15));
        assert_eq!(minutes_from_hours(1.0 / 12.0), Some(5));
        assert_eq!(minutes_from_hours(0.0), Some(0));
        assert_eq!(minutes_from_hours(-0.5), None);
        assert_eq!(minutes_from_hours(f64::NAN), None);
        assert_eq!(minutes_from_hours(f64::INFINITY), None);
        assert_eq!(minutes_from_hours(10_001.0), None);
        assert!((hours_from_minutes(90) - 1.5).abs() < f64::EPSILON);
    }

    #[test]
    fn check_ins_take_off_remaining_effort() {
        let mut effort = Effort::estimated(600);
        assert_eq!(effort.check_in(60), Some(60));
        assert_eq!(effort.check_in(60), Some(60));
        assert_eq!(effort.remaining(), Some(480));
        assert_eq!(effort.estimate(), Some(600));
    }

    #[test]
    fn a_check_in_longer_than_what_is_left_ends_at_zero() {
        let mut effort = Effort::estimated(30);
        assert_eq!(effort.check_in(60), Some(30));
        assert_eq!(effort.remaining(), Some(0));

        effort.undo_check_in(Some(30));
        assert_eq!(effort.remaining(), Some(30));
    }

    #[test]
    fn unestimated_tasks_have_nothing_to_take_off() {
        let mut effort = Effort::default();
        assert_eq!(effort.check_in(60), None);
        assert_eq!(effort.remaining(), None);
        assert_eq!(effort.set_remaining(60), Err(Unestimated));
    }

    #[test]
    fn a_first_estimate_is_all_still_to_do() {
        let mut effort = Effort::default();
        effort.check_in(60);
        effort.set_estimate(Some(600));
        assert_eq!(effort, Effort::estimated(600));
    }

    #[test]
    fn a_changed_estimate_moves_remaining_effort_with_it() {
        let mut effort = Effort::estimated(600);
        effort.check_in(120);

        effort.set_estimate(Some(720));
        assert_eq!(effort.remaining(), Some(600));

        effort.set_estimate(Some(60));
        assert_eq!(effort.remaining(), Some(0));

        effort.set_estimate(None);
        assert_eq!(effort, Effort::default());
    }

    #[test]
    fn remaining_effort_can_be_set_above_the_estimate() {
        let mut effort = Effort::estimated(600);
        effort.set_remaining(900).unwrap();
        assert_eq!(effort.remaining(), Some(900));
        assert_eq!(effort.estimate(), Some(600));
    }

    #[test]
    fn stored_effort_is_made_consistent() {
        assert_eq!(Effort::from_stored(None, Some(60)), Effort::default());
        assert_eq!(Effort::from_stored(Some(60), None), Effort::estimated(60));
        assert_eq!(
            Effort::from_stored(Some(60), Some(10)).remaining(),
            Some(10)
        );
    }

    fn sub_task(estimate: i64, remaining: i64, open: bool, rejected: bool) -> SubTask {
        SubTask {
            effort: Effort::from_stored(Some(estimate), Some(remaining)),
            open,
            rejected,
        }
    }

    #[test]
    fn a_parents_estimate_stays_counted_until_sub_tasks_cover_it() {
        // "Thesis" at 20 h with chapters of 6 h and 4 h: 6 + 4 + the 10 h not split off yet
        let thesis = Effort::rolled_up(
            Effort::estimated(1200),
            [
                sub_task(360, 360, true, false),
                sub_task(240, 240, true, false),
            ],
        );
        assert_eq!(thesis, Effort::from_stored(Some(1200), Some(1200)));

        // a completed chapter is done but still covers its part of the estimate
        let thesis = Effort::rolled_up(
            Effort::estimated(1200),
            [
                sub_task(360, 0, false, false),
                sub_task(240, 240, true, false),
            ],
        );
        assert_eq!(thesis.remaining(), Some(840));
    }

    #[test]
    fn sub_tasks_that_add_up_to_more_replace_the_estimate() {
        let effort = Effort::rolled_up(
            Effort::estimated(300),
            [
                sub_task(360, 300, true, false),
                sub_task(240, 240, true, false),
            ],
        );
        assert_eq!(effort, Effort::from_stored(Some(600), Some(540)));
    }

    #[test]
    fn rejected_sub_tasks_no_longer_count() {
        let effort = Effort::rolled_up(
            Effort::estimated(600),
            [
                sub_task(360, 360, false, true),
                sub_task(120, 120, true, false),
            ],
        );
        assert_eq!(effort, Effort::from_stored(Some(600), Some(600)));
    }

    #[test]
    fn work_done_before_splitting_still_counts() {
        let mut own = Effort::estimated(1200);
        own.check_in(300);
        let effort = Effort::rolled_up(own, [sub_task(360, 360, true, false)]);
        assert_eq!(effort, Effort::from_stored(Some(1200), Some(900)));
    }

    #[test]
    fn a_parent_is_unestimated_only_when_everything_is() {
        let unestimated = SubTask {
            effort: Effort::default(),
            open: true,
            rejected: false,
        };
        assert_eq!(
            Effort::rolled_up(Effort::default(), [unestimated]),
            Effort::default()
        );
        assert_eq!(
            Effort::rolled_up(
                Effort::default(),
                [unestimated, sub_task(60, 30, true, false)]
            ),
            Effort::from_stored(Some(60), Some(30))
        );
        assert_eq!(
            Effort::rolled_up(Effort::estimated(60), [unestimated]),
            Effort::estimated(60)
        );
    }

    proptest! {
        #[test]
        fn remaining_effort_never_goes_below_zero(
            estimate in 1..MAX_MINUTES,
            check_ins in prop::collection::vec(0..MAX_MINUTES, 0..8),
            new_estimate in 1..MAX_MINUTES,
        ) {
            let mut effort = Effort::estimated(estimate);
            for minutes in check_ins {
                effort.check_in(minutes);
                prop_assert!(effort.remaining().unwrap() >= 0);
            }
            effort.set_estimate(Some(new_estimate));
            prop_assert!(effort.remaining().unwrap() >= 0);
        }

        #[test]
        fn a_parent_has_at_least_what_its_open_sub_tasks_have_left(
            own in prop::option::of((0..MAX_MINUTES, 0..MAX_MINUTES)),
            sub_tasks in prop::collection::vec(
                (prop::option::of((1..MAX_MINUTES, 0..MAX_MINUTES)), any::<bool>(), any::<bool>()),
                0..8,
            ),
        ) {
            let own = own.map_or_else(Effort::default, |(estimate, remaining)| {
                Effort::from_stored(Some(estimate), Some(remaining))
            });
            let sub_tasks: Vec<SubTask> = sub_tasks
                .into_iter()
                .map(|(effort, open, rejected)| SubTask {
                    effort: effort.map_or_else(Effort::default, |(estimate, remaining)| {
                        Effort::from_stored(Some(estimate), Some(remaining))
                    }),
                    open,
                    rejected: rejected && !open,
                })
                .collect();
            let open_left: i64 = sub_tasks
                .iter()
                .filter(|sub_task| sub_task.open)
                .filter_map(|sub_task| sub_task.effort.remaining())
                .sum();
            let parent = Effort::rolled_up(own, sub_tasks.iter().copied());
            prop_assert!(parent.remaining().unwrap_or(0) >= open_left);
            prop_assert!(parent.estimate() >= own.estimate());
        }

        #[test]
        fn undoing_a_check_in_restores_remaining_effort(
            estimate in 1..MAX_MINUTES,
            minutes in 0..MAX_MINUTES,
        ) {
            let mut effort = Effort::estimated(estimate);
            let before = effort;
            let taken = effort.check_in(minutes);
            effort.undo_check_in(taken);
            prop_assert_eq!(effort, before);
        }
    }
}
