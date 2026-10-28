//! Rankings, computed when a list is read for the user reading it (P1–P10, ground rules in
//! docs/MILESTONES.md): loading the free time and the weights they use, and arranging a list's
//! tasks into the deadline section ranked by pressure, the tasks without a deadline merged as in
//! Whenever, and closed tasks. Nothing here is stored on a task.

use std::collections::{HashMap, HashSet};

use cot::auth::db::DatabaseUser;
use cot::db::{Auto, Database, DatabaseBackend, ForeignKey, Model, query};
use eventually_api as api;
use eventually_core::deadline::Deadline;
use eventually_core::effort::hours_from_minutes;
use eventually_core::free_time::{FreeTime, Override, Week};
use eventually_core::ranking::{self, Capacity, DeadlineTask, Placed, Urgency, Weights};
use jiff::civil::Date;

use crate::access::foreign_key_id;
use crate::models::{Category, FreeTimeOverride, FreeTimeWeek, RankingWeights, Task};
use crate::queries;
use crate::tree::Tree;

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

    /// Why a task with this deadline, start date and remaining effort ranks where it does.
    fn deadline(
        &self,
        deadline: Deadline,
        start: Option<Date>,
        remaining: Option<i64>,
    ) -> ranking::Why {
        let capacity = self
            .free_time
            .as_ref()
            .map_or(Capacity::Calendar, Capacity::FreeTime);
        let task = DeadlineTask {
            due: deadline.due(),
            hard: matches!(deadline, Deadline::Hard(_)),
            start,
            remaining,
            // dependencies aren't scheduled yet (docs/MILESTONES.md)
            unblocks: 0,
        };
        ranking::Why::of(task, self.today, capacity, self.weights)
    }

    /// Why a task ranked by a deadline ranks where it does: by its own deadline or an open
    /// sub-task's, whichever ranks it higher (T6), with the ID of that sub-task.
    fn most_pressing(&self, tree: &Tree, id: i64) -> (ranking::Why, Option<i64>) {
        tree.deadlines(id)
            .into_iter()
            .map(|(task_id, deadline)| {
                let why = self.deadline(
                    deadline,
                    tree.task(task_id).start_date,
                    tree.effort(task_id).remaining(),
                );
                (why, (task_id != id).then_some(task_id))
            })
            // the task's own deadline comes first, so it wins a tie
            .min_by(|(a, _), (b, _)| a.cmp_rank(b))
            .expect("a task ranked by a deadline has one")
    }
}

/// A list's tasks, arranged.
#[derive(Debug, Default)]
pub(crate) struct Arranged {
    /// Open tasks ranked by a deadline (P3, P7), each followed by its sub-tasks.
    pub(crate) deadline: Vec<api::Task>,
    /// Open tasks without a deadline, each category's order kept and the categories merged as
    /// in Whenever (C5, P8), each followed by its sub-tasks.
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

/// The trees of tasks of these categories, with the time spent on each task.
pub(crate) async fn trees(db: &Database, category_ids: &[i64]) -> cot::Result<Vec<Tree>> {
    let mut trees = Vec::with_capacity(category_ids.len());
    for &category_id in category_ids {
        let key = ForeignKey::<Category>::PrimaryKey(Auto::fixed(category_id));
        let tasks = query!(Task, $category == key).all(db).await?;
        let time_spent = queries::time_spent_in_category(db, category_id).await?;
        trees.push(Tree::new(tasks, time_spent));
    }
    Ok(trees)
}

/// Where a task is among its siblings, or among the top-level tasks of a list.
#[derive(Debug, Clone, Copy)]
enum Placing {
    /// Ranked by a deadline: its own, or the sub-task's with this ID.
    Deadline(ranking::Why, Option<i64>),
    /// Without a deadline, in its order or in Unranked.
    Undated(Placed),
}

impl Placing {
    fn why(self) -> api::Why {
        match self {
            Self::Deadline(why, sub_task_id) => deadline_view(why, sub_task_id),
            Self::Undated(placed) => match placed.rank {
                Some(rank) => api::Why::Ordered {
                    rank,
                    unblocks: placed.unblocks,
                },
                None => api::Why::Unranked {
                    since: placed.unranked_since,
                    unblocks: placed.unblocks,
                },
            },
        }
    }
}

/// A task followed by its sub-tasks, as they come in a list.
type Group = (Vec<api::Task>, Placing);

/// The order of tasks of one category and parent (C4): those ranked by a deadline by it, then
/// the ordered ones by rank, then the Unranked ones longest waiting first.
fn in_list_order(a: &Group, b: &Group) -> std::cmp::Ordering {
    list_order((a.1, a.0[0].id), (b.1, b.0[0].id))
}

/// [`in_list_order`] for tasks with these placings and IDs.
fn list_order(a: (Placing, i64), b: (Placing, i64)) -> std::cmp::Ordering {
    let key = |placed: &Placed| (placed.rank.is_none(), placed.rank, placed.unranked_since);
    match (a.0, b.0) {
        (Placing::Deadline(a_why, _), Placing::Deadline(b_why, _)) => a_why.cmp_rank(&b_why),
        (Placing::Deadline(..), Placing::Undated(_)) => std::cmp::Ordering::Less,
        (Placing::Undated(_), Placing::Deadline(..)) => std::cmp::Ordering::Greater,
        (Placing::Undated(a), Placing::Undated(b)) => key(&a).cmp(&key(&b)),
    }
    .then(a.1.cmp(&b.1))
}

/// Arranges the tasks of these trees that `include` lets in into their sections, saying why each
/// open one is where it is. Only the top-level tasks among them are ranked; each is followed by
/// its sub-tasks that are let in, ordered among their siblings the same way (T6). `tree` is the
/// IDs of the reader's categories in the order of their category tree, which breaks ties
/// between categories in Whenever.
pub(crate) fn arrange(
    trees: &[Tree],
    include: impl Fn(&Tree, i64) -> bool,
    tree: &[i64],
    ranker: &Ranker,
) -> Arranged {
    let place_in_tree: HashMap<i64, usize> = tree
        .iter()
        .enumerate()
        .map(|(index, &id)| (id, index))
        .collect();
    let mut arranged = Arranged::default();
    let mut deadline = Vec::new();
    let mut undated = Vec::new();
    for tree in trees {
        let included: HashSet<i64> = tree.ids().filter(|&id| include(tree, id)).collect();
        let open: HashSet<i64> = included
            .iter()
            .copied()
            .filter(|&id| tree.is_open(id))
            .collect();
        arranged.closed.extend(
            included
                .iter()
                .filter(|id| !open.contains(id))
                .map(|&id| tree.view(id)),
        );
        let Some(&any) = open.iter().next() else {
            continue;
        };
        let category_id = foreign_key_id(&tree.task(any).category);
        let category = place_in_tree
            .get(&category_id)
            .copied()
            .unwrap_or(usize::MAX);
        let mut roots: Vec<i64> = open
            .iter()
            .copied()
            .filter(|&id| {
                tree.task(id)
                    .parent
                    .as_ref()
                    .is_none_or(|parent| !open.contains(&foreign_key_id(parent)))
            })
            .collect();
        roots.sort_unstable();
        let mut list = Vec::new();
        for root in roots {
            let group = group(tree, root, &open, category, ranker);
            match group.1 {
                Placing::Deadline(..) => deadline.push(group),
                Placing::Undated(placed) => list.push((group.0, placed)),
            }
        }
        list.sort_by(|(a, a_placed), (b, b_placed)| {
            list_order(
                (Placing::Undated(*a_placed), a[0].id),
                (Placing::Undated(*b_placed), b[0].id),
            )
        });
        undated.push(list);
    }

    deadline.sort_by(in_list_order);
    arranged.deadline = deadline.into_iter().flat_map(|(rows, _)| rows).collect();
    arranged.undated = ranking::whenever(undated)
        .into_iter()
        .flat_map(|(rows, _)| rows)
        .collect();
    arranged.closed.sort_by_key(|view| view.id);
    arranged
}

/// The open task `id` followed by its open sub-tasks in `open`, each followed by theirs, with
/// why each is where it is.
fn group(tree: &Tree, id: i64, open: &HashSet<i64>, category: usize, ranker: &Ranker) -> Group {
    let task = tree.task(id);
    let mut view = tree.view(id);
    let placing = if tree.is_dated(id) {
        let (why, sub_task_id) = ranker.most_pressing(tree, id);
        Placing::Deadline(why, sub_task_id)
    } else {
        Placing::Undated(Placed {
            category,
            rank: view.rank,
            unranked_since: task.unranked_since.unwrap_or(task.created),
            unblocks: 0,
        })
    };
    view.why = Some(placing.why());
    let mut children: Vec<Group> = tree
        .children(Some(id))
        .iter()
        .filter(|child| open.contains(child))
        .map(|&child| group(tree, child, open, category, ranker))
        .collect();
    children.sort_by(in_list_order);
    let mut rows = vec![view];
    rows.extend(children.into_iter().flat_map(|(rows, _)| rows));
    (rows, placing)
}

/// The API representation of why a task with a deadline ranks where it does.
fn deadline_view(why: ranking::Why, sub_task_id: Option<i64>) -> api::Why {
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
        sub_task_id,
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
