//! Rankings, computed when a list is read for the user reading it (P1–P10, ground rules in
//! docs/MILESTONES.md): loading the free time and the weights they use, and arranging a list's
//! tasks into the deadline section ranked by pressure, the tasks without a deadline merged as in
//! Whenever, and closed tasks. Nothing here is stored on a task.

use std::collections::HashMap;

use cot::auth::db::DatabaseUser;
use cot::db::{Auto, Database, DatabaseBackend, ForeignKey, Model, query};
use eventually_api as api;
use eventually_core::deadline::Deadline;
use eventually_core::effort::hours_from_minutes;
use eventually_core::free_time::{FreeTime, Override, Week};
use eventually_core::ranking::{self, Capacity, DeadlineTask, Placed, Urgency, Weights};
use jiff::civil::Date;

use crate::access::foreign_key_id;
use crate::api::tasks;
use crate::models::{Category, FreeTimeOverride, FreeTimeWeek, RankingWeights, Task};
use crate::queries;

/// The ranking weights of the server, or the defaults while the admin hasn't set any (P5).
pub(crate) async fn weights<DB: DatabaseBackend>(db: DB) -> cot::Result<Weights> {
    let stored = RankingWeights::objects().get(db).await?;
    Ok(stored.map_or_else(Weights::default, |stored| Weights {
        deadline_pressure: stored.deadline_pressure,
        hard_deadline: stored.hard_deadline,
        unblocking: stored.unblocking,
    }))
}

/// A user's free time; `None` while they haven't set it (F1, F2).
pub(crate) async fn free_time<DB: DatabaseBackend>(
    mut db: DB,
    user_id: i64,
) -> cot::Result<Option<FreeTime>> {
    let user = ForeignKey::<DatabaseUser>::PrimaryKey(Auto::fixed(user_id));
    let Some(stored) = query!(FreeTimeWeek, $user == user).get(&mut db).await? else {
        return Ok(None);
    };
    let user = ForeignKey::<DatabaseUser>::PrimaryKey(Auto::fixed(user_id));
    let overrides = query!(FreeTimeOverride, $user == user)
        .all(&mut db)
        .await?
        .into_iter()
        .map(|stored| Override {
            first: stored.first,
            last: stored.last,
            minutes: stored.minutes,
        })
        .collect();
    let free_time = FreeTime::new(week_of(&stored), overrides).map_err(cot::Error::internal)?;
    Ok(Some(free_time))
}

/// The week of free time as it was stored.
fn week_of(stored: &FreeTimeWeek) -> Week {
    let days = [
        stored.monday,
        stored.tuesday,
        stored.wednesday,
        stored.thursday,
        stored.friday,
        stored.saturday,
        stored.sunday,
    ];
    match stored.kind.as_str() {
        "every_day" => Week::EveryDay(days[0]),
        "weekdays_and_weekend" => Week::WeekdaysAndWeekend {
            weekdays: days[0],
            weekend: days[5],
        },
        _ => Week::PerWeekday(days),
    }
}

/// The name a week of free time is stored under.
pub(crate) fn week_kind(week: Week) -> &'static str {
    match week {
        Week::EveryDay(_) => "every_day",
        Week::WeekdaysAndWeekend { .. } => "weekdays_and_weekend",
        Week::PerWeekday(_) => "per_weekday",
    }
}

/// What a list's rankings are computed with: the reader's today, the free time pressure is
/// measured against, and the server's weights.
#[derive(Debug)]
pub(crate) struct Ranker {
    today: Date,
    free_time: Option<FreeTime>,
    weights: Weights,
}

impl Ranker {
    /// Loads what ranking needs, for a reader whose today is `today`, with the free time of
    /// `free_time_of`: the reader in Next up, the owner in a private category (P3, P10).
    pub(crate) async fn load<DB: DatabaseBackend>(
        mut db: DB,
        today: Date,
        free_time_of: i64,
    ) -> cot::Result<Self> {
        Ok(Self {
            today,
            free_time: free_time(&mut db, free_time_of).await?,
            weights: weights(&mut db).await?,
        })
    }

    /// Why a task with a deadline ranks where it does.
    fn deadline(&self, task: &Task, deadline: Deadline) -> ranking::Why {
        let capacity = self
            .free_time
            .as_ref()
            .map_or(Capacity::Calendar, Capacity::FreeTime);
        let task = DeadlineTask {
            due: deadline.due(),
            hard: matches!(deadline, Deadline::Hard(_)),
            start: task.start_date,
            remaining: tasks::effort(task).remaining(),
            // dependencies come in M5
            unblocks: 0,
        };
        ranking::Why::of(task, self.today, capacity, self.weights)
    }
}

/// A list's tasks, arranged.
#[derive(Debug, Default)]
pub(crate) struct Arranged {
    /// Open tasks with a deadline, ranked by deadline pressure (P3, P7).
    pub(crate) deadline: Vec<api::Task>,
    /// Open tasks without a deadline, each category's order kept and the categories merged as
    /// in Whenever (C5, P8).
    pub(crate) undated: Vec<api::Task>,
    /// Closed tasks, oldest first.
    pub(crate) closed: Vec<api::Task>,
}

impl Arranged {
    /// The whole list: the deadline section, then the tasks without a deadline, then closed
    /// tasks (C4).
    pub(crate) fn into_list(self) -> Vec<api::Task> {
        let mut list = self.deadline;
        list.extend(self.undated);
        list.extend(self.closed);
        list
    }
}

/// The tasks of these categories, each with its API representation.
pub(crate) async fn rows(
    db: &Database,
    category_ids: &[i64],
) -> cot::Result<Vec<(Task, api::Task)>> {
    let mut rows = Vec::new();
    for &category_id in category_ids {
        let key = ForeignKey::<Category>::PrimaryKey(Auto::fixed(category_id));
        let category_tasks = query!(Task, $category == key).all(db).await?;
        let time_spent = queries::time_spent_in_category(db, category_id).await?;
        let order = tasks::order_of(&category_tasks);
        rows.extend(category_tasks.into_iter().map(|task| {
            let id = task.id.expect("stored tasks have an ID");
            let view = tasks::view(&task, time_spent.get(&id).copied().unwrap_or(0), &order);
            (task, view)
        }));
    }
    Ok(rows)
}

/// Arranges tasks into their sections, saying why each open one is where it is. `tree` is the
/// IDs of the reader's categories in the order of their category tree, which breaks ties
/// between categories in Whenever.
pub(crate) fn arrange(rows: Vec<(Task, api::Task)>, tree: &[i64], ranker: &Ranker) -> Arranged {
    let place_in_tree: HashMap<i64, usize> = tree
        .iter()
        .enumerate()
        .map(|(index, &id)| (id, index))
        .collect();
    let mut arranged = Arranged::default();
    let mut deadline = Vec::new();
    let mut undated: HashMap<i64, Vec<(api::Task, Placed)>> = HashMap::new();
    for (task, mut view) in rows {
        match (view.section, tasks::deadline(&task)) {
            (Some(api::Section::Deadline), Some(due)) => {
                let why = ranker.deadline(&task, due);
                view.why = Some(deadline_view(why));
                deadline.push((view, why));
            }
            (Some(api::Section::Ordered | api::Section::Unranked), _) => {
                let placed = Placed {
                    category: place_in_tree
                        .get(&view.category_id)
                        .copied()
                        .unwrap_or(usize::MAX),
                    rank: view.rank,
                    unranked_since: task.unranked_since.unwrap_or(task.created),
                    unblocks: 0,
                };
                undated
                    .entry(view.category_id)
                    .or_default()
                    .push((view, placed));
            }
            _ => arranged.closed.push(view),
        }
    }

    deadline.sort_by(|(a, a_why), (b, b_why)| a_why.cmp_rank(b_why).then(a.id.cmp(&b.id)));
    arranged.deadline = deadline.into_iter().map(|(view, _)| view).collect();

    let lists = undated
        .into_values()
        .map(|mut list| {
            // the category's order: ranked tasks by rank, then Unranked ones longest waiting first
            list.sort_by_key(|(view, placed)| {
                (
                    placed.rank.is_none(),
                    placed.rank,
                    placed.unranked_since,
                    view.id,
                )
            });
            list
        })
        .collect();
    arranged.undated = ranking::whenever(lists)
        .into_iter()
        .map(|(mut view, placed)| {
            view.why = Some(match placed.rank {
                Some(rank) => api::Why::Ordered {
                    rank,
                    unblocks: placed.unblocks,
                },
                None => api::Why::Unranked {
                    since: placed.unranked_since,
                    unblocks: placed.unblocks,
                },
            });
            view
        })
        .collect();

    arranged.closed.sort_by_key(|view| view.id);
    arranged
}

/// The API representation of why a task with a deadline ranks where it does.
fn deadline_view(why: ranking::Why) -> api::Why {
    let days = |days: i64| u32::try_from(days).unwrap_or(u32::MAX);
    let urgency = match why.urgency {
        Urgency::Overdue { days: overdue } => api::Urgency::Overdue {
            days: days(overdue),
        },
        Urgency::NoFreeTime {
            remaining,
            days_left,
        } => api::Urgency::NoFreeTime {
            remaining: hours_from_minutes(remaining),
            days_left: days(days_left),
        },
        Urgency::Pressure {
            remaining,
            days_left,
            free,
            pressure,
        } => api::Urgency::Pressure {
            remaining: hours_from_minutes(remaining),
            days_left: days(days_left),
            free: free.map(hours_from_minutes),
            pressure,
        },
        Urgency::Unestimated { days_left } => api::Urgency::Unestimated {
            days_left: days(days_left),
        },
    };
    api::Why::Deadline {
        urgency,
        hard: why.hard,
        unblocks: why.unblocks,
        score: why.score,
    }
}

/// The IDs of a user's categories in the order of their category tree: each category followed
/// by its sub-categories, siblings with the Inbox first and then in the order they were created,
/// as the sidebar shows them.
pub(crate) fn tree_order(categories: &[Category]) -> Vec<i64> {
    fn visit(categories: &[Category], parent: Option<i64>, out: &mut Vec<i64>) {
        let mut children: Vec<&Category> = categories
            .iter()
            .filter(|category| category.parent.as_ref().map(foreign_key_id) == parent)
            .collect();
        children.sort_by_key(|category| (!category.is_inbox, category.id.expect("stored")));
        for child in children {
            let id = child.id.expect("stored categories have an ID");
            out.push(id);
            visit(categories, Some(id), out);
        }
    }

    let mut out = Vec::with_capacity(categories.len());
    visit(categories, None, &mut out);
    out
}
