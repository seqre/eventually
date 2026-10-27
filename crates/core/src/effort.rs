//! Effort: the estimate, the remaining effort and check-ins (T1, T3–T5).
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
