//! A timer for the work on a task (T5): it measures the time while it runs, can be paused and
//! resumed, and what it measured is logged as a check-in once it stops.
//!
//! A timer keeps the time of its spells before the current one and the moment the current one
//! began, so it needs nothing written while it runs and measures the same from any device.

use jiff::Timestamp;

use crate::effort::MAX_MINUTES;

/// A timer's measured time: what earlier spells added up to, and the moment the running one
/// began, `None` while it is paused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Timer {
    /// The seconds measured by the spells that have ended, before a pause.
    pub banked: i64,
    /// When the running spell began; `None` while it is paused.
    pub running_since: Option<Timestamp>,
}

impl Timer {
    /// A timer started at `now`.
    #[must_use]
    pub fn started(now: Timestamp) -> Self {
        Self {
            banked: 0,
            running_since: Some(now),
        }
    }

    /// Whether it is running, not paused.
    #[must_use]
    pub fn is_running(&self) -> bool {
        self.running_since.is_some()
    }

    /// The seconds it has measured by `now`. A clock that went back counts nothing for the
    /// running spell instead of taking time off.
    #[must_use]
    pub fn elapsed(&self, now: Timestamp) -> i64 {
        let running = self
            .running_since
            .map_or(0, |since| now.duration_since(since).as_secs().max(0));
        self.banked.saturating_add(running)
    }

    /// Pauses it at `now`, keeping what it measured; a paused timer stays as it is.
    pub fn pause(&mut self, now: Timestamp) {
        if self.is_running() {
            self.banked = self.elapsed(now);
            self.running_since = None;
        }
    }

    /// Carries on measuring from `now`; a running timer stays as it is.
    pub fn resume(&mut self, now: Timestamp) {
        if !self.is_running() {
            self.running_since = Some(now);
        }
    }
}

/// The whole minutes a check-in logs for `seconds` measured: the nearest minute, at least one,
/// so a timer stopped right away still logs a duration, and no more than an effort can hold.
#[must_use]
pub fn minutes(seconds: i64) -> i64 {
    let minutes = (seconds.max(0) + 30) / 60;
    minutes.clamp(1, MAX_MINUTES)
}

#[cfg(test)]
mod tests {
    use jiff::SignedDuration;

    use super::*;

    fn at(minutes: i64) -> Timestamp {
        Timestamp::UNIX_EPOCH + SignedDuration::from_mins(minutes)
    }

    #[test]
    fn it_measures_the_spells_it_ran_and_not_the_pauses() {
        let mut timer = Timer::started(at(0));
        assert!(timer.is_running());
        assert_eq!(timer.elapsed(at(25)), 25 * 60);

        timer.pause(at(25));
        assert!(!timer.is_running());
        assert_eq!(timer.elapsed(at(40)), 25 * 60, "a pause measures nothing");
        timer.pause(at(41));
        assert_eq!(
            timer.elapsed(at(41)),
            25 * 60,
            "pausing twice changes nothing"
        );

        timer.resume(at(40));
        timer.resume(at(45));
        assert_eq!(
            timer.elapsed(at(50)),
            35 * 60,
            "resuming twice keeps the first"
        );
    }

    #[test]
    fn a_clock_that_went_back_takes_nothing_off() {
        let mut timer = Timer::started(at(10));
        timer.pause(at(20));
        timer.resume(at(30));
        assert_eq!(timer.elapsed(at(25)), 10 * 60);
    }

    #[test]
    fn it_logs_the_nearest_minute_and_at_least_one() {
        assert_eq!(minutes(0), 1);
        assert_eq!(minutes(29), 1);
        assert_eq!(minutes(89), 1);
        assert_eq!(minutes(90), 2);
        assert_eq!(minutes(25 * 60 + 29), 25);
        assert_eq!(minutes(i64::MAX / 2), MAX_MINUTES);
    }
}
