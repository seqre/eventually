//! The lists across categories (P7–P9, P11–P13): Next up, Whenever, Quick wins and Up for grabs,
//! and the ranking weights they use (P4, P5).

use cot::auth::Auth;
use cot::db::{Auto, Database, Model};
use cot::json::Json;
use cot::request::extractors::{State, UrlQuery};
use eventually_api as api;
use eventually_core::effort::minutes_from_hours;
use eventually_core::ranking::Weights;
use eventually_core::{Clock, deadline};
use jiff::civil::Date;

use super::{ClockState, categories, user_id};
use crate::access::{self, Sharing, foreign_key_id};
use crate::accounts;
use crate::api::error::ApiError;
use crate::assignment;
use crate::events::{self, Change};
use crate::models::{Profile, RankingWeights};
use crate::ranking::{self, Arranged};
use crate::tree::Tree;
use crate::viewer::Viewer;

/// Returns the ranking weights of the server.
pub(super) async fn weights(auth: Auth, db: Database) -> cot::Result<Json<api::RankingWeights>> {
    user_id(&auth)?;
    Ok(Json(weights_view(ranking::weights(&db).await?)))
}

/// Sets the ranking weights of the server. Only the admin can do this (P5, S2).
pub(super) async fn set_weights(
    auth: Auth,
    db: Database,
    State(clock): ClockState,
    Json(request): Json<api::RankingWeights>,
) -> cot::Result<Json<api::RankingWeights>> {
    let id = user_id(&auth)?;
    let (_, profile) = accounts::get(&db, id).await?;
    if !profile.is_admin {
        return Err(ApiError::AdminOnly.into());
    }
    let weights = [
        request.deadline_pressure,
        request.hard_deadline,
        request.unblocking,
    ];
    if !weights
        .iter()
        .all(|weight| weight.is_finite() && *weight >= 0.0)
    {
        return Err(ApiError::invalid("ranking weights are numbers of 0 or more").into());
    }

    let mut transaction = db.begin().await?;
    let before = weights_view(ranking::weights(&mut transaction).await?);
    let mut stored = RankingWeights::objects()
        .get(&mut transaction)
        .await?
        .unwrap_or(RankingWeights {
            id: Auto::auto(),
            deadline_pressure: 0.0,
            hard_deadline: 0.0,
            unblocking: 0.0,
        });
    stored.deadline_pressure = request.deadline_pressure;
    stored.hard_deadline = request.hard_deadline;
    stored.unblocking = request.unblocking;
    stored.save(&mut transaction).await?;
    if request != before {
        events::record(
            &mut transaction,
            Some(id),
            clock.now(),
            Change::updated(
                "ranking_weights.updated",
                "ranking_weights",
                stored.id.expect("the weights were just stored"),
                &before,
                &request,
            ),
        )
        .await?;
    }
    transaction.commit().await?;
    Ok(Json(request))
}

fn weights_view(weights: Weights) -> api::RankingWeights {
    api::RankingWeights {
        deadline_pressure: weights.deadline_pressure,
        hard_deadline: weights.hard_deadline,
        unblocking: weights.unblocking,
    }
}

/// Next up: the user's tasks with a deadline across all categories, ranked by deadline pressure
/// with the user's own free time (P7, P10). The tasks due later than two months from today are
/// left out unless the query asks for them.
pub(super) async fn next_up(
    auth: Auth,
    db: Database,
    State(clock): ClockState,
    UrlQuery(query): UrlQuery<api::RankedListQuery>,
) -> cot::Result<Json<Vec<api::Task>>> {
    let arranged = arranged(
        &db,
        &auth,
        clock.as_ref(),
        &query,
        Whose::Mine,
        |_, _, _| true,
    )
    .await?;
    if query.later {
        return Ok(Json(arranged.deadline));
    }
    let (_, profile) = accounts::get(&db, user_id(&auth)?).await?;
    let today = accounts::today(&profile, clock.as_ref());
    Ok(Json(without_later(arranged.deadline, today)))
}

/// The ranked `rows` without the tasks due later (P7): each top-level task goes with the
/// sub-tasks that follow it, and stays when any of them is due within two months of `today`.
fn without_later(rows: Vec<api::Task>, today: Date) -> Vec<api::Task> {
    let mut kept = Vec::new();
    let mut group: Vec<api::Task> = Vec::new();
    let mut keep = |group: &mut Vec<api::Task>| {
        let soon = group.iter().any(|task| {
            task.effective_due
                .is_some_and(|due| !deadline::is_due_later(due, today))
        });
        if soon {
            kept.append(group);
        }
        group.clear();
    };
    for row in rows {
        let follows = row
            .parent_id
            .is_some_and(|parent| group.iter().any(|task| task.id == parent));
        if !follows {
            keep(&mut group);
        }
        group.push(row);
    }
    keep(&mut group);
    kept
}

/// Whenever: the user's tasks without a deadline across all categories, each category's order
/// kept, the categories interleaved and Unranked tasks last (P8).
pub(super) async fn whenever(
    auth: Auth,
    db: Database,
    State(clock): ClockState,
    UrlQuery(query): UrlQuery<api::RankedListQuery>,
) -> cot::Result<Json<Vec<api::Task>>> {
    let arranged = arranged(
        &db,
        &auth,
        clock.as_ref(),
        &query,
        Whose::Mine,
        |_, _, _| true,
    )
    .await?;
    Ok(Json(arranged.undated))
}

/// Quick wins: the user's tasks whose original estimate is at most their limit, with a deadline
/// as in Next up and then without one as in Whenever (P12). The list is there whether or not the
/// user has turned it on; the setting says whether the app shows it.
pub(super) async fn quick_wins(
    auth: Auth,
    db: Database,
    State(clock): ClockState,
    UrlQuery(query): UrlQuery<api::RankedListQuery>,
) -> cot::Result<Json<Vec<api::Task>>> {
    let small = |profile: &Profile, tree: &Tree, id: i64| {
        tree.effort(id)
            .estimate()
            .is_some_and(|estimate| estimate <= profile.quick_win_limit)
    };
    let arranged = arranged(&db, &auth, clock.as_ref(), &query, Whose::Mine, small).await?;
    let mut list = arranged.deadline;
    list.extend(arranged.undated);
    Ok(Json(list))
}

/// Up for grabs: the unassigned tasks of the user's shared categories, with a deadline as in Next
/// up and then without one as in Whenever (P11). Claiming one assigns it to the user.
pub(super) async fn up_for_grabs(
    auth: Auth,
    db: Database,
    State(clock): ClockState,
    UrlQuery(query): UrlQuery<api::RankedListQuery>,
) -> cot::Result<Json<Vec<api::Task>>> {
    let arranged = arranged(
        &db,
        &auth,
        clock.as_ref(),
        &query,
        Whose::UpForGrabs,
        |_, _, _| true,
    )
    .await?;
    let mut list = arranged.deadline;
    list.extend(arranged.undated);
    Ok(Json(list))
}

/// Whose tasks a list across categories holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Whose {
    /// The user's: those assigned to them, and every task of their private categories (P9).
    Mine,
    /// Nobody's yet: the unassigned tasks of shared categories (P11).
    UpForGrabs,
    /// The user's, and the unassigned tasks of shared categories, whose pacing every member is
    /// told about until someone claims them (F7).
    MineOrUnclaimed,
}

impl Whose {
    /// Whether the task belongs in the list of `user_id`.
    pub(crate) fn holds(self, sharing: &Sharing, user_id: i64, tree: &Tree, id: i64) -> bool {
        let task = tree.task(id);
        let category_id = foreign_key_id(&task.category);
        let shared = sharing.is_shared(category_id);
        let assignee = assignment::of(task);
        let mine = if shared {
            assignee == Some(user_id)
        } else {
            sharing.owner(category_id) == Some(user_id)
        };
        let unclaimed = shared && assignee.is_none();
        match self {
            Self::Mine => mine,
            Self::UpForGrabs => unclaimed,
            Self::MineOrUnclaimed => mine || unclaimed,
        }
    }
}

/// The open tasks of `whose` that have started (or all of them, when asked) and that `fits` lets
/// in, across the user's categories or in the asked-for category's subtree, ranked for them (P9,
/// P13). A sub-task follows its parent when both are let in, and is ranked on its own otherwise.
async fn arranged(
    db: &Database,
    auth: &Auth,
    clock: &dyn Clock,
    query: &api::RankedListQuery,
    whose: Whose,
    fits: impl Fn(&Profile, &Tree, i64) -> bool,
) -> cot::Result<Arranged> {
    let user_id = user_id(auth)?;
    let (_, profile) = accounts::get(db, user_id).await?;
    let viewer = Viewer::load(db, user_id, clock).await?;
    let today = viewer.today();
    let available = query
        .available
        .map(|hours| {
            minutes_from_hours(hours)
                .ok_or_else(|| ApiError::invalid("available time is given in hours, from 0"))
        })
        .transpose()?;
    let (sharing, categories) = categories::visible(db, user_id).await?;
    let ids = match query.category_id {
        Some(category_id) => {
            access::category(db, user_id, category_id).await?;
            categories::subtree(&categories, category_id)
        }
        None => categories
            .iter()
            .map(|category| category.id.expect("stored categories have an ID"))
            .collect(),
    };

    let trees = ranking::trees(db, &ids).await?;
    let include = |tree: &Tree, id: i64| {
        let started = query.upcoming || tree.has_started(id, today);
        // "I have 15 minutes": only tasks known to fit
        let fits_in = available.is_none_or(|available| {
            tree.effort(id)
                .remaining()
                .is_some_and(|remaining| remaining <= available)
        });
        tree.is_open(id)
            && started
            && fits_in
            && whose.holds(&sharing, user_id, tree, id)
            && fits(&profile, tree, id)
    };
    let tree = ranking::tree_order(&categories);
    Ok(ranking::arrange(&trees, include, &tree, &viewer))
}
