//! Soft deadlines as phrases (T9): the windows the picker offers, and how a window reads next to
//! a task. Weeks run Monday to Sunday and months are calendar months, as on the server.

use eventually_api::SoftWindow;
use jiff::ToSpan;
use jiff::civil::Date;

/// The last day of the window starting on `start`.
pub(crate) fn end(window: SoftWindow, start: Date) -> Date {
    match window {
        SoftWindow::Day => start,
        SoftWindow::ThreeDays => start.saturating_add(2.days()),
        SoftWindow::Week => start.saturating_add(6.days()),
        SoftWindow::Month => start.last_of_month(),
    }
}

/// Whether a task whose own date is `due` is due later than Next up looks ahead (P7): more than
/// two months after `today`, as on the server.
pub(crate) fn is_due_later(due: Date, today: Date) -> bool {
    due > today.saturating_add(2.months())
}

/// The months "in a month…" offers: from the one after next, which the phrases don't cover, to
/// two years from now.
pub(crate) fn later_months(today: Date) -> Vec<Date> {
    let this_month = today.first_of_month();
    (2..=24)
        .map(|months| this_month.saturating_add(months.months()))
        .collect()
}

fn monday(date: Date) -> Date {
    date.saturating_sub(i64::from(date.weekday().to_monday_zero_offset()).days())
}

/// How a soft deadline reads, relative to today.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Phrase {
    Today,
    Tomorrow,
    /// A single day further away.
    Day(Date),
    NextThreeDays,
    /// Three days that don't start today: first and last.
    Days(Date, Date),
    ThisWeek,
    NextWeek,
    /// Another week, by its Monday.
    WeekOf(Date),
    ThisMonth,
    NextMonth,
    /// Another month, by its first day.
    Month(Date),
}

impl Phrase {
    pub(crate) fn of(window: SoftWindow, start: Date, today: Date) -> Self {
        let tomorrow = today.saturating_add(1.day());
        let this_week = monday(today);
        let this_month = today.first_of_month();
        match window {
            SoftWindow::Day if start == today => Self::Today,
            SoftWindow::Day if start == tomorrow => Self::Tomorrow,
            SoftWindow::Day => Self::Day(start),
            SoftWindow::ThreeDays if start == today => Self::NextThreeDays,
            SoftWindow::ThreeDays => Self::Days(start, end(window, start)),
            SoftWindow::Week if start == this_week => Self::ThisWeek,
            SoftWindow::Week if start == this_week.saturating_add(1.week()) => Self::NextWeek,
            SoftWindow::Week => Self::WeekOf(start),
            SoftWindow::Month if start == this_month => Self::ThisMonth,
            SoftWindow::Month if start == this_month.saturating_add(1.month()) => Self::NextMonth,
            SoftWindow::Month => Self::Month(start),
        }
    }
}

/// The soft deadlines the task page offers, the same phrases quick-add understands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SoftChoice {
    Today,
    Tomorrow,
    /// A day picked with a date field.
    OnDay,
    NextThreeDays,
    ThisWeek,
    NextWeek,
    ThisMonth,
    NextMonth,
    /// A month picked from a list.
    InMonth,
}

impl SoftChoice {
    pub(crate) const ALL: [Self; 9] = [
        Self::Today,
        Self::Tomorrow,
        Self::OnDay,
        Self::NextThreeDays,
        Self::ThisWeek,
        Self::NextWeek,
        Self::ThisMonth,
        Self::NextMonth,
        Self::InMonth,
    ];

    /// The window this choice means today; `day` is the date picked for [`SoftChoice::OnDay`],
    /// and `month` the first day of the month picked for [`SoftChoice::InMonth`].
    pub(crate) fn resolve(
        self,
        today: Date,
        day: Option<Date>,
        month: Option<Date>,
    ) -> Option<(SoftWindow, Date)> {
        let this_week = monday(today);
        let this_month = today.first_of_month();
        Some(match self {
            Self::Today => (SoftWindow::Day, today),
            Self::Tomorrow => (SoftWindow::Day, today.saturating_add(1.day())),
            Self::OnDay => (SoftWindow::Day, day?),
            Self::NextThreeDays => (SoftWindow::ThreeDays, today),
            Self::ThisWeek => (SoftWindow::Week, this_week),
            Self::NextWeek => (SoftWindow::Week, this_week.saturating_add(1.week())),
            Self::ThisMonth => (SoftWindow::Month, this_month),
            Self::NextMonth => (SoftWindow::Month, this_month.saturating_add(1.month())),
            Self::InMonth => (SoftWindow::Month, month?.first_of_month()),
        })
    }

    /// The choice a saved soft deadline is shown as, if one of the phrases means it today. A
    /// single day that isn't today or tomorrow is [`SoftChoice::OnDay`], and a month that isn't
    /// this one or the next [`SoftChoice::InMonth`].
    pub(crate) fn matching(window: SoftWindow, start: Date, today: Date) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|choice| choice.resolve(today, Some(start), Some(start)) == Some((window, start)))
    }
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;

    use super::*;

    // a Tuesday
    const TODAY: Date = date(2026, 10, 27);

    #[test]
    fn soft_deadlines_read_relative_to_today() {
        let phrase = |window, start| Phrase::of(window, start, TODAY);
        assert_eq!(phrase(SoftWindow::Day, TODAY), Phrase::Today);
        assert_eq!(
            phrase(SoftWindow::Day, date(2026, 10, 28)),
            Phrase::Tomorrow
        );
        assert_eq!(
            phrase(SoftWindow::ThreeDays, date(2026, 10, 29)),
            Phrase::Days(date(2026, 10, 29), date(2026, 10, 31))
        );
        assert_eq!(
            phrase(SoftWindow::Week, date(2026, 10, 26)),
            Phrase::ThisWeek
        );
        assert_eq!(
            phrase(SoftWindow::Week, date(2026, 11, 2)),
            Phrase::NextWeek
        );
        assert_eq!(
            phrase(SoftWindow::Week, date(2026, 11, 16)),
            Phrase::WeekOf(date(2026, 11, 16))
        );
        assert_eq!(
            phrase(SoftWindow::Month, date(2026, 10, 1)),
            Phrase::ThisMonth
        );
        assert_eq!(
            phrase(SoftWindow::Month, date(2026, 11, 1)),
            Phrase::NextMonth
        );
        assert_eq!(
            phrase(SoftWindow::Month, date(2026, 12, 1)),
            Phrase::Month(date(2026, 12, 1))
        );
    }

    #[test]
    fn choices_resolve_to_calendar_windows() {
        assert_eq!(
            SoftChoice::NextWeek.resolve(TODAY, None, None),
            Some((SoftWindow::Week, date(2026, 11, 2)))
        );
        assert_eq!(
            SoftChoice::NextMonth.resolve(date(2026, 12, 31), None, None),
            Some((SoftWindow::Month, date(2027, 1, 1)))
        );
        assert_eq!(SoftChoice::OnDay.resolve(TODAY, None, None), None);
        assert_eq!(SoftChoice::InMonth.resolve(TODAY, None, None), None);
        assert_eq!(
            SoftChoice::InMonth.resolve(TODAY, None, Some(date(2027, 3, 1))),
            Some((SoftWindow::Month, date(2027, 3, 1)))
        );
        assert_eq!(end(SoftWindow::Month, date(2026, 2, 1)), date(2026, 2, 28));
    }

    #[test]
    fn saved_deadlines_find_their_choice() {
        assert_eq!(
            SoftChoice::matching(SoftWindow::Week, date(2026, 11, 2), TODAY),
            Some(SoftChoice::NextWeek)
        );
        assert_eq!(
            SoftChoice::matching(SoftWindow::Day, date(2026, 11, 4), TODAY),
            Some(SoftChoice::OnDay)
        );
        assert_eq!(
            SoftChoice::matching(SoftWindow::Week, date(2026, 11, 16), TODAY),
            None
        );
        assert_eq!(
            SoftChoice::matching(SoftWindow::Month, date(2026, 11, 1), TODAY),
            Some(SoftChoice::NextMonth)
        );
        assert_eq!(
            SoftChoice::matching(SoftWindow::Month, date(2027, 3, 1), TODAY),
            Some(SoftChoice::InMonth)
        );
    }

    #[test]
    fn later_months_start_after_next_month() {
        let months = later_months(TODAY);
        assert_eq!(months.first(), Some(&date(2026, 12, 1)));
        assert_eq!(months.last(), Some(&date(2028, 10, 1)));
        assert!(!is_due_later(date(2026, 12, 27), TODAY));
        assert!(is_due_later(date(2026, 12, 28), TODAY));
    }
}
