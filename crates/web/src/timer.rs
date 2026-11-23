//! The user's timer for the work on a task (T5), as the app keeps it: what the server last said,
//! and when, so a running timer counts on in the browser without asking again.

use eventually_api::Timer;

/// The timer as the server last answered, and the moment the answer came, in the browser's
/// milliseconds.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Kept {
    pub(crate) timer: Timer,
    pub(crate) fetched_ms: f64,
}

impl Kept {
    pub(crate) fn new(timer: Timer) -> Self {
        Self {
            timer,
            fetched_ms: now_ms(),
        }
    }

    /// The seconds it has measured at `now_ms`, counting on from the answer while it runs.
    pub(crate) fn elapsed(&self, now_ms: f64) -> i64 {
        if !self.timer.running {
            return self.timer.elapsed_seconds;
        }
        #[expect(
            clippy::cast_possible_truncation,
            reason = "milliseconds since an answer fit in an i64"
        )]
        let since = ((now_ms - self.fetched_ms) / 1000.0).floor().max(0.0) as i64;
        self.timer.elapsed_seconds.saturating_add(since)
    }
}

/// The browser's clock in milliseconds.
pub(crate) fn now_ms() -> f64 {
    js_sys::Date::now()
}

/// The time measured as a stopwatch shows it: `0:24:13`.
pub(crate) fn clock(seconds: i64) -> String {
    let seconds = seconds.max(0);
    format!(
        "{}:{:02}:{:02}",
        seconds / 3600,
        seconds / 60 % 60,
        seconds % 60
    )
}

#[cfg(test)]
mod tests {
    use super::clock;

    #[test]
    fn a_stopwatch_shows_hours_minutes_and_seconds() {
        assert_eq!(clock(0), "0:00:00");
        assert_eq!(clock(24 * 60 + 13), "0:24:13");
        assert_eq!(clock(10 * 3600 + 5), "10:00:05");
        assert_eq!(clock(-4), "0:00:00");
    }
}
