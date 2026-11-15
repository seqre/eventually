//! The quick-add parser (A5): one line of text becomes a task.
//!
//! Words that mean something are taken out of the line, and the rest is the title:
//!
//! - `#name` picks the category, and `#parent/name` a category inside another one
//! - `@name` assigns the task to the member with that username, and `@me` to yourself
//! - `~2h`, `~30min` or `~1h30m` is the effort
//! - `today`, `tomorrow`, `on <day>`, `this week`, `next week`, `this month`, `next month`,
//!   `in <month>` (`in march`, `in march 2028`) and `next 3 days` are soft deadlines
//! - `due <day>` is a hard deadline
//! - `from <day>`, `from next week` or `from next month` is the start date
//! - `every ...` is a schedule the task recurs on (T12): `every day`, `every 3 days`, `every mon`,
//!   `every mon, thu`, `every weekday`, `every 2 weeks on tue`, `every month on the 15th`,
//!   `every 15th`, `every first mon`, `every last fri of the month`, `every year on 14 feb`;
//!   `every week`, `every month` and `every year` alone recur on today's weekday or date
//! - `5 days after the last time` or `every 2 weeks after last time` recurs relative to when
//!   the task was last closed
//!
//! A `<day>` is `today`, `tomorrow`, `in 3 days` (or weeks or months), a weekday (`fri` or
//! `friday`, the next one after today), a weekday in a later week (`tue in 3 weeks`, the Tuesday
//! of the week three weeks after this one), a day of the year (`1 dec`, `dec 1st` or `1.12`, day
//! first, with an optional year; without one the next to come) or a date such as `2026-11-03`.
//! Words are matched regardless of case, and each part can be given once.

use jiff::civil::{Date, Weekday};
use jiff::{SignedDuration, ToSpan};
use winnow::ascii::{Caseless, multispace0, multispace1};
use winnow::combinator::{alt, eof, peek, preceded, terminated};
use winnow::prelude::*;
use winnow::token::{literal, take_till, take_while};

use crate::deadline::{Deadline, SoftWindow};
use crate::effort::MAX_MINUTES;
use crate::recurrence::{MAX_EVERY, Nth, Schedule, Unit, Weekdays};

/// What a line of quick-add text says about the task.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuickAdd {
    /// The words that weren't understood as anything else.
    pub title: String,
    /// The category tag split at `/`: the category's name last, preceded by its parents' names.
    pub category: Option<Vec<String>>,
    /// The username after `@`: who the task is assigned to.
    pub assignee: Option<String>,
    /// The effort in minutes.
    pub effort: Option<i64>,
    /// The deadline.
    pub deadline: Option<Deadline>,
    /// The start date.
    pub start: Option<Date>,
    /// The schedule the task recurs on.
    pub recurrence: Option<Schedule>,
}

/// A part of a quick-add line that can be given only once.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    /// `#category`
    Category,
    /// `@assignee`
    Assignee,
    /// `~effort`
    Effort,
    /// A deadline.
    Deadline,
    /// `from <day>`
    Start,
    /// `every ...`
    Recurrence,
}

impl std::fmt::Display for Part {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Category => "category",
            Self::Assignee => "assignee",
            Self::Effort => "effort",
            Self::Deadline => "deadline",
            Self::Start => "start date",
            Self::Recurrence => "schedule",
        })
    }
}

/// Why a quick-add line can't become a task.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum QuickAddError {
    /// Nothing is left for the title.
    #[error("the task needs a title")]
    EmptyTitle,
    /// A part was given more than once.
    #[error("the {0} is given more than once")]
    Repeated(Part),
    /// A `~` word isn't an effort.
    #[error("`{0}` isn't an effort; write it like ~30min, ~2h or ~1h30m")]
    InvalidEffort(String),
    /// A `#` word has an empty name in it.
    #[error("`{0}` isn't a category; write it like #course-x or #university/course-x")]
    InvalidCategory(String),
}

/// Parses a quick-add line, with relative dates counted from `today`.
///
/// # Errors
///
/// Returns an error if the line has no title, gives a part twice, or has an effort or category
/// tag that can't be read.
pub fn parse(text: &str, today: Date) -> Result<QuickAdd, QuickAddError> {
    let mut input = text;
    let mut title = Vec::new();
    let mut category = None;
    let mut assignee = None;
    let mut effort = None;
    let mut deadline = None;
    let mut start = None;
    let mut recurrence = None;

    loop {
        let _: PResult<&str> = multispace0.parse_next(&mut input);
        // fails only at the end, since any word that is nothing else is part of the title
        let Ok(item) = item(today).parse_next(&mut input) else {
            break;
        };
        match item {
            Item::Word(word) => title.push(word),
            Item::Category(tag) => set_once(&mut category, Part::Category, category_path(tag)?)?,
            Item::Assignee(name) => set_once(&mut assignee, Part::Assignee, name.to_owned())?,
            Item::Effort(raw) => set_once(&mut effort, Part::Effort, effort_minutes(raw)?)?,
            Item::Deadline(value) => set_once(&mut deadline, Part::Deadline, value)?,
            Item::Start(date) => set_once(&mut start, Part::Start, date)?,
            Item::Recurrence(schedule) => set_once(&mut recurrence, Part::Recurrence, schedule)?,
        }
    }

    if title.is_empty() {
        return Err(QuickAddError::EmptyTitle);
    }
    Ok(QuickAdd {
        title: title.join(" "),
        category,
        assignee,
        effort,
        deadline,
        start,
        recurrence,
    })
}

/// Whether a category called `name` is the one a tag segment such as `course-x` refers to: the
/// same apart from case, with `-` standing for spaces.
#[must_use]
pub fn tag_matches(name: &str, segment: &str) -> bool {
    let words = |text: &str| -> Vec<String> {
        text.split(|c: char| c.is_whitespace() || c == '-')
            .filter(|word| !word.is_empty())
            .map(str::to_lowercase)
            .collect()
    };
    words(name) == words(segment)
}

fn set_once<T>(slot: &mut Option<T>, part: Part, value: T) -> Result<(), QuickAddError> {
    if slot.is_some() {
        return Err(QuickAddError::Repeated(part));
    }
    *slot = Some(value);
    Ok(())
}

fn category_path(tag: &str) -> Result<Vec<String>, QuickAddError> {
    let segments: Vec<String> = tag.split('/').map(str::to_owned).collect();
    if segments
        .iter()
        .any(|segment| segment.trim_matches('-').is_empty())
    {
        return Err(QuickAddError::InvalidCategory(format!("#{tag}")));
    }
    Ok(segments)
}

fn effort_minutes(raw: &str) -> Result<i64, QuickAddError> {
    let invalid = || QuickAddError::InvalidEffort(format!("~{raw}"));
    let duration: SignedDuration = raw.parse().map_err(|_| invalid())?;
    #[expect(
        clippy::cast_possible_truncation,
        reason = "the value is checked to be within range first"
    )]
    let minutes = (duration.as_secs_f64() / 60.0).round() as i64;
    if (1..=MAX_MINUTES).contains(&minutes) {
        Ok(minutes)
    } else {
        Err(invalid())
    }
}

/// One thing found in the line.
enum Item<'i> {
    Word(&'i str),
    Category(&'i str),
    Assignee(&'i str),
    Effort(&'i str),
    Deadline(Deadline),
    Start(Date),
    Recurrence(Schedule),
}

fn item<'i>(today: Date) -> impl Parser<&'i str, Item<'i>, ContextError> {
    let soft_day = move |start| Deadline::Soft {
        window: SoftWindow::Day,
        start,
    };
    alt((
        // winnow's `alt` takes up to 9 parsers
        alt((
            recurrence(today).map(Item::Recurrence),
            preceded((keyword("due"), multispace1), day(today))
                .map(Deadline::Hard)
                .map(Item::Deadline),
        )),
        preceded(
            (keyword("from"), multispace1),
            alt((day(today), window(today).map(|(_, start)| start))),
        )
        .map(Item::Start),
        preceded((keyword("on"), multispace1), day(today))
            .map(move |date| Item::Deadline(soft_day(date))),
        window(today).map(|(window, start)| Item::Deadline(Deadline::Soft { window, start })),
        relative_day(today).map(move |date| Item::Deadline(soft_day(date))),
        preceded('#', word).map(Item::Category),
        preceded('@', word).map(Item::Assignee),
        preceded('~', word).map(Item::Effort),
        word.map(Item::Word),
    ))
}

type ContextError = winnow::error::ContextError;
type PResult<O> = winnow::Result<O, ContextError>;

/// A run of characters up to the next whitespace.
fn word<'i>(input: &mut &'i str) -> PResult<&'i str> {
    take_till(1.., char::is_whitespace).parse_next(input)
}

/// Succeeds at the end of a word without consuming anything.
fn word_end(input: &mut &str) -> PResult<()> {
    peek(alt((multispace1.void(), eof.void()))).parse_next(input)
}

/// A whole word, in any case.
fn keyword<'i>(word: &'static str) -> impl Parser<&'i str, &'i str, ContextError> {
    terminated(literal(Caseless(word)), word_end)
}

/// `today` or `tomorrow`.
fn relative_day<'i>(today: Date) -> impl Parser<&'i str, Date, ContextError> {
    alt((
        keyword("today").value(today),
        keyword("tomorrow").value(today.saturating_add(1.day())),
    ))
}

/// `today`, `tomorrow`, `in 3 days` (or weeks or months), a weekday, `tue in 3 weeks`, a day of
/// the year such as `1 dec`, `dec 1st` or `1.12`, with an optional year, or `2026-12-01`.
fn day<'i>(today: Date) -> impl Parser<&'i str, Date, ContextError> {
    move |input: &mut &'i str| {
        alt((
            relative_day(today),
            preceded((keyword("in"), multispace1), later(today)),
            (
                weekday,
                winnow::combinator::opt(preceded(
                    (multispace1, keyword("in"), multispace1),
                    terminated(amount, (multispace1, plural("week"))),
                )),
            )
                .map(move |(weekday, weeks)| match weeks {
                    // that weekday in the week so many weeks after this one
                    Some(weeks) => SoftWindow::Week
                        .containing(today)
                        .saturating_add(i64::from(weeks).weeks())
                        .saturating_add(i64::from(weekday.to_monday_zero_offset()).days()),
                    None => today
                        .nth_weekday(1, weekday)
                        .expect("next week is within jiff's range"),
                }),
            (
                date_of_year,
                winnow::combinator::opt(preceded(multispace1, year)),
            )
                .map(move |((month, day), year)| next_date(today, month, day, year)),
            dotted_date(today),
            terminated(
                take_while(10, |c: char| c.is_ascii_digit() || c == '-'),
                word_end,
            )
            .try_map(str::parse::<Date>),
        ))
        .parse_next(input)
    }
}

/// What follows `in` for a day: `3 days`, `2 weeks` or `a month` from today.
fn later<'i>(today: Date) -> impl Parser<&'i str, Date, ContextError> {
    move |input: &mut &'i str| {
        let count = i64::from(terminated(amount, multispace1).parse_next(input)?);
        alt((
            plural("day").value(today.saturating_add(count.days())),
            plural("week").value(today.saturating_add(count.weeks())),
            plural("month").value(today.saturating_add(count.months())),
        ))
        .parse_next(input)
    }
}

/// A number of units, as in `3 weeks`, or `a`/`an` for one.
fn amount(input: &mut &str) -> PResult<u32> {
    alt((count, alt((keyword("a"), keyword("an"))).value(1))).parse_next(input)
}

/// A year such as `2027`.
fn year(input: &mut &str) -> PResult<i16> {
    terminated(take_while(4, |c: char| c.is_ascii_digit()), word_end)
        .try_map(str::parse::<i16>)
        .parse_next(input)
}

/// A day and month written `1.12`, `1.12.` or `1.12.2027`: always day first.
fn dotted_date<'i>(today: Date) -> impl Parser<&'i str, Date, ContextError> {
    move |input: &mut &'i str| {
        let number = |input: &mut &'i str| -> PResult<i8> {
            take_while(1..=2, |c: char| c.is_ascii_digit())
                .try_map(str::parse::<i8>)
                .parse_next(input)
        };
        let (day, _, month, year) = terminated(
            (
                number,
                '.',
                number,
                alt((
                    preceded('.', year).map(Some),
                    winnow::combinator::opt('.').value(None),
                )),
            ),
            word_end,
        )
        .verify(|&(day, _, month, _)| Date::new(2024, month, day).is_ok())
        .parse_next(input)?;
        Ok(next_date(today, month, day, year))
    }
}

/// The day of the year `month`/`day` in `year`, or without a year the next one on or after
/// `today`. Without a year 29 February is the next leap year's, and in a year that isn't one it
/// is 28 February.
fn next_date(today: Date, month: i8, day: i8, year: Option<i16>) -> Date {
    let on = |year: i16| Date::new(year, month, day).or_else(|_| Date::new(year, month, day - 1));
    if let Some(year) = year {
        return on(year).unwrap_or(today);
    }
    (today.year()..today.year().saturating_add(8))
        .filter_map(|year| Date::new(year, month, day).ok())
        .find(|&date| date >= today)
        .unwrap_or(today)
}

fn weekday(input: &mut &str) -> PResult<Weekday> {
    alt((
        alt((keyword("monday"), keyword("mon"))).value(Weekday::Monday),
        alt((keyword("tuesday"), keyword("tue"))).value(Weekday::Tuesday),
        alt((keyword("wednesday"), keyword("wed"))).value(Weekday::Wednesday),
        alt((keyword("thursday"), keyword("thu"))).value(Weekday::Thursday),
        alt((keyword("friday"), keyword("fri"))).value(Weekday::Friday),
        alt((keyword("saturday"), keyword("sat"))).value(Weekday::Saturday),
        alt((keyword("sunday"), keyword("sun"))).value(Weekday::Sunday),
    ))
    .parse_next(input)
}

/// `this week`, `next week`, `this month`, `next month`, `in march` (with an optional year) or
/// `next 3 days`, with the window's first day.
fn window<'i>(today: Date) -> impl Parser<&'i str, (SoftWindow, Date), ContextError> {
    let week = SoftWindow::Week.containing(today);
    let month = SoftWindow::Month.containing(today);
    alt((
        preceded(
            (keyword("in"), multispace1),
            (
                month_name,
                winnow::combinator::opt(preceded(multispace1, year)),
            ),
        )
        .map(move |(named, year)| (SoftWindow::Month, next_month(month, named, year))),
        (keyword("this"), multispace1, keyword("week")).value((SoftWindow::Week, week)),
        (keyword("next"), multispace1, keyword("week"))
            .value((SoftWindow::Week, week.saturating_add(1.week()))),
        (keyword("this"), multispace1, keyword("month")).value((SoftWindow::Month, month)),
        (keyword("next"), multispace1, keyword("month"))
            .value((SoftWindow::Month, month.saturating_add(1.month()))),
        (
            keyword("next"),
            multispace1,
            keyword("3"),
            multispace1,
            keyword("days"),
        )
            .value((SoftWindow::ThreeDays, today)),
    ))
}

/// A schedule: `every ...`, or `<n> <unit>s after the last time`.
fn recurrence<'i>(today: Date) -> impl Parser<&'i str, Schedule, ContextError> {
    alt((
        preceded((keyword("every"), multispace1), every(today)),
        relative,
    ))
}

/// What follows `every`.
fn every<'i>(today: Date) -> impl Parser<&'i str, Schedule, ContextError> {
    move |input: &mut &'i str| {
        alt((
            relative,
            keyword("day").value(Schedule::Days { every: 1 }),
            alt((keyword("weekday"), keyword("workday"))).value(Schedule::Weeks {
                every: 1,
                on: Weekdays::WORKDAYS,
            }),
            keyword("weekend").value(Schedule::Weeks {
                every: 1,
                on: Weekdays::WEEKEND,
            }),
            weekdays.map(|on| Schedule::Weeks { every: 1, on }),
            terminated(day_of_month, of_the_month).map(|day| Schedule::MonthDay { every: 1, day }),
            terminated(nth_weekday, of_the_month).map(|(nth, weekday)| Schedule::MonthWeekday {
                every: 1,
                nth,
                weekday,
            }),
            periodic(today),
        ))
        .parse_next(input)
    }
}

/// `[<n>] days`, `[<n>] weeks [on <weekdays>]`, `[<n>] months [on the <day>]` or `[<n>] years
/// [on <date>]`, which without a day recur on today's weekday or date.
fn periodic<'i>(today: Date) -> impl Parser<&'i str, Schedule, ContextError> {
    move |input: &mut &'i str| {
        let every = winnow::combinator::opt(terminated(count, multispace1))
            .parse_next(input)?
            .unwrap_or(1);
        let unit = alt((
            plural("day").value(Period::Days),
            plural("week").value(Period::Weeks),
            plural("month").value(Period::Months),
            plural("year").value(Period::Years),
        ))
        .parse_next(input)?;
        let on = |input: &mut &'i str| -> PResult<()> {
            (multispace1, keyword("on"), multispace1)
                .void()
                .parse_next(input)
        };
        let schedule = match unit {
            Period::Days => Schedule::Days { every },
            Period::Weeks => Schedule::Weeks {
                every,
                on: winnow::combinator::opt(preceded(on, weekdays))
                    .parse_next(input)?
                    .unwrap_or(Weekdays::of([today.weekday()])),
            },
            Period::Months => winnow::combinator::opt(preceded(
                (on, winnow::combinator::opt((keyword("the"), multispace1))),
                alt((
                    day_of_month.map(MonthDay::Day),
                    nth_weekday.map(|(nth, weekday)| MonthDay::Weekday(nth, weekday)),
                )),
            ))
            .parse_next(input)?
            .map_or(
                Schedule::MonthDay {
                    every,
                    day: today.day(),
                },
                |day| match day {
                    MonthDay::Day(day) => Schedule::MonthDay { every, day },
                    MonthDay::Weekday(nth, weekday) => Schedule::MonthWeekday {
                        every,
                        nth,
                        weekday,
                    },
                },
            ),
            Period::Years => {
                let (month, day) = winnow::combinator::opt(preceded(on, date_of_year))
                    .parse_next(input)?
                    .unwrap_or((today.month(), today.day()));
                Schedule::Years { every, month, day }
            }
        };
        Ok(schedule)
    }
}

#[derive(Debug, Clone, Copy)]
enum Period {
    Days,
    Weeks,
    Months,
    Years,
}

#[derive(Debug, Clone, Copy)]
enum MonthDay {
    Day(i8),
    Weekday(Nth, Weekday),
}

/// `<n> days after the last time`, or `a day after ...`, with `the` and `time` optional, and
/// weeks or months instead of days.
fn relative(input: &mut &str) -> PResult<Schedule> {
    let count = winnow::combinator::opt(alt((
        terminated(count, multispace1),
        terminated(alt((keyword("a"), keyword("an"))), multispace1).value(1),
    )))
    .parse_next(input)?
    .unwrap_or(1);
    let unit = alt((
        plural("day").value(Unit::Days),
        plural("week").value(Unit::Weeks),
        plural("month").value(Unit::Months),
    ))
    .parse_next(input)?;
    (
        multispace1,
        keyword("after"),
        multispace1,
        winnow::combinator::opt((keyword("the"), multispace1)),
        keyword("last"),
        winnow::combinator::opt((multispace1, keyword("time"))),
    )
        .void()
        .parse_next(input)?;
    Ok(Schedule::After { count, unit })
}

/// A word and its plural, such as `week` or `weeks`.
fn plural<'i>(word: &'static str) -> impl Parser<&'i str, (), ContextError> {
    move |input: &mut &'i str| {
        terminated(
            (
                literal(Caseless(word)),
                winnow::combinator::opt(Caseless("s")),
            ),
            word_end,
        )
        .void()
        .parse_next(input)
    }
}

/// How many units apart, from 1 to [`MAX_EVERY`].
fn count(input: &mut &str) -> PResult<u32> {
    terminated(take_while(1..=3, |c: char| c.is_ascii_digit()), word_end)
        .try_map(str::parse::<u32>)
        .verify(|count| (1..=MAX_EVERY).contains(count))
        .parse_next(input)
}

/// `of the month` or `of month`, or nothing.
fn of_the_month(input: &mut &str) -> PResult<()> {
    winnow::combinator::opt((
        multispace1,
        keyword("of"),
        multispace1,
        winnow::combinator::opt((keyword("the"), multispace1)),
        keyword("month"),
    ))
    .void()
    .parse_next(input)
}

/// A day of the month such as `15th` or `1st`.
fn day_of_month(input: &mut &str) -> PResult<i8> {
    terminated(
        (
            take_while(1..=2, |c: char| c.is_ascii_digit()),
            alt((
                Caseless("st"),
                Caseless("nd"),
                Caseless("rd"),
                Caseless("th"),
            )),
        ),
        word_end,
    )
    .try_map(|(digits, _): (&str, &str)| digits.parse::<i8>())
    .verify(|day| (1..=31).contains(day))
    .parse_next(input)
}

/// `first mon` to `fourth mon`, or `last mon`.
fn nth_weekday(input: &mut &str) -> PResult<(Nth, Weekday)> {
    let nth = alt((
        alt((keyword("first"), keyword("1st"))).value(Nth::First),
        alt((keyword("second"), keyword("2nd"))).value(Nth::Second),
        alt((keyword("third"), keyword("3rd"))).value(Nth::Third),
        alt((keyword("fourth"), keyword("4th"))).value(Nth::Fourth),
        keyword("last").value(Nth::Last),
    ));
    (terminated(nth, multispace1), weekday).parse_next(input)
}

/// A day of the year: `14 feb`, `14th february` or `feb 14`.
fn date_of_year(input: &mut &str) -> PResult<(i8, i8)> {
    let day = |input: &mut &str| -> PResult<i8> {
        alt((
            day_of_month,
            terminated(take_while(1..=2, |c: char| c.is_ascii_digit()), word_end)
                .try_map(str::parse::<i8>),
        ))
        .parse_next(input)
    };
    alt((
        (terminated(day, multispace1), month_name).map(|(day, month)| (month, day)),
        (terminated(month_name, multispace1), day),
    ))
    .verify(|&(month, day)| Date::new(2024, month, day).is_ok())
    .parse_next(input)
}

/// The first day of `month` in `year`, or without a year of the next one from `this_month` on.
fn next_month(this_month: Date, month: i8, year: Option<i16>) -> Date {
    let year = year.unwrap_or(if month >= this_month.month() {
        this_month.year()
    } else {
        this_month.year().saturating_add(1)
    });
    Date::new(year, month, 1).unwrap_or(this_month)
}

fn month_name(input: &mut &str) -> PResult<i8> {
    let names = [
        ("january", "jan"),
        ("february", "feb"),
        ("march", "mar"),
        ("april", "apr"),
        ("may", "may"),
        ("june", "jun"),
        ("july", "jul"),
        ("august", "aug"),
        ("september", "sep"),
        ("october", "oct"),
        ("november", "nov"),
        ("december", "dec"),
    ];
    for (number, (long, short)) in (1..).zip(names) {
        if alt((keyword(long), keyword(short)))
            .parse_next(input)
            .is_ok()
        {
            return Ok(number);
        }
    }
    Err(winnow::error::ParserError::from_input(input))
}

/// One weekday or several, as in `mon`, `mon, thu`, `mon and thu` or `mon, wed and fri`.
fn weekdays(input: &mut &str) -> PResult<Weekdays> {
    let mut days = vec![listed_weekday.parse_next(input)?];
    loop {
        let next = winnow::combinator::opt(preceded(
            alt((
                (
                    ',',
                    multispace0,
                    winnow::combinator::opt((keyword("and"), multispace1)),
                )
                    .void(),
                (multispace1, keyword("and"), multispace1).void(),
            )),
            listed_weekday,
        ))
        .parse_next(input)?;
        match next {
            Some(day) => days.push(day),
            None => return Ok(Weekdays::of(days)),
        }
    }
}

/// A weekday in a list, which can be followed by a comma.
fn listed_weekday(input: &mut &str) -> PResult<Weekday> {
    let end = |input: &mut &str| -> PResult<()> {
        peek(alt((multispace1.void(), eof.void(), ','.void()))).parse_next(input)
    };
    let name = |long: &'static str, short: &'static str| {
        alt((
            terminated(literal(Caseless(long)), end),
            terminated(literal(Caseless(short)), end),
        ))
    };
    alt((
        name("monday", "mon").value(Weekday::Monday),
        name("tuesday", "tue").value(Weekday::Tuesday),
        name("wednesday", "wed").value(Weekday::Wednesday),
        name("thursday", "thu").value(Weekday::Thursday),
        name("friday", "fri").value(Weekday::Friday),
        name("saturday", "sat").value(Weekday::Saturday),
        name("sunday", "sun").value(Weekday::Sunday),
    ))
    .parse_next(input)
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;

    use super::*;

    /// A Wednesday.
    const TODAY: Date = date(2026, 10, 28);

    fn quick_add(text: &str) -> QuickAdd {
        parse(text, TODAY).unwrap()
    }

    fn soft(window: SoftWindow, start: Date) -> Deadline {
        Deadline::Soft { window, start }
    }

    #[test]
    fn category_and_effort_are_taken_out_of_the_title() {
        assert_eq!(
            quick_add("read chapter 3 #course-x ~2h"),
            QuickAdd {
                title: "read chapter 3".to_owned(),
                category: Some(vec!["course-x".to_owned()]),
                assignee: None,
                effort: Some(120),
                deadline: None,
                start: None,
                recurrence: None,
            }
        );
    }

    #[test]
    fn a_plain_line_is_all_title() {
        let parsed = quick_add("  call   the landlord ");
        assert_eq!(parsed.title, "call the landlord");
        assert_eq!(parsed.category, None);
        assert_eq!(parsed.effort, None);
        assert_eq!(parsed.deadline, None);
    }

    #[test]
    fn efforts_in_friendly_units() {
        for (text, minutes) in [
            ("~30min", 30),
            ("~5m", 5),
            ("~1h30m", 90),
            ("~1.5h", 90),
            ("~10h", 600),
            ("~2 h", 0),
        ] {
            let result = parse(&format!("task {text}"), TODAY);
            if minutes == 0 {
                assert!(result.is_err(), "{text}: {result:?}");
            } else {
                assert_eq!(result.unwrap().effort, Some(minutes), "{text}");
            }
        }
        assert_eq!(
            parse("task ~soon", TODAY),
            Err(QuickAddError::InvalidEffort("~soon".to_owned()))
        );
        assert_eq!(
            parse("task ~0m", TODAY),
            Err(QuickAddError::InvalidEffort("~0m".to_owned()))
        );
    }

    #[test]
    fn category_paths() {
        assert_eq!(
            quick_add("notes #University/Course-X").category,
            Some(vec!["University".to_owned(), "Course-X".to_owned()])
        );
        assert_eq!(
            parse("notes #university//x", TODAY),
            Err(QuickAddError::InvalidCategory("#university//x".to_owned()))
        );
        // a lone `#` is just a word
        assert_eq!(quick_add("issue # 4").title, "issue # 4");
    }

    #[test]
    fn assignees() {
        let parsed = quick_add("mow the lawn @Ben #house");
        assert_eq!(parsed.title, "mow the lawn");
        assert_eq!(parsed.assignee.as_deref(), Some("Ben"));
        assert_eq!(
            parse("x @ben @anna", TODAY),
            Err(QuickAddError::Repeated(Part::Assignee))
        );
        // a lone `@` and an `@` inside a word are just words
        assert_eq!(quick_add("meet @ 5").title, "meet @ 5");
        assert_eq!(
            quick_add("write to ben@example.com").title,
            "write to ben@example.com"
        );
    }

    #[test]
    fn soft_deadlines() {
        let monday = date(2026, 10, 26);
        for (text, deadline) in [
            ("today", soft(SoftWindow::Day, TODAY)),
            ("Tomorrow", soft(SoftWindow::Day, date(2026, 10, 29))),
            ("on fri", soft(SoftWindow::Day, date(2026, 10, 30))),
            ("on wednesday", soft(SoftWindow::Day, date(2026, 11, 4))),
            ("this week", soft(SoftWindow::Week, monday)),
            ("next week", soft(SoftWindow::Week, date(2026, 11, 2))),
            ("this month", soft(SoftWindow::Month, date(2026, 10, 1))),
            ("next  month", soft(SoftWindow::Month, date(2026, 11, 1))),
            ("next 3 days", soft(SoftWindow::ThreeDays, TODAY)),
            ("in march", soft(SoftWindow::Month, date(2027, 3, 1))),
            ("in October", soft(SoftWindow::Month, date(2026, 10, 1))),
            ("in nov", soft(SoftWindow::Month, date(2026, 11, 1))),
            ("in Dec 2027", soft(SoftWindow::Month, date(2027, 12, 1))),
            ("on 1 dec", soft(SoftWindow::Day, date(2026, 12, 1))),
        ] {
            let parsed = quick_add(&format!("pay rent {text}"));
            assert_eq!(parsed.deadline, Some(deadline), "{text}");
            assert_eq!(parsed.title, "pay rent", "{text}");
        }
    }

    #[test]
    fn hard_deadlines_and_start_dates() {
        let parsed = quick_add("submit essay due 2026-11-03 from mon");
        assert_eq!(parsed.title, "submit essay");
        assert_eq!(parsed.deadline, Some(Deadline::Hard(date(2026, 11, 3))));
        assert_eq!(parsed.start, Some(date(2026, 11, 2)));

        assert_eq!(
            quick_add("x due tomorrow").deadline,
            Some(Deadline::Hard(date(2026, 10, 29)))
        );
        assert_eq!(quick_add("x from next week").start, Some(date(2026, 11, 2)));
        assert_eq!(
            quick_add("x from next month").start,
            Some(date(2026, 11, 1))
        );
    }

    #[test]
    fn more_ways_to_write_a_day() {
        // TODAY is Wednesday 2026-10-28
        for (text, day) in [
            ("in 3 days", date(2026, 10, 31)),
            ("in 2 weeks", date(2026, 11, 11)),
            ("in a week", date(2026, 11, 4)),
            ("in 1 month", date(2026, 11, 28)),
            ("tue in 3 weeks", date(2026, 11, 17)),
            ("Friday in a week", date(2026, 11, 6)),
            ("mon in 1 week", date(2026, 11, 2)),
            ("dec 1", date(2026, 12, 1)),
            ("Dec 1st", date(2026, 12, 1)),
            ("1 december", date(2026, 12, 1)),
            ("1st dec 2027", date(2027, 12, 1)),
            ("1.12", date(2026, 12, 1)),
            ("01.12.", date(2026, 12, 1)),
            ("1.12.2027", date(2027, 12, 1)),
            ("28 oct", TODAY),
            ("1 oct", date(2027, 10, 1)),
            ("27.10", date(2027, 10, 27)),
            ("29.2", date(2028, 2, 29)),
            ("29.2.2027", date(2027, 2, 28)),
        ] {
            let parsed = quick_add(&format!("hand in essay due {text} #uni"));
            assert_eq!(parsed.deadline, Some(Deadline::Hard(day)), "{text}");
            assert_eq!(parsed.title, "hand in essay", "{text}");
        }
        assert_eq!(quick_add("x from 1.11").start, Some(date(2026, 11, 1)));
        assert_eq!(quick_add("x from in march").start, Some(date(2027, 3, 1)));
    }

    #[test]
    fn words_that_only_look_like_dates_stay_in_the_title() {
        for text in [
            "due diligence",
            "work on thesis",
            "plan the monthly budget",
            "buy sun cream",
            "next steps",
            "from scratch",
            "todays notes",
            "release version 1.2",
            "due 32.1",
            "due 31.2",
            "check in 2 weeks",
            "in the meantime",
            "in mayhem",
            "on 3 days",
        ] {
            let parsed = quick_add(text);
            assert_eq!(parsed.title, text);
            assert_eq!(parsed.deadline, None, "{text}");
            assert_eq!(parsed.start, None, "{text}");
        }
    }

    #[test]
    fn each_part_only_once() {
        assert_eq!(
            parse("x today next week", TODAY),
            Err(QuickAddError::Repeated(Part::Deadline))
        );
        assert_eq!(
            parse("x ~1h ~2h", TODAY),
            Err(QuickAddError::Repeated(Part::Effort))
        );
        assert_eq!(
            parse("x #a #b", TODAY),
            Err(QuickAddError::Repeated(Part::Category))
        );
    }

    fn schedule(text: &str) -> Schedule {
        let parsed = quick_add(&format!("task {text} #house"));
        assert_eq!(parsed.title, "task", "{text}");
        parsed
            .recurrence
            .unwrap_or_else(|| panic!("{text}: no schedule"))
    }

    fn on(days: &[Weekday]) -> Weekdays {
        Weekdays::of(days.iter().copied())
    }

    #[test]
    #[expect(clippy::too_many_lines, reason = "a case a line reads best")]
    fn fixed_schedules() {
        use Weekday::{Monday, Thursday, Tuesday, Wednesday};

        let parsed = quick_add("vacuum every mon #house ~30min");
        assert_eq!(parsed.title, "vacuum");
        assert_eq!(parsed.effort, Some(30));
        assert_eq!(parsed.category, Some(vec!["house".to_owned()]));
        assert_eq!(
            parsed.recurrence,
            Some(Schedule::Weeks {
                every: 1,
                on: on(&[Monday])
            })
        );

        for (text, expected) in [
            ("every day", Schedule::Days { every: 1 }),
            ("every 3 days", Schedule::Days { every: 3 }),
            (
                "every Monday",
                Schedule::Weeks {
                    every: 1,
                    on: on(&[Monday]),
                },
            ),
            (
                "every mon, thu",
                Schedule::Weeks {
                    every: 1,
                    on: on(&[Monday, Thursday]),
                },
            ),
            (
                "every mon,thu",
                Schedule::Weeks {
                    every: 1,
                    on: on(&[Monday, Thursday]),
                },
            ),
            (
                "every mon and thu",
                Schedule::Weeks {
                    every: 1,
                    on: on(&[Monday, Thursday]),
                },
            ),
            (
                "every weekday",
                Schedule::Weeks {
                    every: 1,
                    on: Weekdays::WORKDAYS,
                },
            ),
            (
                "every weekend",
                Schedule::Weeks {
                    every: 1,
                    on: Weekdays::WEEKEND,
                },
            ),
            // today is a Wednesday, the 28th
            (
                "every week",
                Schedule::Weeks {
                    every: 1,
                    on: on(&[Wednesday]),
                },
            ),
            (
                "every 2 weeks",
                Schedule::Weeks {
                    every: 2,
                    on: on(&[Wednesday]),
                },
            ),
            (
                "every 2 weeks on tue, thu",
                Schedule::Weeks {
                    every: 2,
                    on: on(&[Tuesday, Thursday]),
                },
            ),
            ("every month", Schedule::MonthDay { every: 1, day: 28 }),
            (
                "every month on the 15th",
                Schedule::MonthDay { every: 1, day: 15 },
            ),
            ("every 15th", Schedule::MonthDay { every: 1, day: 15 }),
            (
                "every 31st of the month",
                Schedule::MonthDay { every: 1, day: 31 },
            ),
            (
                "every first mon",
                Schedule::MonthWeekday {
                    every: 1,
                    nth: Nth::First,
                    weekday: Monday,
                },
            ),
            (
                "every last thursday of the month",
                Schedule::MonthWeekday {
                    every: 1,
                    nth: Nth::Last,
                    weekday: Thursday,
                },
            ),
            (
                "every 3 months on the second tue",
                Schedule::MonthWeekday {
                    every: 3,
                    nth: Nth::Second,
                    weekday: Tuesday,
                },
            ),
            (
                "every year",
                Schedule::Years {
                    every: 1,
                    month: 10,
                    day: 28,
                },
            ),
            (
                "every year on 14 feb",
                Schedule::Years {
                    every: 1,
                    month: 2,
                    day: 14,
                },
            ),
            (
                "every year on February 29",
                Schedule::Years {
                    every: 1,
                    month: 2,
                    day: 29,
                },
            ),
        ] {
            assert_eq!(schedule(text), expected, "{text}");
        }
    }

    #[test]
    fn relative_schedules() {
        let parsed = quick_add("water plants every 5 days after last time");
        assert_eq!(parsed.title, "water plants");
        let five_days = Schedule::After {
            count: 5,
            unit: Unit::Days,
        };
        assert_eq!(parsed.recurrence, Some(five_days));
        assert_eq!(
            quick_add("water the plants 5 days after the last time").recurrence,
            Some(five_days)
        );
        assert_eq!(
            schedule("every 2 weeks after the last time"),
            Schedule::After {
                count: 2,
                unit: Unit::Weeks
            }
        );
        assert_eq!(
            schedule("a month after last time"),
            Schedule::After {
                count: 1,
                unit: Unit::Months
            }
        );
    }

    #[test]
    fn schedules_with_deadlines() {
        let parsed = quick_add("standup every weekday due tomorrow");
        assert_eq!(parsed.title, "standup");
        assert_eq!(parsed.deadline, Some(Deadline::Hard(date(2026, 10, 29))));
        // `on` after a weekly schedule is its weekday, not a deadline
        let parsed = quick_add("bins every week on thu");
        assert_eq!(parsed.deadline, None);
        assert_eq!(parsed.title, "bins");
        assert_eq!(
            parse("x every mon every tue", TODAY),
            Err(QuickAddError::Repeated(Part::Recurrence))
        );
    }

    #[test]
    fn words_that_only_look_like_schedules_stay_in_the_title() {
        for text in [
            "read every chapter",
            "every",
            "everyday carry",
            "call every 0 days",
            "plan every month's budget",
            "days after christmas",
        ] {
            let parsed = quick_add(text);
            assert_eq!(parsed.title, text);
            assert_eq!(parsed.recurrence, None, "{text}");
        }
    }

    #[test]
    fn a_title_is_needed() {
        assert_eq!(parse("#house ~1h", TODAY), Err(QuickAddError::EmptyTitle));
        assert_eq!(parse("   ", TODAY), Err(QuickAddError::EmptyTitle));
    }

    #[test]
    fn tags_match_names_regardless_of_case_and_spaces() {
        assert!(tag_matches("Course X", "course-x"));
        assert!(tag_matches("Course X", "Course-X"));
        assert!(tag_matches("house", "House"));
        assert!(!tag_matches("Course X", "coursex"));
        assert!(!tag_matches("Course X", "course"));
    }
}
