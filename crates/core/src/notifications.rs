//! When reminders and digests go out (N2, N3): how often each kind of reminder comes back, the
//! morning and evening digests, and the quiet hours that hold them.

use jiff::civil::{Date, Time};
use jiff::tz::TimeZone;
use jiff::{Timestamp, ToSpan};

/// How often a reminder of one kind comes back about the same task while it still applies (N2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cadence {
    /// In every digest.
    EveryDigest,
    /// In the first digest of each day.
    Daily,
    /// Every three days.
    EveryThreeDays,
    /// Once a week.
    Weekly,
    /// Never.
    Never,
}

impl Cadence {
    /// Every cadence, most often first.
    pub const ALL: [Self; 5] = [
        Self::EveryDigest,
        Self::Daily,
        Self::EveryThreeDays,
        Self::Weekly,
        Self::Never,
    ];

    /// The name the cadence is stored and sent under.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::EveryDigest => "every_digest",
            Self::Daily => "daily",
            Self::EveryThreeDays => "every_three_days",
            Self::Weekly => "weekly",
            Self::Never => "never",
        }
    }

    /// The cadence called `name`, the inverse of [`Cadence::name`].
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|cadence| cadence.name() == name)
    }

    /// Whether a reminder last sent on `last` (in the user's days, `None` if never) goes out again
    /// in a digest on `today`.
    #[must_use]
    pub fn is_due(self, last: Option<Date>, today: Date) -> bool {
        let days = match self {
            Self::EveryDigest => return true,
            Self::Never => return false,
            Self::Daily => 1,
            Self::EveryThreeDays => 3,
            Self::Weekly => 7,
        };
        last.is_none_or(|last| last.saturating_add(days.days()) <= today)
    }
}

/// The two digests of a day (N3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Slot {
    /// The morning digest.
    Morning,
    /// The evening digest.
    Evening,
}

impl Slot {
    /// The name the slot is stored and sent under.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Morning => "morning",
            Self::Evening => "evening",
        }
    }

    /// The slot called `name`, the inverse of [`Slot::name`].
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        [Self::Morning, Self::Evening]
            .into_iter()
            .find(|slot| slot.name() == name)
    }
}

/// Hours of the day when nothing goes out. They can run past midnight, such as from 22:00 to
/// 07:00 (N3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QuietHours {
    /// When they start.
    pub from: Time,
    /// When they end; the first time that isn't quiet any more.
    pub to: Time,
}

impl QuietHours {
    /// Whether `time` is in the quiet hours. When `from` and `to` are the same, no time is.
    #[must_use]
    pub fn contains(self, time: Time) -> bool {
        if self.from <= self.to {
            self.from <= time && time < self.to
        } else {
            time >= self.from || time < self.to
        }
    }
}

/// When a user's digests go out (N3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DigestTimes {
    /// The time of the morning digest; `None` when it's turned off.
    pub morning: Option<Time>,
    /// The time of the evening digest; `None` when it's turned off.
    pub evening: Option<Time>,
    /// The quiet hours; `None` when there are none.
    pub quiet: Option<QuietHours>,
}

/// How far back a digest that was missed, while the server wasn't running, is still sent.
const CATCH_UP_DAYS: i64 = 2;

impl DigestTimes {
    /// The latest digest after `since` and at or before `now`, with when it was due: the time it
    /// goes out at in the user's time zone `tz`. A digest that falls in the quiet hours doesn't go
    /// out; what it would have held waits for the next one. Of several digests missed in a row
    /// only the latest goes out, and only if it was due within the last two days.
    #[must_use]
    pub fn due(
        &self,
        tz: &TimeZone,
        since: Timestamp,
        now: Timestamp,
    ) -> Option<(Slot, Timestamp)> {
        let today = now.to_zoned(tz.clone()).date();
        let first = today.saturating_sub(CATCH_UP_DAYS.days());
        let mut latest = None;
        let mut date = first;
        while date <= today {
            for (slot, time) in [(Slot::Morning, self.morning), (Slot::Evening, self.evening)] {
                let Some(time) = time else {
                    continue;
                };
                if self.quiet.is_some_and(|quiet| quiet.contains(time)) {
                    continue;
                }
                let Ok(at) = date.to_datetime(time).to_zoned(tz.clone()) else {
                    continue;
                };
                let at = at.timestamp();
                if since < at && at <= now && latest.is_none_or(|(_, latest)| at > latest) {
                    latest = Some((slot, at));
                }
            }
            date = date.saturating_add(1.day());
        }
        latest
    }
}

#[cfg(test)]
mod tests {
    use jiff::civil::{date, time};

    use super::*;

    fn ts(s: &str) -> Timestamp {
        s.parse().unwrap()
    }

    #[test]
    fn cadences_wait_their_number_of_days() {
        let today = date(2026, 11, 2);
        assert!(Cadence::EveryDigest.is_due(Some(today), today));
        assert!(!Cadence::Never.is_due(None, today));

        assert!(Cadence::Daily.is_due(None, today));
        assert!(!Cadence::Daily.is_due(Some(today), today));
        assert!(Cadence::Daily.is_due(Some(date(2026, 11, 1)), today));

        assert!(!Cadence::EveryThreeDays.is_due(Some(date(2026, 10, 31)), today));
        assert!(Cadence::EveryThreeDays.is_due(Some(date(2026, 10, 30)), today));
        assert!(!Cadence::Weekly.is_due(Some(date(2026, 10, 27)), today));
        assert!(Cadence::Weekly.is_due(Some(date(2026, 10, 26)), today));
    }

    #[test]
    fn names_round_trip() {
        for cadence in Cadence::ALL {
            assert_eq!(Cadence::from_name(cadence.name()), Some(cadence));
        }
        for slot in [Slot::Morning, Slot::Evening] {
            assert_eq!(Slot::from_name(slot.name()), Some(slot));
        }
        assert_eq!(Cadence::from_name("hourly"), None);
    }

    #[test]
    fn quiet_hours_can_run_past_midnight() {
        let night = QuietHours {
            from: time(22, 0, 0, 0),
            to: time(7, 0, 0, 0),
        };
        assert!(night.contains(time(22, 0, 0, 0)));
        assert!(night.contains(time(3, 0, 0, 0)));
        assert!(!night.contains(time(7, 0, 0, 0)));
        assert!(!night.contains(time(12, 0, 0, 0)));

        let lunch = QuietHours {
            from: time(12, 0, 0, 0),
            to: time(13, 0, 0, 0),
        };
        assert!(lunch.contains(time(12, 30, 0, 0)));
        assert!(!lunch.contains(time(13, 0, 0, 0)));

        let none = QuietHours {
            from: time(9, 0, 0, 0),
            to: time(9, 0, 0, 0),
        };
        assert!(!none.contains(time(9, 0, 0, 0)));
    }

    fn times() -> DigestTimes {
        DigestTimes {
            morning: Some(time(8, 0, 0, 0)),
            evening: Some(time(18, 0, 0, 0)),
            quiet: Some(QuietHours {
                from: time(22, 0, 0, 0),
                to: time(7, 0, 0, 0),
            }),
        }
    }

    #[test]
    fn the_latest_digest_since_the_last_one_is_due() {
        let warsaw = TimeZone::get("Europe/Warsaw").unwrap();
        // 08:00 in Warsaw is 07:00 UTC in November
        let since = ts("2026-11-01T18:00:00Z");
        assert_eq!(
            times().due(&warsaw, since, ts("2026-11-02T06:59:00Z")),
            None
        );
        assert_eq!(
            times().due(&warsaw, since, ts("2026-11-02T07:00:00Z")),
            Some((Slot::Morning, ts("2026-11-02T07:00:00Z")))
        );
        // once sent, it isn't due again
        let sent = ts("2026-11-02T07:00:30Z");
        assert_eq!(times().due(&warsaw, sent, ts("2026-11-02T12:00:00Z")), None);
        assert_eq!(
            times().due(&warsaw, sent, ts("2026-11-02T17:00:00Z")),
            Some((Slot::Evening, ts("2026-11-02T17:00:00Z")))
        );
    }

    #[test]
    fn a_digest_in_the_quiet_hours_doesnt_go_out() {
        let utc = TimeZone::UTC;
        let late = DigestTimes {
            evening: Some(time(23, 0, 0, 0)),
            ..times()
        };
        let since = ts("2026-11-01T08:00:00Z");
        assert_eq!(late.due(&utc, since, ts("2026-11-01T23:30:00Z")), None);
        assert_eq!(
            late.due(&utc, since, ts("2026-11-02T08:00:00Z")),
            Some((Slot::Morning, ts("2026-11-02T08:00:00Z")))
        );
    }

    #[test]
    fn missed_digests_go_out_once_and_not_from_long_ago() {
        let utc = TimeZone::UTC;
        // the server was down over three digests: only the latest goes out
        assert_eq!(
            times().due(&utc, ts("2026-11-01T08:00:00Z"), ts("2026-11-02T12:00:00Z")),
            Some((Slot::Morning, ts("2026-11-02T08:00:00Z")))
        );
        let off = DigestTimes {
            morning: None,
            evening: None,
            quiet: None,
        };
        assert_eq!(
            off.due(&utc, ts("2026-11-01T08:00:00Z"), ts("2026-11-02T12:00:00Z")),
            None
        );
        // a week down: only the latest digest goes out, as it's from within two days
        let evening_only = DigestTimes {
            morning: None,
            ..times()
        };
        assert_eq!(
            evening_only.due(&utc, ts("2026-10-20T08:00:00Z"), ts("2026-11-02T12:00:00Z")),
            Some((Slot::Evening, ts("2026-11-01T18:00:00Z")))
        );
    }
}
