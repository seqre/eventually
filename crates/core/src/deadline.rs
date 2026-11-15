//! Deadlines: hard dates and soft windows (T9).

use jiff::ToSpan;
use jiff::civil::Date;

/// A deadline.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Deadline {
    /// A specific date, without a time of day.
    Hard(Date),
    /// A self-imposed window, starting on `start`.
    Soft {
        /// How long the window is.
        window: SoftWindow,
        /// The window's first day.
        start: Date,
    },
}

impl Deadline {
    /// The day that counts as the deadline for urgency and pacing: the hard date, or the soft
    /// window's last day.
    #[must_use]
    pub fn due(self) -> Date {
        match self {
            Self::Hard(date) => date,
            Self::Soft { window, start } => window.end(start),
        }
    }

    /// The deadline moved `days` later, as the next occurrence of a recurring task gets it
    /// (T13): a hard date by that many days, and a soft window to the one containing its last
    /// day moved by that many days.
    #[must_use]
    pub fn shifted(self, days: i64) -> Self {
        match self {
            Self::Hard(date) => Self::Hard(date.saturating_add(days.days())),
            Self::Soft { window, start } => {
                let due = window.end(start).saturating_add(days.days());
                let start = match window {
                    SoftWindow::Day | SoftWindow::ThreeDays => window.start(due),
                    SoftWindow::Week | SoftWindow::Month => window.containing(due),
                };
                Self::Soft { window, start }
            }
        }
    }

    /// A missed soft deadline moved forward by the length of its window, as many times as it
    /// takes to end on `today` or later (N4): a task due "sometime this week" that isn't done
    /// moves to next week. `None` for a hard deadline, and for a soft one that isn't missed.
    #[must_use]
    pub fn moved_forward(self, today: Date) -> Option<Self> {
        let Self::Soft { window, mut start } = self else {
            return None;
        };
        if window.end(start) >= today {
            return None;
        }
        while window.end(start) < today {
            start = window.end(start).saturating_add(1.day());
        }
        Some(Self::Soft { window, start })
    }
}

/// Whether a task whose deadline counts as `due` is due later than Next up looks ahead (P7):
/// more than two months after `today`.
#[must_use]
pub fn is_due_later(due: Date, today: Date) -> bool {
    due > today.saturating_add(2.months())
}

/// How long a soft deadline's window is. Weeks and months are calendar ones: a week runs from
/// Monday to Sunday, and a month from its first day to its last.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SoftWindow {
    /// One day.
    Day,
    /// Three days in a row.
    ThreeDays,
    /// A week, Monday to Sunday.
    Week,
    /// A calendar month.
    Month,
}

impl SoftWindow {
    /// Every window, shortest first.
    pub const ALL: [Self; 4] = [Self::Day, Self::ThreeDays, Self::Week, Self::Month];

    /// The name the window is stored and sent under.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Day => "day",
            Self::ThreeDays => "three_days",
            Self::Week => "week",
            Self::Month => "month",
        }
    }

    /// The window called `name`, the inverse of [`SoftWindow::name`].
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|window| window.name() == name)
    }

    /// Whether a window can start on `date`: a week on a Monday, a month on its first day, and
    /// the others on any day.
    #[must_use]
    pub fn can_start_on(self, date: Date) -> bool {
        self.containing(date) == date
    }

    /// The first day of the window that contains `date`: its week's Monday or its month's first
    /// day, or `date` itself for the shorter windows.
    #[must_use]
    pub fn containing(self, date: Date) -> Date {
        match self {
            Self::Day | Self::ThreeDays => date,
            Self::Week => {
                date.saturating_sub(i64::from(date.weekday().to_monday_zero_offset()).days())
            }
            Self::Month => date.first_of_month(),
        }
    }

    /// The last day of the window starting on `start`.
    #[must_use]
    pub fn end(self, start: Date) -> Date {
        match self {
            Self::Day => start,
            Self::ThreeDays => start.saturating_add(2.days()),
            Self::Week => start.saturating_add(6.days()),
            Self::Month => start.last_of_month(),
        }
    }

    /// The first day of the window ending on `end`, the inverse of [`SoftWindow::end`].
    #[must_use]
    pub fn start(self, end: Date) -> Date {
        match self {
            Self::Day => end,
            Self::ThreeDays => end.saturating_sub(2.days()),
            Self::Week => end.saturating_sub(6.days()),
            Self::Month => end.first_of_month(),
        }
    }
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;

    use super::*;

    #[test]
    fn soft_windows_end_on_their_last_day() {
        // 2026-11-02 is a Monday
        let monday = date(2026, 11, 2);
        assert_eq!(SoftWindow::Day.end(monday), monday);
        assert_eq!(SoftWindow::ThreeDays.end(monday), date(2026, 11, 4));
        assert_eq!(SoftWindow::Week.end(monday), date(2026, 11, 8));
        assert_eq!(SoftWindow::Month.end(date(2026, 2, 1)), date(2026, 2, 28));

        for window in SoftWindow::ALL {
            let start = window.containing(date(2026, 11, 5));
            assert_eq!(window.start(window.end(start)), start, "{window:?}");
        }
    }

    #[test]
    fn weeks_start_on_monday_and_months_on_the_first() {
        assert_eq!(
            SoftWindow::Week.containing(date(2026, 11, 8)),
            date(2026, 11, 2)
        );
        assert_eq!(
            SoftWindow::Week.containing(date(2026, 11, 2)),
            date(2026, 11, 2)
        );
        assert!(SoftWindow::Week.can_start_on(date(2026, 11, 2)));
        assert!(!SoftWindow::Week.can_start_on(date(2026, 11, 3)));
        assert!(SoftWindow::Month.can_start_on(date(2026, 11, 1)));
        assert!(!SoftWindow::Month.can_start_on(date(2026, 11, 2)));
        assert!(SoftWindow::ThreeDays.can_start_on(date(2026, 11, 3)));
    }

    #[test]
    fn due_later_is_more_than_two_months_ahead() {
        let today = date(2026, 11, 15);
        assert!(!is_due_later(date(2027, 1, 15), today));
        assert!(is_due_later(date(2027, 1, 16), today));
        assert!(!is_due_later(date(2026, 11, 1), today));
        // the end of a longer month goes to the end of a shorter one
        assert!(!is_due_later(date(2027, 2, 28), date(2026, 12, 31)));
        assert!(is_due_later(date(2027, 3, 1), date(2026, 12, 31)));
    }

    #[test]
    fn the_due_day_is_the_hard_date_or_the_windows_last_day() {
        assert_eq!(Deadline::Hard(date(2026, 11, 3)).due(), date(2026, 11, 3));
        let soft = Deadline::Soft {
            window: SoftWindow::Week,
            start: date(2026, 11, 2),
        };
        assert_eq!(soft.due(), date(2026, 11, 8));
    }

    #[test]
    fn shifted_deadlines_keep_their_offset() {
        assert_eq!(
            Deadline::Hard(date(2026, 11, 5)).shifted(30),
            Deadline::Hard(date(2026, 12, 5))
        );
        let week = Deadline::Soft {
            window: SoftWindow::Week,
            start: date(2026, 11, 2),
        };
        assert_eq!(
            week.shifted(7),
            Deadline::Soft {
                window: SoftWindow::Week,
                start: date(2026, 11, 9),
            }
        );
        // a month ending on the 31st moved by 30 days is still the next month
        let october = Deadline::Soft {
            window: SoftWindow::Month,
            start: date(2026, 10, 1),
        };
        assert_eq!(october.shifted(30).due(), date(2026, 11, 30));
        let three = Deadline::Soft {
            window: SoftWindow::ThreeDays,
            start: date(2026, 11, 3),
        };
        assert_eq!(three.shifted(5).due(), date(2026, 11, 10));
    }

    #[test]
    fn missed_soft_deadlines_move_forward_by_their_window() {
        let soft = |window, start| Deadline::Soft { window, start };
        // Sunday 8 Nov ends the week; on Monday it's missed and moves to the next week
        let week = soft(SoftWindow::Week, date(2026, 11, 2));
        assert_eq!(week.moved_forward(date(2026, 11, 8)), None);
        assert_eq!(
            week.moved_forward(date(2026, 11, 9)),
            Some(soft(SoftWindow::Week, date(2026, 11, 9)))
        );
        // missed by more than a window: as many as it takes
        assert_eq!(
            week.moved_forward(date(2026, 11, 20)),
            Some(soft(SoftWindow::Week, date(2026, 11, 16)))
        );
        assert_eq!(
            soft(SoftWindow::Month, date(2026, 1, 1)).moved_forward(date(2026, 2, 1)),
            Some(soft(SoftWindow::Month, date(2026, 2, 1)))
        );
        assert_eq!(
            soft(SoftWindow::ThreeDays, date(2026, 11, 2)).moved_forward(date(2026, 11, 5)),
            Some(soft(SoftWindow::ThreeDays, date(2026, 11, 5)))
        );
        assert_eq!(
            soft(SoftWindow::Day, date(2026, 11, 2)).moved_forward(date(2026, 11, 4)),
            Some(soft(SoftWindow::Day, date(2026, 11, 4)))
        );
        assert_eq!(
            Deadline::Hard(date(2026, 11, 2)).moved_forward(date(2026, 11, 9)),
            None
        );
    }

    #[test]
    fn window_names_round_trip() {
        for window in SoftWindow::ALL {
            assert_eq!(SoftWindow::from_name(window.name()), Some(window));
        }
        assert_eq!(SoftWindow::from_name("year"), None);
    }
}
