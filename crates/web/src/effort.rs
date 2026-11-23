//! Effort as people read and enter it (T1, T2): 5, 15 or 30 minutes, or whole hours.
//!
//! The API speaks hours with fractions; everything here works in whole minutes, as the server
//! stores them.

use jiff::SignedDuration;

/// The minute presets offered for input, below one hour.
pub(crate) const PRESETS: [i64; 3] = [5, 15, 30];

/// The durations offered after "Worked on it", in minutes.
pub(crate) const CHECK_IN_PRESETS: [i64; 4] = [15, 30, 60, 120];

/// An amount of time, ready to be put into words.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Amount {
    Minutes(i64),
    Hours(i64),
    HoursMinutes(i64, i64),
}

/// Hours from the API as whole minutes.
pub(crate) fn minutes(hours: f64) -> i64 {
    #[expect(
        clippy::cast_possible_truncation,
        reason = "effort is at most 10 000 hours"
    )]
    let minutes = (hours * 60.0).round() as i64;
    minutes
}

/// Minutes as hours for the API.
pub(crate) fn hours(minutes: i64) -> f64 {
    #[expect(
        clippy::cast_precision_loss,
        reason = "effort stays far below 2^52 minutes"
    )]
    let minutes = minutes as f64;
    minutes / 60.0
}

/// An estimate or remaining effort as it is shown: to the nearest 15 minutes, or 5 minutes for
/// what is closer to that.
pub(crate) fn rounded(minutes: i64) -> Amount {
    match minutes {
        ..=0 => Amount::Hours(0),
        1..10 => Amount::Minutes(5),
        _ => exact((minutes + 7) / 15 * 15),
    }
}

/// Time that was logged, to the minute.
pub(crate) fn exact(minutes: i64) -> Amount {
    let minutes = minutes.max(0);
    match (minutes / 60, minutes % 60) {
        (0, minutes) => Amount::Minutes(minutes),
        (hours, 0) => Amount::Hours(hours),
        (hours, minutes) => Amount::HoursMinutes(hours, minutes),
    }
}

/// Minutes as "Other…" takes them, the way quick-add writes an effort: `45m`, `1h`, `1h30m`.
pub(crate) fn written(minutes: i64) -> String {
    match exact(minutes) {
        Amount::Minutes(minutes) => format!("{minutes}m"),
        Amount::Hours(hours) => format!("{hours}h"),
        Amount::HoursMinutes(hours, minutes) => format!("{hours}h{minutes}m"),
    }
}

/// The preset nearest to `minutes`, the larger one on a tie.
fn nearest_preset(minutes: i64) -> i64 {
    PRESETS
        .into_iter()
        .rev()
        .min_by_key(|preset| (preset - minutes).abs())
        .unwrap_or(minutes)
}

/// What an effort field holds: one of the minute presets, or whole hours.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Choice {
    Preset(i64),
    Hours(i64),
}

impl Choice {
    /// The choice an amount of minutes is shown as: under 45 minutes the nearest of the minute
    /// presets, otherwise whole hours.
    pub(crate) fn of(minutes: i64) -> Self {
        match minutes {
            1..45 => Self::Preset(nearest_preset(minutes)),
            _ => Self::Hours((minutes.max(0) + 30) / 60),
        }
    }
}

/// Hours typed into an effort field: a whole number from 1 up.
pub(crate) fn parse_hours(text: &str) -> Option<i64> {
    text.trim().parse().ok().filter(|hours| *hours >= 1)
}

/// A duration typed after "Other…", as minutes: written as quick-add writes an effort (`45m`,
/// `1h30m`, `1.5h`, `90 min`), or as a bare number of hours with an optional fraction (`1.5`).
pub(crate) fn parse_duration(text: &str) -> Option<i64> {
    let text = text.trim().to_lowercase();
    let minutes = match text.replace(',', ".").parse::<f64>() {
        Ok(hours) if hours.is_finite() => minutes(hours),
        Ok(_) => return None,
        Err(_) => {
            let duration: SignedDuration = text.parse().ok()?;
            #[expect(
                clippy::cast_possible_truncation,
                reason = "saturates, and the server checks the range"
            )]
            let minutes = (duration.as_secs_f64() / 60.0).round() as i64;
            minutes
        }
    };
    (minutes >= 1).then_some(minutes)
}

/// A day's free time typed in hours, with an optional fraction, from 0 to 24 (F1), as minutes.
pub(crate) fn parse_day(text: &str) -> Option<i64> {
    let hours: f64 = text.trim().replace(',', ".").parse().ok()?;
    (hours.is_finite() && (0.0..=24.0).contains(&hours)).then(|| minutes(hours))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remaining_effort_is_rounded_for_display() {
        assert_eq!(rounded(0), Amount::Hours(0));
        assert_eq!(rounded(3), Amount::Minutes(5));
        assert_eq!(rounded(9), Amount::Minutes(5));
        assert_eq!(rounded(10), Amount::Minutes(15));
        assert_eq!(rounded(22), Amount::Minutes(15));
        assert_eq!(rounded(23), Amount::Minutes(30));
        assert_eq!(rounded(44), Amount::Minutes(45));
        assert_eq!(rounded(53), Amount::Hours(1));
        assert_eq!(rounded(80), Amount::HoursMinutes(1, 15));
        assert_eq!(rounded(89), Amount::HoursMinutes(1, 30));
        assert_eq!(rounded(480), Amount::Hours(8));
    }

    #[test]
    fn time_spent_is_shown_to_the_minute() {
        assert_eq!(exact(45), Amount::Minutes(45));
        assert_eq!(exact(120), Amount::Hours(2));
        assert_eq!(exact(90), Amount::HoursMinutes(1, 30));
    }

    #[test]
    fn fields_show_the_rounded_choice() {
        assert_eq!(Choice::of(0), Choice::Hours(0));
        assert_eq!(Choice::of(20), Choice::Preset(15));
        assert_eq!(Choice::of(44), Choice::Preset(30));
        assert_eq!(Choice::of(89), Choice::Hours(1));
        assert_eq!(Choice::of(90), Choice::Hours(2));
        assert_eq!(Choice::of(600), Choice::Hours(10));
    }

    #[test]
    fn typed_values_are_checked() {
        assert_eq!(parse_hours(" 10 "), Some(10));
        assert_eq!(parse_hours("0"), None);
        assert_eq!(parse_hours("1.5"), None);
        assert_eq!(parse_duration("1,5"), Some(90));
        assert_eq!(parse_duration("0.25"), Some(15));
        assert_eq!(parse_duration("0"), None);
        assert_eq!(parse_duration("soon"), None);
        assert_eq!(parse_duration("45m"), Some(45));
        assert_eq!(parse_duration(" 1h30m "), Some(90));
        assert_eq!(parse_duration("1h 20m"), Some(80));
        assert_eq!(parse_duration("1.5h"), Some(90));
        assert_eq!(parse_duration("90min"), Some(90));
        assert_eq!(parse_duration("2H"), Some(120));
        assert_eq!(parse_duration("0m"), None);
        assert_eq!(parse_duration("-30m"), None);
        assert_eq!(parse_duration("30"), Some(1800));
        assert_eq!(minutes(hours(95)), 95);
        assert_eq!(parse_day("2,5"), Some(150));
        assert_eq!(parse_day("0"), Some(0));
        assert_eq!(parse_day("25"), None);
        assert_eq!(parse_day(""), None);
    }
}
