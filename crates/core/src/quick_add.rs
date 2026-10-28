//! The quick-add parser (A5): one line of text becomes a task.
//!
//! Words that mean something are taken out of the line, and the rest is the title:
//!
//! - `#name` picks the category, and `#parent/name` a category inside another one
//! - `@name` assigns the task to the member with that username, and `@me` to yourself
//! - `~2h`, `~30min` or `~1h30m` is the effort
//! - `today`, `tomorrow`, `on <day>`, `this week`, `next week`, `this month`, `next month` and
//!   `next 3 days` are soft deadlines
//! - `due <day>` is a hard deadline
//! - `from <day>`, `from next week` or `from next month` is the start date
//!
//! A `<day>` is `today`, `tomorrow`, a weekday (`fri` or `friday`, the next one after today) or a
//! date such as `2026-11-03`. Words are matched regardless of case, and each part can be given
//! once.

use jiff::civil::{Date, Weekday};
use jiff::{SignedDuration, ToSpan};
use winnow::ascii::{Caseless, multispace0, multispace1};
use winnow::combinator::{alt, eof, peek, preceded, terminated};
use winnow::prelude::*;
use winnow::token::{literal, take_till, take_while};

use crate::deadline::{Deadline, SoftWindow};
use crate::effort::MAX_MINUTES;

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
}

impl std::fmt::Display for Part {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Category => "category",
            Self::Assignee => "assignee",
            Self::Effort => "effort",
            Self::Deadline => "deadline",
            Self::Start => "start date",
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
}

fn item<'i>(today: Date) -> impl Parser<&'i str, Item<'i>, ContextError> {
    let soft_day = move |start| Deadline::Soft {
        window: SoftWindow::Day,
        start,
    };
    alt((
        preceded((keyword("due"), multispace1), day(today))
            .map(Deadline::Hard)
            .map(Item::Deadline),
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

/// `today`, `tomorrow`, a weekday or a date.
fn day<'i>(today: Date) -> impl Parser<&'i str, Date, ContextError> {
    alt((
        relative_day(today),
        weekday.map(move |weekday| {
            today
                .nth_weekday(1, weekday)
                .expect("next week is within jiff's range")
        }),
        terminated(
            take_while(10, |c: char| c.is_ascii_digit() || c == '-'),
            word_end,
        )
        .try_map(str::parse::<Date>),
    ))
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

/// `this week`, `next week`, `this month`, `next month` or `next 3 days`, with the window's first
/// day.
fn window<'i>(today: Date) -> impl Parser<&'i str, (SoftWindow, Date), ContextError> {
    let week = SoftWindow::Week.containing(today);
    let month = SoftWindow::Month.containing(today);
    alt((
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
    fn words_that_only_look_like_dates_stay_in_the_title() {
        for text in [
            "due diligence",
            "work on thesis",
            "plan the monthly budget",
            "buy sun cream",
            "next steps",
            "from scratch",
            "todays notes",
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
