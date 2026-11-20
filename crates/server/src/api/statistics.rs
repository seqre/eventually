//! Statistics: how the work went over time, added up for the reader (R1–R4).

use cot::auth::Auth;
use cot::db::Database;
use cot::json::Json;
use cot::request::extractors::{State, UrlQuery};
use eventually_api as api;
use eventually_core::statistics::{self, By, Fact, Outcome, Period};

use super::lists::Whose;
use super::{ClockState, categories, user_id};
use crate::models::Task;
use crate::{access, accounts, ranking};

/// Returns what happened to the tasks the user can see in each week or month of the period: how
/// many were created and closed, and how many were open at its end (R1–R3). Only tasks without
/// sub-tasks count, since a parent only groups them, and each occurrence of a recurring task
/// counts on its own.
pub(super) async fn summary(
    auth: Auth,
    db: Database,
    State(clock): ClockState,
    UrlQuery(query): UrlQuery<api::StatisticsQuery>,
) -> cot::Result<Json<api::Statistics>> {
    let user_id = user_id(&auth)?;
    let (_, profile) = accounts::get(&db, user_id).await?;
    let days = accounts::days_of(&profile);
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

    let mut facts = Vec::new();
    for tree in ranking::trees(&db, &ids).await? {
        for id in tree.ids() {
            let counts = tree.children(Some(id)).is_empty()
                && match query.whose {
                    api::StatisticsWhose::Everyone => true,
                    api::StatisticsWhose::Mine => Whose::Mine.holds(&sharing, user_id, &tree, id),
                };
            if counts {
                let task = tree.task(id);
                facts.push(Fact {
                    created: days.date_of(task.created),
                    closed: closed(task).map(|(at, outcome)| (days.date_of(at), outcome)),
                });
            }
        }
    }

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
    let buckets = statistics::buckets(
        period,
        by,
        days.today(clock.as_ref()),
        statistics::earliest(&facts),
    );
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
            })
            .collect(),
    }))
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
