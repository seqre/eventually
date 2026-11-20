//! Statistics: how the work went over time, added up for the reader (R1–R9).

use std::collections::HashMap;

use cot::auth::Auth;
use cot::db::Database;
use cot::json::Json;
use cot::request::extractors::{State, UrlQuery};
use eventually_api as api;
use eventually_core::Days;
use eventually_core::deadline::Deadline;
use eventually_core::effort::{hours_from_minutes, minutes_from_hours};
use eventually_core::statistics::{
    self, AGE_BANDS, By, Estimate, Estimates, Fact, Outcome, Period, Ratios, Spread,
};
use jiff::civil::Date;

use super::lists::Whose;
use super::tasks::deadline;
use super::{ClockState, categories, user_id};
use crate::access::Sharing;
use crate::access::foreign_key_id;
use crate::models::{Category, Task};
use crate::{access, accounts, queries, ranking};

/// The bands of [`statistics::Age`], in order.
const BANDS: [api::AgeBand; AGE_BANDS.len() + 1] = [
    api::AgeBand::UnderAWeek,
    api::AgeBand::UnderFourWeeks,
    api::AgeBand::UnderThreeMonths,
    api::AgeBand::UnderSixMonths,
    api::AgeBand::UnderAYear,
    api::AgeBand::AYearOrMore,
];

/// Returns how the work went for the tasks the user can see: what happened to them in each week
/// or month of the period (R1–R3, R5, R7, R8), how the tasks of each category stand (R6), how
/// long the open ones have waited (R7), and on which days of the week work was done (R9). Only
/// tasks without sub-tasks count, since a parent only groups them, and each occurrence of a
/// recurring task counts on its own.
pub(super) async fn summary(
    auth: Auth,
    db: Database,
    State(clock): ClockState,
    UrlQuery(query): UrlQuery<api::StatisticsQuery>,
) -> cot::Result<Json<api::Statistics>> {
    let user_id = user_id(&auth)?;
    let (_, profile) = accounts::get(&db, user_id).await?;
    let days = accounts::days_of(&profile);
    let today = days.today(clock.as_ref());
    let (sharing, visible) = categories::visible(&db, user_id).await?;
    let ids = match query.category_id {
        Some(category_id) => {
            access::category(&db, user_id, category_id).await?;
            categories::subtree(&visible, category_id)
        }
        None => visible
            .iter()
            .map(|category| category.id.expect("stored categories have an ID"))
            .collect(),
    };

    let counted = counted(&db, &sharing, user_id, &ids, query.whose, &days).await?;

    let by = match query.by {
        api::StatisticsBy::Week => By::Week,
        api::StatisticsBy::Month => By::Month,
    };
    let period = match query.period {
        api::StatisticsPeriod::Weeks4 => Period::Weeks4,
        api::StatisticsPeriod::Months3 => Period::Months3,
        api::StatisticsPeriod::Year => Period::Year,
        api::StatisticsPeriod::All => Period::All,
    };
    let facts: Vec<Fact> = counted.iter().map(|&(_, _, fact)| fact).collect();
    let buckets = statistics::buckets(period, by, today, statistics::earliest(&facts));
    let first = buckets.first().map_or(today, |bucket| bucket.first);

    let categories = categories_view(&visible, &ids, &counted, first, today);
    let weekdays = weekdays(
        &db,
        &ids,
        query.whose,
        user_id,
        &days,
        &facts,
        (first, today),
    )
    .await?;
    let age = statistics::age(&facts, today);
    Ok(Json(api::Statistics {
        by: query.by,
        buckets: statistics::tally(&buckets, &facts)
            .into_iter()
            .map(|tally| api::StatisticsBucket {
                first: tally.bucket.first,
                last: tally.bucket.last,
                created: tally.created,
                completed: tally.completed,
                rejected: tally.rejected,
                skipped: tally.skipped,
                open: tally.open,
                on_time: tally.on_time,
                late: tally.late,
                estimate: estimates_view(tally.estimates),
                lifetime: spread_view(tally.lifetime),
            })
            .collect(),
        categories,
        age: api::StatisticsAge {
            spread: spread_view(age.spread),
            bands: BANDS
                .into_iter()
                .zip(age.bands)
                .map(|(band, tasks)| api::StatisticsAgeBand { band, tasks })
                .collect(),
        },
        weekdays,
    }))
}

/// The tasks counted, each with the category it is in and its ID: those without sub-tasks in
/// the categories `ids`, only the user's when `whose` asks for them.
async fn counted(
    db: &Database,
    sharing: &Sharing,
    user_id: i64,
    ids: &[i64],
    whose: api::StatisticsWhose,
    days: &Days,
) -> cot::Result<Vec<(i64, i64, Fact)>> {
    let mut counted: Vec<(i64, i64, Fact)> = Vec::new();
    for tree in ranking::trees(db, ids).await? {
        for id in tree.ids() {
            let counts = tree.children(Some(id)).is_empty()
                && match whose {
                    api::StatisticsWhose::Everyone => true,
                    api::StatisticsWhose::Mine => Whose::Mine.holds(sharing, user_id, &tree, id),
                };
            if !counts {
                continue;
            }
            let task = tree.task(id);
            let fact = Fact {
                created: days.date_of(task.created),
                closed: closed(task).map(|(at, outcome)| (days.date_of(at), outcome)),
                start: tree.start_date(id),
                due: deadline(task).map(Deadline::due),
                estimate: task.effort.map(|current| Estimate {
                    first: current,
                    current,
                }),
                spent: tree.time_spent(id),
                remaining: if tree.is_open(id) {
                    tree.effort(id).remaining().unwrap_or(0)
                } else {
                    0
                },
            };
            counted.push((foreign_key_id(&task.category), id, fact));
        }
    }
    first_estimates(db, &mut counted).await?;
    Ok(counted)
}

/// The figures of each of the categories `ids`, with those of the categories inside it (R6).
fn categories_view(
    visible: &[Category],
    ids: &[i64],
    counted: &[(i64, i64, Fact)],
    first: Date,
    today: Date,
) -> Vec<api::StatisticsCategory> {
    let mut in_category: HashMap<i64, Vec<&Fact>> = HashMap::new();
    for (category_id, _, fact) in counted {
        in_category.entry(*category_id).or_default().push(fact);
    }
    ids.iter()
        .map(|&category_id| {
            let facts = categories::subtree(visible, category_id)
                .into_iter()
                .flat_map(|id| in_category.get(&id).into_iter().flatten().copied());
            let totals = statistics::totals(facts, first, today);
            api::StatisticsCategory {
                category_id,
                open: totals.open,
                hours_left: hours_from_minutes(totals.remaining),
                completed: totals.completed,
                estimate: estimates_view(totals.estimates),
            }
        })
        .collect()
}

/// The tasks completed and the hours logged on each day of the week, Monday first, from
/// `first` to `today` (R9): the hours everyone logged on the tasks of the categories `ids`, or
/// only the user's when `whose` asks for their tasks.
async fn weekdays(
    db: &Database,
    ids: &[i64],
    whose: api::StatisticsWhose,
    user_id: i64,
    days: &Days,
    facts: &[Fact],
    (first, today): (Date, Date),
) -> cot::Result<Vec<api::StatisticsWeekday>> {
    let logged = queries::logged(db, ids)
        .await?
        .into_iter()
        .filter(|logged| whose == api::StatisticsWhose::Everyone || logged.by == Some(user_id));
    let logged = statistics::logged_by_weekday(
        logged.map(|logged| (days.date_of(logged.at), logged.minutes)),
        first,
        today,
    );
    let completed = statistics::completed_by_weekday(facts, first, today);
    Ok(completed
        .into_iter()
        .zip(logged)
        .map(|(completed, minutes)| api::StatisticsWeekday {
            completed,
            hours_logged: hours_from_minutes(minutes),
        })
        .collect())
}

/// Gives each completed task with an estimate the first one it had, as the history of changes
/// keeps it (H1, R5); one whose history doesn't go back to its estimate keeps the current one.
async fn first_estimates(db: &Database, counted: &mut [(i64, i64, Fact)]) -> cot::Result<()> {
    let estimated: Vec<i64> = counted
        .iter()
        .filter(|(_, _, fact)| {
            fact.estimate.is_some() && matches!(fact.closed, Some((_, Outcome::Completed)))
        })
        .map(|&(_, id, _)| id)
        .collect();
    if estimated.is_empty() {
        return Ok(());
    }
    let first = queries::first_estimates(db, &estimated).await?;
    for (_, id, fact) in counted {
        if let (Some(estimate), Some(minutes)) = (
            fact.estimate.as_mut(),
            first.get(id).and_then(|&hours| minutes_from_hours(hours)),
        ) {
            estimate.first = minutes;
        }
    }
    Ok(())
}

fn ratios_view(ratios: Ratios) -> api::StatisticsRatios {
    api::StatisticsRatios {
        tasks: ratios.tasks,
        over: ratios.over,
        median: ratios.median,
    }
}

fn estimates_view(estimates: Estimates) -> api::StatisticsEstimates {
    api::StatisticsEstimates {
        first: ratios_view(estimates.first),
        current: ratios_view(estimates.current),
    }
}

fn spread_view(spread: Spread) -> api::StatisticsSpread {
    api::StatisticsSpread {
        tasks: spread.tasks,
        median_days: spread.median,
        average_days: spread.average,
    }
}

/// When and how the task was closed, while it is (K1, T12); a close moved to an earlier day
/// (K9) is already stamped on that day.
fn closed(task: &Task) -> Option<(jiff::Timestamp, Outcome)> {
    match (task.completed, task.rejected) {
        (Some(at), _) => Some((at, Outcome::Completed)),
        (None, Some(at)) if task.skipped => Some((at, Outcome::Skipped)),
        (None, Some(at)) => Some((at, Outcome::Rejected)),
        (None, None) => None,
    }
}
