//! Recurring tasks (T12–T15): making a task recur, and the next occurrence that replaces one
//! when it is completed or skipped, a fresh copy of it and its sub-tasks.

use std::collections::HashMap;

use cot::db::{Auto, DatabaseBackend, ForeignKey, LimitedString, Model};
use eventually_api as api;
use eventually_core::deadline::Deadline;
use eventually_core::recurrence::{Nth, Schedule, Unit, Weekdays, days_apart};
use jiff::civil::{Date, Weekday};
use jiff::{Timestamp, ToSpan};

use crate::access::{Sharing, foreign_key_id};
use crate::api::error::ApiError;
use crate::api::tasks::{deadline, set_deadline_to};
use crate::events::{self, Change};
use crate::models::Task;
use crate::tree::Tree;

/// The schedule the task recurs on; `None` for a one-off task.
pub(crate) fn schedule(task: &Task) -> Option<Schedule> {
    task.recurrence
        .as_ref()
        .map(|code| Schedule::from_code(code.as_str()).expect("stored schedules have valid codes"))
}

/// Makes the task recur as the request asks, on the reader's `today` (T12, T15). A task that
/// already recurs keeps the day of its occurrence; one that starts recurring is for its start
/// date, or else for its first occurrence from today, which becomes its start date when it is
/// still to come.
pub(crate) fn set(
    task: &mut Task,
    request: Option<&api::NewRecurrence>,
    today: Date,
) -> Result<(), ApiError> {
    let Some(request) = request else {
        task.recurrence = None;
        task.occurrence = None;
        task.keep_assignee = false;
        return Ok(());
    };
    let schedule = from_view(&request.schedule)?;
    if task.occurrence.is_none() {
        let occurrence = task
            .start_date
            .unwrap_or_else(|| schedule.first_occurrence(today, deadline(task).map(Deadline::due)));
        if occurrence > today && task.start_date.is_none() {
            task.start_date = Some(occurrence);
        }
        task.occurrence = Some(occurrence);
    }
    task.recurrence = Some(LimitedString::new(schedule.code()).expect("schedule codes are short"));
    task.keep_assignee = request.keep_assignee;
    Ok(())
}

/// Makes the next occurrence of the recurring task `id` of the tree `closed`, which was just
/// completed or skipped on `today`, and records it, as part of that change (T13–T15). It is a
/// fresh copy of the task and its sub-tasks, without those that were rejected: open, with their
/// original estimates and no time spent, and every date moved by the days from one occurrence
/// to the next. In a shared category it is unassigned unless the task keeps its assignee.
/// Returns the new occurrence's ID.
pub(crate) async fn next_occurrence<DB: DatabaseBackend>(
    mut db: DB,
    actor: i64,
    now: Timestamp,
    today: Date,
    closed: &Tree,
    id: i64,
    sharing: &Sharing,
) -> cot::Result<i64> {
    let root = closed.task(id);
    let schedule = schedule(root).expect("only recurring tasks recur");
    let occurrence = root.occurrence.expect("recurring tasks have an occurrence");
    let next = schedule.next(occurrence, today);
    let shift = days_apart(occurrence, next);
    let shared = sharing.is_shared(foreign_key_id(&root.category));
    let keep_assignee = root.keep_assignee;

    let mut copies: HashMap<i64, i64> = HashMap::new();
    let mut new_root = None;
    for old_id in closed.subtree(id) {
        let old = closed.task(old_id);
        let parent = if old_id == id {
            old.parent.clone()
        } else {
            let old_parent = foreign_key_id(old.parent.as_ref().expect("a sub-task has a parent"));
            // a sub-task inside one that wasn't copied stays behind with it
            let Some(&parent) = copies.get(&old_parent) else {
                continue;
            };
            Some(ForeignKey::PrimaryKey(Auto::fixed(parent)))
        };
        if old.rejected.is_some() && !old.skipped {
            continue;
        }
        let start_date = if old_id == id {
            // the next occurrence appears on its day, or as many days after it as this one did
            let late = old
                .start_date
                .map_or(0, |start| days_apart(occurrence, start).max(0));
            Some(next.saturating_add(late.days()))
        } else {
            old.start_date.map(|start| shifted(start, shift))
        };
        let assignee = if shared && !keep_assignee {
            None
        } else {
            old.assignee.clone()
        };
        let mut copy = Task {
            id: Auto::auto(),
            category: old.category.clone(),
            parent,
            title: old.title.clone(),
            description: old.description.clone(),
            deadline: None,
            deadline_window: None,
            start_date,
            effort: old.effort,
            remaining_effort: old.effort,
            position: old.position.clone(),
            unranked_since: None,
            assignee,
            created: now,
            completed: None,
            rejected: None,
            skipped: false,
            recurrence: old.recurrence.clone(),
            occurrence: old.occurrence.map(|day| shifted(day, shift)),
            keep_assignee: old.keep_assignee,
            previous: Some(ForeignKey::PrimaryKey(Auto::fixed(old_id))),
        };
        set_deadline_to(
            &mut copy,
            deadline(old).map(|deadline| deadline.shifted(shift)),
        );
        copy.insert(&mut db).await?;
        copies.insert(old_id, copy.id.expect("the copy was just stored"));
        if old_id == id {
            new_root = Some(copy);
        }
    }

    let new_root = new_root.expect("the task itself is always copied");
    let tree = Tree::around(&mut db, &new_root).await?;
    for old_id in closed.subtree(id) {
        if let Some(&copy) = copies.get(&old_id) {
            events::record(
                &mut db,
                Some(actor),
                now,
                Change::created("task.recurred", "task", copy, &tree.view(copy)),
            )
            .await?;
        }
    }
    Ok(new_root.id.expect("the copy was just stored"))
}

fn shifted(date: Date, days: i64) -> Date {
    date.saturating_add(days.days())
}

/// The schedule a request asks for.
pub(crate) fn from_view(schedule: &api::Schedule) -> Result<Schedule, ApiError> {
    let small = |value: u8| i8::try_from(value).unwrap_or(i8::MAX);
    let schedule = match schedule {
        api::Schedule::Days { every } => Schedule::Days { every: *every },
        api::Schedule::Weeks { every, on } => Schedule::Weeks {
            every: *every,
            on: Weekdays::of(on.iter().map(|&day| weekday(day))),
        },
        api::Schedule::MonthDay { every, day } => Schedule::MonthDay {
            every: *every,
            day: small(*day),
        },
        api::Schedule::MonthWeekday {
            every,
            nth,
            weekday: day,
        } => Schedule::MonthWeekday {
            every: *every,
            nth: match nth {
                api::Nth::First => Nth::First,
                api::Nth::Second => Nth::Second,
                api::Nth::Third => Nth::Third,
                api::Nth::Fourth => Nth::Fourth,
                api::Nth::Last => Nth::Last,
            },
            weekday: weekday(*day),
        },
        api::Schedule::Years { every, month, day } => Schedule::Years {
            every: *every,
            month: small(*month),
            day: small(*day),
        },
        api::Schedule::After { count, unit } => Schedule::After {
            count: *count,
            unit: match unit {
                api::RecurrenceUnit::Days => Unit::Days,
                api::RecurrenceUnit::Weeks => Unit::Weeks,
                api::RecurrenceUnit::Months => Unit::Months,
            },
        },
    };
    schedule
        .checked()
        .map_err(|error| ApiError::invalid(error.to_string()))
}

/// The API representation of a schedule.
pub(crate) fn view(schedule: Schedule) -> api::Schedule {
    let small = |value: i8| u8::try_from(value).unwrap_or(0);
    match schedule {
        Schedule::Days { every } => api::Schedule::Days { every },
        Schedule::Weeks { every, on } => api::Schedule::Weeks {
            every,
            on: on.iter().map(weekday_view).collect(),
        },
        Schedule::MonthDay { every, day } => api::Schedule::MonthDay {
            every,
            day: small(day),
        },
        Schedule::MonthWeekday {
            every,
            nth,
            weekday,
        } => api::Schedule::MonthWeekday {
            every,
            nth: match nth {
                Nth::First => api::Nth::First,
                Nth::Second => api::Nth::Second,
                Nth::Third => api::Nth::Third,
                Nth::Fourth => api::Nth::Fourth,
                Nth::Last => api::Nth::Last,
            },
            weekday: weekday_view(weekday),
        },
        Schedule::Years { every, month, day } => api::Schedule::Years {
            every,
            month: small(month),
            day: small(day),
        },
        Schedule::After { count, unit } => api::Schedule::After {
            count,
            unit: match unit {
                Unit::Days => api::RecurrenceUnit::Days,
                Unit::Weeks => api::RecurrenceUnit::Weeks,
                Unit::Months => api::RecurrenceUnit::Months,
            },
        },
    }
}

fn weekday(day: api::Weekday) -> Weekday {
    match day {
        api::Weekday::Monday => Weekday::Monday,
        api::Weekday::Tuesday => Weekday::Tuesday,
        api::Weekday::Wednesday => Weekday::Wednesday,
        api::Weekday::Thursday => Weekday::Thursday,
        api::Weekday::Friday => Weekday::Friday,
        api::Weekday::Saturday => Weekday::Saturday,
        api::Weekday::Sunday => Weekday::Sunday,
    }
}

fn weekday_view(day: Weekday) -> api::Weekday {
    match day {
        Weekday::Monday => api::Weekday::Monday,
        Weekday::Tuesday => api::Weekday::Tuesday,
        Weekday::Wednesday => api::Weekday::Wednesday,
        Weekday::Thursday => api::Weekday::Thursday,
        Weekday::Friday => api::Weekday::Friday,
        Weekday::Saturday => api::Weekday::Saturday,
        Weekday::Sunday => api::Weekday::Sunday,
    }
}
