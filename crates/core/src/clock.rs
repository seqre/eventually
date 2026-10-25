use std::fmt::Debug;
use std::sync::{Arc, Mutex, PoisonError};

use jiff::civil::Date;
use jiff::tz::TimeZone;
use jiff::{SignedDuration, Timestamp};

/// The source of the current time.
///
/// All date logic reads the time from a clock, so tests can fake it.
pub trait Clock: Debug + Send + Sync {
    /// Returns the current instant.
    fn now(&self) -> Timestamp;
}

/// The real clock.
#[derive(Debug, Clone, Copy, Default)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> Timestamp {
        Timestamp::now()
    }
}

/// A clock that only moves when told to.
///
/// Clones share the same time, so a test can keep one and hand another to the server.
#[derive(Debug, Clone)]
pub struct FakeClock {
    now: Arc<Mutex<Timestamp>>,
}

impl FakeClock {
    /// Creates a clock stopped at `now`.
    #[must_use]
    pub fn new(now: Timestamp) -> Self {
        Self {
            now: Arc::new(Mutex::new(now)),
        }
    }

    /// Sets the clock to `now`.
    pub fn set(&self, now: Timestamp) {
        *self.now.lock().unwrap_or_else(PoisonError::into_inner) = now;
    }

    /// Moves the clock by `by`.
    ///
    /// # Panics
    ///
    /// Panics if the result is outside the range of [`Timestamp`].
    pub fn advance(&self, by: SignedDuration) {
        let mut now = self.now.lock().unwrap_or_else(PoisonError::into_inner);
        *now = now.checked_add(by).expect("fake clock moved out of range");
    }
}

impl Clock for FakeClock {
    fn now(&self) -> Timestamp {
        *self.now.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Returns today's date in `tz` according to `clock`.
#[must_use]
pub fn today(clock: &dyn Clock, tz: &TimeZone) -> Date {
    clock.now().to_zoned(tz.clone()).date()
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;

    use super::*;

    fn tz(name: &str) -> TimeZone {
        TimeZone::get(name).unwrap()
    }

    #[test]
    fn today_depends_on_the_time_zone() {
        let clock = FakeClock::new("2026-10-24T22:30:00Z".parse().unwrap());

        assert_eq!(today(&clock, &tz("Europe/Warsaw")), date(2026, 10, 25));
        assert_eq!(today(&clock, &tz("America/New_York")), date(2026, 10, 24));
        assert_eq!(today(&clock, &TimeZone::UTC), date(2026, 10, 24));
    }

    #[test]
    fn today_across_the_date_line() {
        let clock = FakeClock::new("2026-10-24T11:30:00Z".parse().unwrap());

        assert_eq!(today(&clock, &tz("Pacific/Kiritimati")), date(2026, 10, 25));
        assert_eq!(today(&clock, &tz("Pacific/Pago_Pago")), date(2026, 10, 24));
    }

    #[test]
    fn fake_clock_clones_share_the_time() {
        let clock = FakeClock::new("2026-10-24T22:30:00Z".parse().unwrap());
        let handed_out = clock.clone();

        clock.advance(SignedDuration::from_hours(2));
        assert_eq!(handed_out.now(), "2026-10-25T00:30:00Z".parse().unwrap());

        clock.set("2027-01-01T00:00:00Z".parse().unwrap());
        assert_eq!(handed_out.now(), "2027-01-01T00:00:00Z".parse().unwrap());
    }
}
