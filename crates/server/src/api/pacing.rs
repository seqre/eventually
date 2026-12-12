//! Pacing for all of the user's tasks together and its nudges (F4, F5), and the user's safety
//! margin settings (M1–M6).

use std::collections::{BTreeMap, HashMap, HashSet};

use cot::auth::Auth;
use cot::auth::db::DatabaseUser;
use cot::db::{Auto, Database, ForeignKey, Model, query};
use cot::json::Json;
use cot::request::extractors::{State, UrlQuery};
use eventually_api as api;
use eventually_core::Clock;
use eventually_core::effort::{hours_from_minutes, minutes_from_hours};
use eventually_core::margin::{Margin, Range};
use eventually_core::pacing::{self, Stretch};
use jiff::ToSpan;
use jiff::civil::Date;

use super::lists::Whose;
use super::{ClockState, categories, user_id};
use crate::access::{self, foreign_key_id};
use crate::accounts;
use crate::api::error::ApiError;
use crate::events::{self, Change};
use crate::models::{MarginCategory, MarginRange};
use crate::ranking;
use crate::tree::Tree;
use crate::viewer::{self, MarginSettings, Viewer, own_share};

/// Returns how all of the user's open tasks with a deadline are paced together, with their
/// effective deadlines, and the nudges for what needs attention (F4, F5). The user's tasks are
/// those of `Whose::Mine`; the unassigned tasks of their shared categories are not part of their
/// load, but warn them too until someone claims them (F7).
pub(super) async fn summary(
    auth: Auth,
    db: Database,
    State(clock): ClockState,
) -> cot::Result<Json<api::PacingSummary>> {
    let user_id = user_id(&auth)?;
    Ok(Json(of_user(&db, user_id, clock.as_ref()).await?))
}

/// How all of the open tasks of the user `user_id` are paced together, and the nudges, as
/// `GET /api/v1/me/pacing` returns them; the digests send the nudges (M10).
pub(crate) async fn of_user(
    db: &Database,
    user_id: i64,
    clock: &dyn Clock,
) -> cot::Result<api::PacingSummary> {
    let viewer = Viewer::load(db, user_id, clock).await?;
    let (sharing, categories) = categories::visible(db, user_id).await?;
    let ids: Vec<i64> = categories
        .iter()
        .map(|category| category.id.expect("stored categories have an ID"))
        .collect();
    let trees = ranking::trees(db, &ids).await?;

    let mut unestimated = 0;
    for tree in &trees {
        unestimated += tree
            .ids()
            .filter(|&id| {
                tree.is_open(id)
                    && Whose::Mine.holds(&sharing, user_id, tree, id)
                    && viewer.effective_due_of(tree, id).is_some()
                    && own_share(tree, id).is_none()
            })
            .fold(0, |count, _| count + 1);
    }
    let due: Vec<(i64, Date)> = viewer
        .plan()
        .tasks()
        .iter()
        .map(|task| (task.remaining, task.due))
        .collect();
    let today = viewer.today();
    let tightest = pacing::tightest(&due, today, viewer.free_time_left(), viewer.limits());

    // every open task of the user's or up for grabs, started or not, in the order of Next up
    let order = ranking::tree_order(&categories);
    let warned = ranking::arrange(
        &trees,
        |tree, id| tree.is_open(id) && Whose::MineOrUnclaimed.holds(&sharing, user_id, tree, id),
        &order,
        &viewer,
    );
    let mine = ranking::arrange(
        &trees,
        |tree, id| tree.is_open(id) && Whose::Mine.holds(&sharing, user_id, tree, id),
        &order,
        &viewer,
    );
    let mut warnings: Vec<api::PacingWarning> = tightest
        .and_then(|stretch| Some((stretch.status?, stretch.until)))
        .filter(|&(status, _)| status != pacing::Status::OnTrack)
        .map(|(status, until)| api::PacingWarning::Overall {
            status: viewer::status_view(status),
            until,
        })
        .into_iter()
        .collect();
    let mut over = Vec::new();
    let mut tight = Vec::new();
    // a task past its deadline is overdue rather than behind pace
    for task in outermost(&warned.deadline, |pacing| {
        pacing.days_left > 0
            && matches!(
                pacing.status,
                Some(api::PacingStatus::Tight | api::PacingStatus::Over)
            )
    }) {
        let pacing = task.pacing.expect("only paced tasks warn");
        let warning = api::PacingWarning::Task {
            task_id: task.id,
            title: task.title.clone(),
            pacing,
        };
        if pacing.status == Some(api::PacingStatus::Over) {
            over.push(warning);
        } else {
            tight.push(warning);
        }
    }
    warnings.extend(over);
    warnings.extend(tight);
    warnings.extend(
        outermost(&warned.deadline, |pacing| pacing.stalled)
            .into_iter()
            .map(|task| api::PacingWarning::Stalled {
                task_id: task.id,
                title: task.title.clone(),
                pacing: task.pacing.expect("only paced tasks stall"),
            }),
    );

    let logged = logged_days(db, user_id, &viewer).await?;
    let last = today.saturating_add((PLANNED_DAYS - 1).days());
    let days = day_views(
        today,
        last,
        &mine.deadline,
        &titles(&trees),
        &viewer,
        &logged,
    );
    Ok(api::PacingSummary {
        tightest: tightest.map(|stretch| stretch_view(&stretch)),
        unestimated,
        warnings,
        days,
    })
}

/// Returns the user's days in a range, as far as there is anything to show: back to the first
/// day with time logged and on to the last with anything planned (F4, F10).
pub(super) async fn days(
    auth: Auth,
    db: Database,
    State(clock): ClockState,
    UrlQuery(query): UrlQuery<api::PacingDaysQuery>,
) -> cot::Result<Json<api::PacingDays>> {
    if query.to < query.from {
        return Err(ApiError::invalid("the range of days ends before it starts").into());
    }
    let user_id = user_id(&auth)?;
    let viewer = Viewer::load(&db, user_id, clock.as_ref()).await?;
    let (sharing, categories) = categories::visible(&db, user_id).await?;
    let ids: Vec<i64> = categories
        .iter()
        .map(|category| category.id.expect("stored categories have an ID"))
        .collect();
    let trees = ranking::trees(&db, &ids).await?;
    let mine = ranking::arrange(
        &trees,
        |tree, id| tree.is_open(id) && Whose::Mine.holds(&sharing, user_id, tree, id),
        &ranking::tree_order(&categories),
        &viewer,
    );
    let logged = logged_days(&db, user_id, &viewer).await?;

    let today = viewer.today();
    let earliest = logged
        .first_key_value()
        .map_or(today, |(&first, _)| first.min(today));
    let latest = viewer
        .plan()
        .last_day()
        .max(today.saturating_add((PLANNED_DAYS - 1).days()));
    Ok(Json(api::PacingDays {
        days: day_views(
            query.from.max(earliest),
            query.to.min(latest),
            &mine.deadline,
            &titles(&trees),
            &viewer,
            &logged,
        ),
        earliest,
        latest,
    }))
}

/// How many days the plan in the summary shows, today included.
const PLANNED_DAYS: i64 = 14;

/// The minutes the user logged on each task, by the day in their time zone, leaving out check-ins
/// without a duration.
async fn logged_days(
    db: &Database,
    user_id: i64,
    viewer: &Viewer,
) -> cot::Result<BTreeMap<Date, BTreeMap<i64, i64>>> {
    let mut days: BTreeMap<Date, BTreeMap<i64, i64>> = BTreeMap::new();
    for check_in in viewer::check_ins_of(db, user_id).await? {
        let Some(minutes) = check_in.minutes else {
            continue;
        };
        let task = foreign_key_id(&check_in.task);
        *days
            .entry(viewer.date_of(check_in.at))
            .or_default()
            .entry(task)
            .or_default() += minutes;
    }
    Ok(days)
}

/// The title of every task the user sees, to name the tasks of each day by.
fn titles(trees: &[Tree]) -> HashMap<i64, &str> {
    trees
        .iter()
        .flat_map(|tree| tree.ids().map(move |id| (id, tree.task(id).title.as_str())))
        .collect()
}

/// The days from `from` through `to`, with the tasks of each day in the order of `list`, the
/// tasks ranked by a deadline as in Next up, and named by `titles`.
fn day_views(
    from: Date,
    to: Date,
    list: &[api::Task],
    titles: &HashMap<i64, &str>,
    viewer: &Viewer,
    logged: &BTreeMap<Date, BTreeMap<i64, i64>>,
) -> Vec<api::PacingDay> {
    let order: HashMap<i64, usize> = list
        .iter()
        .enumerate()
        .map(|(index, task)| (task.id, index))
        .collect();
    let place = |id: i64| (order.get(&id).copied().unwrap_or(usize::MAX), id);
    let hours = |shares: &[(i64, i64)], must: &[(i64, i64)]| -> Vec<api::PlannedTask> {
        shares
            .iter()
            .map(|&(task_id, minutes)| api::PlannedTask {
                task_id,
                title: titles.get(&task_id).map(|&title| title.to_owned()),
                hours: hours_from_minutes(minutes),
                must: must
                    .iter()
                    .find(|&&(id, _)| id == task_id)
                    .map_or(0.0, |&(_, minutes)| hours_from_minutes(minutes)),
            })
            .collect()
    };
    from.series(1.day())
        .take_while(|&date| date <= to)
        .map(|date| {
            let mut day = viewer.plan().day(date);
            day.shares.sort_by_key(|&(task_id, _)| place(task_id));
            let mut logged: Vec<(i64, i64)> = logged
                .get(&date)
                .into_iter()
                .flatten()
                .map(|(&task_id, &minutes)| (task_id, minutes))
                .collect();
            logged.sort_by_key(|&(task_id, _)| place(task_id));
            api::PacingDay {
                date,
                // the whole day's, with the time already logged in it
                free: viewer
                    .free_time()
                    .map(|free_time| hours_from_minutes(free_time.on(date))),
                planned: hours_from_minutes(day.planned()),
                must: day
                    .must
                    .as_ref()
                    .map(|must| hours_from_minutes(must.iter().map(|&(_, minutes)| minutes).sum())),
                tasks: hours(&day.shares, day.must.as_deref().unwrap_or_default()),
                logged: hours_from_minutes(logged.iter().map(|&(_, minutes)| minutes).sum()),
                logged_tasks: hours(&logged, &[]),
            }
        })
        .collect()
}

/// The tasks of a list whose pacing `warns`, leaving out those part of a task that is already
/// in, so a sub-task is named only when its parent isn't.
fn outermost(list: &[api::Task], warns: impl Fn(&api::Pacing) -> bool) -> Vec<&api::Task> {
    let parents: HashMap<i64, Option<i64>> =
        list.iter().map(|task| (task.id, task.parent_id)).collect();
    let mut warned = HashSet::new();
    let mut out = Vec::new();
    for task in list {
        if !task.pacing.as_ref().is_some_and(&warns) {
            continue;
        }
        let mut parent = task.parent_id;
        let mut inside = false;
        while let Some(id) = parent {
            inside |= warned.contains(&id);
            parent = parents.get(&id).copied().flatten();
        }
        if !inside {
            warned.insert(task.id);
            out.push(task);
        }
    }
    out
}

/// The API representation of a stretch.
fn stretch_view(stretch: &Stretch) -> api::Stretch {
    let count = |n: i64| u32::try_from(n.max(0)).unwrap_or(u32::MAX);
    api::Stretch {
        until: stretch.until,
        days: count(stretch.days),
        needed: hours_from_minutes(stretch.needed),
        needed_per_day: stretch.needed_per_day() / 60.0,
        tasks: stretch.tasks,
        free: stretch.free.map(hours_from_minutes),
        free_per_day: stretch.free_per_day().map(|minutes| minutes / 60.0),
        status: stretch.status.map(viewer::status_view),
    }
}

/// Returns the user's safety margin settings.
pub(super) async fn margin(auth: Auth, db: Database) -> cot::Result<Json<api::Margin>> {
    let id = user_id(&auth)?;
    let (_, profile) = accounts::get(&db, id).await?;
    let settings = viewer::margin_settings(&db, id, &profile).await?;
    Ok(Json(margin_view(&settings)))
}

/// Replaces the user's safety margin settings: the table, the switches for soft deadlines and
/// recurring tasks, and the categories it is turned off or back on for (M2, M5, M6).
pub(super) async fn set_margin(
    auth: Auth,
    db: Database,
    State(clock): ClockState,
    Json(request): Json<api::Margin>,
) -> cot::Result<Json<api::Margin>> {
    let id = user_id(&auth)?;
    let ranges = request
        .ranges
        .iter()
        .map(|range| {
            let from = minutes_from_hours(range.from)
                .ok_or_else(|| ApiError::invalid("a range starts at 0 hours or more"))?;
            Ok(Range {
                from,
                percent: range.percent,
            })
        })
        .collect::<Result<Vec<_>, ApiError>>()?;
    let margin = Margin::new(ranges).map_err(|error| ApiError::invalid(error.to_string()))?;
    let mut seen = HashSet::new();
    if !request
        .categories
        .iter()
        .all(|category| seen.insert(category.category_id))
    {
        return Err(ApiError::invalid("each category can be in the list once").into());
    }

    let mut transaction = db.begin().await?;
    let (_, mut profile) = accounts::get(&mut transaction, id).await?;
    for category in &request.categories {
        access::category(&mut transaction, id, category.category_id).await?;
    }
    let before = margin_view(&viewer::margin_settings(&mut transaction, id, &profile).await?);
    let user = || ForeignKey::<DatabaseUser>::PrimaryKey(Auto::fixed(id));
    let key = user();
    query!(MarginRange, $user == key)
        .delete(&mut transaction)
        .await?;
    let key = user();
    query!(MarginCategory, $user == key)
        .delete(&mut transaction)
        .await?;
    for range in margin.ranges() {
        let mut stored = MarginRange {
            id: Auto::auto(),
            user: user(),
            from_minutes: range.from,
            percent: i64::from(range.percent),
        };
        stored.insert(&mut transaction).await?;
    }
    for category in &request.categories {
        let mut stored = MarginCategory {
            id: Auto::auto(),
            user: user(),
            category: ForeignKey::PrimaryKey(Auto::fixed(category.category_id)),
            applies: category.applies,
        };
        stored.insert(&mut transaction).await?;
    }
    profile.margin_soft_deadlines = request.soft_deadlines;
    profile.margin_recurring = request.recurring;
    profile.update(&mut transaction).await?;

    let after = margin_view(&viewer::margin_settings(&mut transaction, id, &profile).await?);
    if after != before {
        events::record(
            &mut transaction,
            Some(id),
            clock.now(),
            Change::updated("margin.updated", "margin", id, &before, &after),
        )
        .await?;
    }
    transaction.commit().await?;
    Ok(Json(after))
}

/// The API representation of a user's safety margin settings.
fn margin_view(settings: &MarginSettings) -> api::Margin {
    api::Margin {
        ranges: settings
            .margin
            .ranges()
            .iter()
            .map(|range| api::MarginRange {
                from: hours_from_minutes(range.from),
                percent: range.percent,
            })
            .collect(),
        soft_deadlines: settings.soft_deadlines,
        recurring: settings.recurring,
        categories: settings
            .categories
            .iter()
            .map(|&(category_id, applies)| api::MarginCategory {
                category_id,
                applies,
            })
            .collect(),
    }
}
