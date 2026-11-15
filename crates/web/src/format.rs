//! Dates and time zones, through the browser's `Intl`, so they follow the locale's conventions.

use jiff::civil::Date;
use jiff::{Timestamp, ToSpan};
use js_sys::{Array, Function, Intl, Object, Reflect};
use wasm_bindgen::{JsCast, JsValue};

/// A date as it appears next to a task, such as "Tue 3 Nov"; with the year when it isn't `today`'s.
pub(crate) fn date(date: Date, today: Date, locale: &str) -> String {
    let mut options = vec![("weekday", "short"), ("day", "numeric"), ("month", "short")];
    if date.year() != today.year() {
        options.push(("year", "numeric"));
    }
    noon(date)
        .to_locale_date_string(locale, &object(&options))
        .as_string()
        .unwrap_or_default()
}

/// A date in full, such as "Tuesday 27 October", for the line under a page's title.
pub(crate) fn long_date(date: Date, locale: &str) -> String {
    let options = [("weekday", "long"), ("day", "numeric"), ("month", "long")];
    noon(date)
        .to_locale_date_string(locale, &object(&options))
        .as_string()
        .unwrap_or_default()
}

/// A date without its weekday, such as "16 Nov"; with the year when it isn't `today`'s.
pub(crate) fn short_date(date: Date, today: Date, locale: &str) -> String {
    let mut options = vec![("day", "numeric"), ("month", "short")];
    if date.year() != today.year() {
        options.push(("year", "numeric"));
    }
    noon(date)
        .to_locale_date_string(locale, &object(&options))
        .as_string()
        .unwrap_or_default()
}

/// A month by its name, such as "December"; with the year when it isn't `today`'s.
pub(crate) fn month(date: Date, today: Date, locale: &str) -> String {
    let mut options = vec![("month", "long")];
    if date.year() != today.year() {
        options.push(("year", "numeric"));
    }
    noon(date)
        .to_locale_date_string(locale, &object(&options))
        .as_string()
        .unwrap_or_default()
}

/// A month by its short name, such as "Dec", for the Gantt chart's axis; with the year when it
/// isn't `today`'s.
pub(crate) fn short_month(date: Date, today: Date, locale: &str) -> String {
    let mut options = vec![("month", "short")];
    if date.year() != today.year() {
        options.push(("year", "numeric"));
    }
    noon(date)
        .to_locale_date_string(locale, &object(&options))
        .as_string()
        .unwrap_or_default()
}

/// A few days in a row, such as "29–31 Oct", in the locale's way of writing ranges.
pub(crate) fn day_range(first: Date, last: Date, today: Date, locale: &str) -> String {
    let mut options = vec![("day", "numeric"), ("month", "short")];
    if last.year() != today.year() {
        options.push(("year", "numeric"));
    }
    let range = Intl::DateTimeFormat::new(&Array::of1(&locale.into()), &object(&options));
    Reflect::get(&range, &"formatRange".into())
        .ok()
        .and_then(|function| function.dyn_into::<Function>().ok())
        .and_then(|function| function.call2(&range, &noon(first), &noon(last)).ok())
        .and_then(|text| text.as_string())
        .unwrap_or_else(|| {
            format!(
                "{} – {}",
                short_date(first, today, locale),
                short_date(last, today, locale)
            )
        })
}

/// The time of day of `timestamp` in `time_zone`, such as "18:10".
pub(crate) fn time(timestamp: Timestamp, time_zone: &str, locale: &str) -> String {
    #[expect(
        clippy::cast_precision_loss,
        reason = "milliseconds since 1970 fit in an f64"
    )]
    let instant = js_sys::Date::new(&JsValue::from_f64(timestamp.as_millisecond() as f64));
    let options = [
        ("timeZone", time_zone),
        ("hour", "numeric"),
        ("minute", "2-digit"),
    ];
    instant
        .to_locale_time_string_with_options(locale, &object(&options))
        .as_string()
        .unwrap_or_default()
}

/// Noon of `date`, so the date is the same in every time zone the browser could be in.
/// A day in the profile's axis, such as "Tue 27".
pub(crate) fn weekday_day(date: Date, locale: &str) -> String {
    let options = [("weekday", "short"), ("day", "numeric")];
    noon(date)
        .to_locale_date_string(locale, &object(&options))
        .as_string()
        .unwrap_or_default()
}

/// A weekday by its name, such as "Mon", or "Monday" when `long`; `date` is a day that falls on
/// it.
pub(crate) fn weekday_name(date: Date, long: bool, locale: &str) -> String {
    let width = if long { "long" } else { "short" };
    noon(date)
        .to_locale_date_string(locale, &object(&[("weekday", width)]))
        .as_string()
        .unwrap_or_default()
}

/// A day's initial, such as "T", for the profile's axis on a phone.
pub(crate) fn weekday_letter(date: Date, locale: &str) -> String {
    noon(date)
        .to_locale_date_string(locale, &object(&[("weekday", "narrow")]))
        .as_string()
        .unwrap_or_default()
}

/// A number with at most one decimal, such as "2.4" or "3", in the locale's way of writing it.
pub(crate) fn tenths(value: f64, locale: &str) -> String {
    let format = Intl::NumberFormat::new(
        &Array::of1(&locale.into()),
        &object(&[("maximumFractionDigits", "1")]),
    );
    format
        .format()
        .call1(&format, &JsValue::from_f64(value))
        .ok()
        .and_then(|text| text.as_string())
        .unwrap_or_else(|| format!("{value:.1}"))
}

fn noon(date: Date) -> js_sys::Date {
    js_sys::Date::new_with_year_month_day_hr_min(
        u32::try_from(date.year()).unwrap_or_default(),
        i32::from(date.month()) - 1,
        i32::from(date.day()),
        12,
        0,
    )
}

/// The day `timestamp` counts for in `time_zone` when days end at `day_end` o'clock (S8): its
/// date there, or the day before when it falls after midnight but before the day ends.
pub(crate) fn date_in(timestamp: Timestamp, time_zone: &str, day_end: u8) -> Date {
    let millis = timestamp.as_millisecond();
    #[expect(
        clippy::cast_precision_loss,
        reason = "milliseconds since 1970 fit in an f64"
    )]
    let instant = js_sys::Date::new(&JsValue::from_f64(millis as f64));
    let options = [
        ("timeZone", time_zone),
        ("year", "numeric"),
        ("month", "numeric"),
        ("day", "numeric"),
        ("hour", "numeric"),
        ("hourCycle", "h23"),
    ];
    // constructed through `Reflect`, since an unknown time zone throws
    let format = intl("DateTimeFormat")
        .and_then(|constructor| {
            Reflect::construct(
                &constructor,
                &Array::of2(&"en-US".into(), &object(&options)),
            )
            .ok()
        })
        .and_then(|format| format.dyn_into::<Intl::DateTimeFormat>().ok());
    // a time zone the browser doesn't know falls back to UTC
    let Some(format) = format else {
        let zoned = timestamp.to_zoned(jiff::tz::TimeZone::UTC);
        return before_day_end(zoned.date(), zoned.hour(), day_end);
    };

    let mut year = 1970;
    let mut month = 1;
    let mut day = 1;
    let mut hour = 12;
    for part in format.format_to_parts(&instant).iter() {
        let get = |key: &str| {
            Reflect::get(&part, &key.into())
                .ok()
                .and_then(|value| value.as_string())
                .unwrap_or_default()
        };
        let value = get("value");
        match get("type").as_str() {
            "year" => year = value.parse().unwrap_or(year),
            "month" => month = value.parse().unwrap_or(month),
            "day" => day = value.parse().unwrap_or(day),
            "hour" => hour = value.parse().unwrap_or(hour),
            _ => {}
        }
    }
    before_day_end(
        Date::new(year, month, day).unwrap_or_default(),
        hour,
        day_end,
    )
}

/// The day an hour of `date` counts for: the day before until the day ends at `day_end`.
fn before_day_end(date: Date, hour: i8, day_end: u8) -> Date {
    if i16::from(hour) < i16::from(day_end) {
        date.saturating_sub(1.day())
    } else {
        date
    }
}

/// Today in `time_zone`, when days end at `day_end` o'clock.
pub(crate) fn today(time_zone: &str, day_end: u8) -> Date {
    #[expect(
        clippy::cast_possible_truncation,
        reason = "the clock is in whole milliseconds"
    )]
    let now = Timestamp::from_millisecond(js_sys::Date::now() as i64).unwrap_or_default();
    date_in(now, time_zone, day_end)
}

/// The IANA time zone the browser is set to, such as `Europe/Warsaw`.
pub(crate) fn browser_time_zone() -> String {
    let options = Intl::DateTimeFormat::new(&Array::new(), &Object::new()).resolved_options();
    Reflect::get(&options, &"timeZone".into())
        .ok()
        .and_then(|zone| zone.as_string())
        .unwrap_or_else(|| "UTC".to_owned())
}

/// Every IANA time zone the browser knows, sorted, with `UTC` among them.
pub(crate) fn time_zones() -> Vec<String> {
    let supported = intl("supportedValuesOf")
        .and_then(|function| function.call1(&JsValue::UNDEFINED, &"timeZone".into()).ok())
        .and_then(|zones| zones.dyn_into::<Array>().ok());
    let mut zones: Vec<String> = supported
        .map(|zones| zones.iter().filter_map(|zone| zone.as_string()).collect())
        .unwrap_or_default();
    if !zones.iter().any(|zone| zone == "UTC") {
        zones.push("UTC".to_owned());
    }
    zones.sort();
    zones
}

/// A function of the global `Intl` object, such as its `DateTimeFormat` constructor.
fn intl(name: &str) -> Option<Function> {
    let intl = Reflect::get(&js_sys::global(), &"Intl".into()).ok()?;
    Reflect::get(&intl, &name.into()).ok()?.dyn_into().ok()
}

fn object(entries: &[(&str, &str)]) -> Object {
    let object = Object::new();
    for (key, value) in entries {
        // setting a property on a fresh object can't fail
        let _ = Reflect::set(&object, &(*key).into(), &(*value).into());
    }
    object
}
