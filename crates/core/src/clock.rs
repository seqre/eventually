use std::fmt::Debug;
use std::sync::{Arc, Mutex, PoisonError};

use jiff::civil::Date;
use jiff::tz::TimeZone;
use jiff::{SignedDuration, Timestamp, ToSpan};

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

/// How a user's time divides into days (S8): their time zone, and the hour their day ends, so
/// that what happens after midnight but before that hour counts for the day before.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Days {
    time_zone: TimeZone,
    end: i8,
}

impl Days {
    /// The latest hour a day can end at: 6:00.
    pub const LATEST_END: i8 = 6;

    /// Days in `time_zone` that end at `end` o'clock, from 0 for midnight to
    /// [`Days::LATEST_END`]; an hour outside that is taken as the nearest one in it.
    #[must_use]
    pub fn new(time_zone: TimeZone, end: i8) -> Self {
        Self {
            time_zone,
            end: end.clamp(0, Self::LATEST_END),
        }
    }

    /// Days in `time_zone` that end at midnight.
    #[must_use]
    pub fn at_midnight(time_zone: TimeZone) -> Self {
        Self::new(time_zone, 0)
    }

    /// The time zone.
    #[must_use]
    pub fn time_zone(&self) -> &TimeZone {
        &self.time_zone
    }

    /// The day `at` counts for: its date in the time zone, or the day before when it falls after
    /// midnight but before the day ends.
    #[must_use]
    pub fn date_of(&self, at: Timestamp) -> Date {
        let zoned = at.to_zoned(self.time_zone.clone());
        if zoned.hour() < self.end {
            zoned.date().saturating_sub(1.day())
        } else {
            zoned.date()
        }
    }

    /// Today according to `clock`.
    #[must_use]
    pub fn today(&self, clock: &dyn Clock) -> Date {
        self.date_of(clock.now())
    }

    /// The moment something done on `day` is stamped with: `now` for today, and the same time of
    /// day on an earlier day, so that it counts for that day too. `None` for a day still to come,
    /// and for one too long ago to have a moment.
    #[must_use]
    pub fn moment_on(&self, day: Date, now: Timestamp) -> Option<Timestamp> {
        let today = self.date_of(now);
        if day > today {
            return None;
        }
        if day == today {
            return Some(now);
        }
        let now = now.to_zoned(self.time_zone.clone());
        // after midnight but before the day ends, the time of day is on the calendar day after
        let calendar_day = if now.date() == today {
            day
        } else {
            day.saturating_add(1.day())
        };
        calendar_day
            .to_datetime(now.time())
            .to_zoned(self.time_zone.clone())
            .ok()
            .map(|moment| moment.timestamp())
    }
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;

    use super::*;

    fn tz(name: &str) -> TimeZone {
        TimeZone::get(name).unwrap()
    }

    fn today(clock: &dyn Clock, time_zone: TimeZone) -> Date {
        Days::at_midnight(time_zone).today(clock)
    }

    #[test]
    fn today_depends_on_the_time_zone() {
        let clock = FakeClock::new("2026-10-24T22:30:00Z".parse().unwrap());

        assert_eq!(today(&clock, tz("Europe/Warsaw")), date(2026, 10, 25));
        assert_eq!(today(&clock, tz("America/New_York")), date(2026, 10, 24));
        assert_eq!(today(&clock, TimeZone::UTC), date(2026, 10, 24));
    }

    #[test]
    fn today_across_the_date_line() {
        let clock = FakeClock::new("2026-10-24T11:30:00Z".parse().unwrap());

        assert_eq!(today(&clock, tz("Pacific/Kiritimati")), date(2026, 10, 25));
        assert_eq!(today(&clock, tz("Pacific/Pago_Pago")), date(2026, 10, 24));
    }

    #[test]
    fn a_day_can_end_after_midnight() {
        let days = Days::new(tz("Europe/Warsaw"), 3);
        let at = |s: &str| s.parse::<Timestamp>().unwrap();

        // 1:00 and 2:59 in Warsaw still count for the day before; 3:00 starts the next
        assert_eq!(days.date_of(at("2026-11-15T00:00:00Z")), date(2026, 11, 14));
        assert_eq!(days.date_of(at("2026-11-15T01:59:00Z")), date(2026, 11, 14));
        assert_eq!(days.date_of(at("2026-11-15T02:00:00Z")), date(2026, 11, 15));
        assert_eq!(days.date_of(at("2026-11-14T22:59:00Z")), date(2026, 11, 14));

        let midnight = Days::at_midnight(tz("Europe/Warsaw"));
        assert_eq!(
            midnight.date_of(at("2026-11-15T00:00:00Z")),
            date(2026, 11, 15)
        );

        assert_eq!(Days::new(TimeZone::UTC, 9), Days::new(TimeZone::UTC, 6));
    }

    #[test]
    fn moments_on_an_earlier_day_count_for_it() {
        let days = Days::new(tz("Europe/Warsaw"), 3);
        let at = |s: &str| s.parse::<Timestamp>().unwrap();

        // 1:30 on the 15th is still the 14th, so the day before is the 13th, at 1:30 on the 14th
        let now = at("2026-11-15T00:30:00Z");
        assert_eq!(days.moment_on(date(2026, 11, 14), now), Some(now));
        let moment = days.moment_on(date(2026, 11, 13), now).unwrap();
        assert_eq!(moment, at("2026-11-14T00:30:00Z"));
        assert_eq!(days.date_of(moment), date(2026, 11, 13));
        assert_eq!(days.moment_on(date(2026, 11, 15), now), None);

        // at 10:00 the time of day is on the day itself
        let now = at("2026-11-15T09:00:00Z");
        assert_eq!(
            days.moment_on(date(2026, 11, 13), now),
            Some(at("2026-11-13T09:00:00Z"))
        );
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
