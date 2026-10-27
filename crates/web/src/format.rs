//! Dates and time zones, through the browser's `Intl`, so they follow the locale's conventions.

use jiff::Timestamp;
use jiff::civil::Date;
use js_sys::{Array, Function, Intl, Object, Reflect};
use wasm_bindgen::{JsCast, JsValue};

/// A date as it appears next to a task, such as "Tue 3 Nov"; with the year when it isn't `today`'s.
pub(crate) fn date(date: Date, today: Date, locale: &str) -> String {
    let mut options = vec![("weekday", "short"), ("day", "numeric"), ("month", "short")];
    if date.year() != today.year() {
        options.push(("year", "numeric"));
    }
    // noon, so the date is the same in every time zone the browser could be in
    let noon = js_sys::Date::new_with_year_month_day_hr_min(
        u32::try_from(date.year()).unwrap_or_default(),
        i32::from(date.month()) - 1,
        i32::from(date.day()),
        12,
        0,
    );
    noon.to_locale_date_string(locale, &object(&options))
        .as_string()
        .unwrap_or_default()
}

/// The date of `timestamp` in `time_zone`.
pub(crate) fn date_in(timestamp: Timestamp, time_zone: &str) -> Date {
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
        return timestamp.to_zoned(jiff::tz::TimeZone::UTC).date();
    };

    let mut year = 1970;
    let mut month = 1;
    let mut day = 1;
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
            _ => {}
        }
    }
    Date::new(year, month, day).unwrap_or_default()
}

/// Today's date in `time_zone`.
pub(crate) fn today(time_zone: &str) -> Date {
    #[expect(
        clippy::cast_possible_truncation,
        reason = "the clock is in whole milliseconds"
    )]
    let now = Timestamp::from_millisecond(js_sys::Date::now() as i64).unwrap_or_default();
    date_in(now, time_zone)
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
