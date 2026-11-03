//! What a reader's own view of tasks is computed with (P10, M7): their today, their free time,
//! the server's ranking weights, their safety margin, their pacing limits and the plan of their
//! tasks. Rankings, effective deadlines and pacing are computed when a task is read, for the user
//! reading it, and never stored on the task (ground rules in docs/MILESTONES.md).

use std::collections::{HashMap, HashSet};

use cot::auth::db::DatabaseUser;
use cot::db::{Auto, DatabaseBackend, ForeignKey, query};
use eventually_api as api;
use eventually_core::Clock;
use eventually_core::deadline::Deadline;
use eventually_core::effort::hours_from_minutes;
use eventually_core::free_time::{FreeTime, days_between};
use eventually_core::margin::{self, Margin, Range};
use eventually_core::pacing::{self, Limits, Pacing, Plan, Planned, Status};
use eventually_core::ranking::{self, Capacity, DeadlineTask, Weights};
use jiff::Timestamp;
use jiff::civil::Date;
use jiff::tz::TimeZone;

use crate::access::{Sharing, foreign_key_id};
use crate::accounts;
use crate::api::categories;
use crate::api::lists::Whose;
use crate::api::tasks::deadline;
use crate::models::{Category, CheckIn, MarginCategory, MarginRange, Profile};
use crate::ranking::{free_time, weights};
use crate::recurrence;
use crate::tree::Tree;

/// A user's safety margin settings (M2, M5, M6).
#[derive(Debug, Clone, Default)]
pub(crate) struct MarginSettings {
    /// The margin table.
    pub(crate) margin: Margin,
    /// Whether it applies to soft deadlines too.
    pub(crate) soft_deadlines: bool,
    /// Whether it applies to recurring tasks too.
    pub(crate) recurring: bool,
    /// The categories it is turned off or back on for, with whether it applies there.
    pub(crate) categories: Vec<(i64, bool)>,
}

/// Loads a user's safety margin settings, with the switches for soft deadlines and recurring
/// tasks from their profile.
pub(crate) async fn margin_settings<DB: DatabaseBackend>(
    mut db: DB,
    user_id: i64,
    profile: &Profile,
) -> cot::Result<MarginSettings> {
    let user = ForeignKey::<DatabaseUser>::PrimaryKey(Auto::fixed(user_id));
    let ranges = query!(MarginRange, $user == user)
        .all(&mut db)
        .await?
        .into_iter()
        .map(|stored| Range {
            from: stored.from_minutes,
            percent: u32::try_from(stored.percent).unwrap_or(0),
        })
        .collect();
    let user = ForeignKey::<DatabaseUser>::PrimaryKey(Auto::fixed(user_id));
    let mut switches: Vec<(i64, bool)> = query!(MarginCategory, $user == user)
        .all(&mut db)
        .await?
        .into_iter()
        .map(|stored| (foreign_key_id(&stored.category), stored.applies))
        .collect();
    switches.sort_unstable();
    Ok(MarginSettings {
        margin: Margin::new(ranges).map_err(cot::Error::internal)?,
        soft_deadlines: profile.margin_soft_deadlines,
        recurring: profile.margin_recurring,
        categories: switches,
    })
}

/// The check-ins the user `user_id` logged (F10).
pub(crate) async fn check_ins_of<DB: DatabaseBackend>(
    mut db: DB,
    user_id: i64,
) -> cot::Result<Vec<CheckIn>> {
    let user = Some(ForeignKey::<DatabaseUser>::PrimaryKey(Auto::fixed(user_id)));
    Ok(query!(CheckIn, $user == user).all(&mut db).await?)
}

/// What a reader's view of tasks is computed with.
#[derive(Debug)]
pub(crate) struct Viewer {
    today: Date,
    time_zone: TimeZone,
    /// The reader's free time: deadline pressure in their private categories is measured against
    /// it (P3), and their margin and pacing count through it (M2, F4).
    free_time: Option<FreeTime>,
    /// What is left of it now that the time the reader logged today is used up, which the plan
    /// and pacing count with (F10).
    free_time_left: Option<FreeTime>,
    /// The shared categories the reader sees, where deadline pressure compares the remaining
    /// effort with the calendar days left instead (P3).
    shared: HashSet<i64>,
    weights: Weights,
    margin: Margin,
    margin_soft_deadlines: bool,
    margin_recurring: bool,
    /// Whether the margin applies in each of the reader's categories (M4, M5).
    margin_in: HashMap<i64, bool>,
    limits: Limits,
    /// The plan of the reader's own tasks, which each task's pacing counts with (F4, F8, F9).
    plan: Plan<i64>,
}

impl Viewer {
    /// Loads what the views of the user `user_id` are computed with.
    pub(crate) async fn load<DB: DatabaseBackend>(
        mut db: DB,
        user_id: i64,
        clock: &dyn Clock,
    ) -> cot::Result<Self> {
        let (_, profile) = accounts::get(&mut db, user_id).await?;
        let settings = margin_settings(&mut db, user_id, &profile).await?;
        let (sharing, categories) = categories::visible(&mut db, user_id).await?;
        let shared = categories
            .iter()
            .map(|category| category.id.expect("stored categories have an ID"))
            .filter(|&id| sharing.is_shared(id))
            .collect();
        let parents: HashMap<i64, Option<i64>> = categories
            .iter()
            .map(|category| {
                let id = category.id.expect("stored categories have an ID");
                (id, category.parent.as_ref().map(foreign_key_id))
            })
            .collect();
        let switches: HashMap<i64, bool> = settings.categories.iter().copied().collect();
        let margin_in = parents
            .keys()
            .map(|&id| {
                let applies = margin::applies_in(
                    id,
                    |id| parents.get(&id).copied().flatten(),
                    |id| switches.get(&id).copied(),
                );
                (id, applies)
            })
            .collect();
        let today = accounts::today(&profile, clock);
        let time_zone = accounts::time_zone_of(&profile);
        let free_time = free_time(&mut db, user_id).await?;
        let logged_today = check_ins_of(&mut db, user_id)
            .await?
            .iter()
            .filter(|check_in| check_in.at.to_zoned(time_zone.clone()).date() == today)
            .filter_map(|check_in| check_in.minutes)
            .sum();
        let mut viewer = Self {
            today,
            time_zone,
            free_time_left: free_time
                .as_ref()
                .map(|free_time| free_time.with_used(today, logged_today)),
            free_time,
            shared,
            weights: weights(&mut db).await?,
            margin: settings.margin,
            margin_soft_deadlines: settings.soft_deadlines,
            margin_recurring: settings.recurring,
            margin_in,
            limits: accounts::pacing_limits(&profile),
            plan: Plan::new(Vec::new(), today, None, 0),
        };
        let mut trees = Vec::with_capacity(categories.len());
        for category in &categories {
            let id = category.id.expect("stored categories have an ID");
            let key = ForeignKey::<Category>::PrimaryKey(Auto::fixed(id));
            trees.push(Tree::of_category(&mut db, &key).await?);
        }
        viewer.plan = viewer.plan_of(&trees, &sharing, user_id);
        Ok(viewer)
    }

    /// The plan of the tasks of `user_id` with a deadline and an estimate, the most pressing of
    /// equal deadlines first, as they come in Next up.
    fn plan_of(&self, trees: &[Tree], sharing: &Sharing, user_id: i64) -> Plan<i64> {
        let mut tasks = Vec::new();
        for tree in trees {
            for id in tree
                .ids()
                .filter(|&id| tree.is_open(id) && Whose::Mine.holds(sharing, user_id, tree, id))
            {
                let (Some(own), Some(due), Some(remaining)) = (
                    deadline(tree.task(id)),
                    self.effective_due_of(tree, id),
                    own_share(tree, id),
                ) else {
                    continue;
                };
                let why = self.deadline(tree, id, own);
                let task = Planned {
                    id,
                    remaining,
                    start: tree.start_date(id),
                    due,
                };
                tasks.push((why, task));
            }
        }
        tasks.sort_by(|(a, a_task), (b, b_task)| a.cmp_rank(b).then(a_task.id.cmp(&b_task.id)));
        Plan::new(
            tasks.into_iter().map(|(_, task)| task).collect(),
            self.today,
            self.free_time_left.clone(),
            self.limits.min_part,
        )
    }

    /// The plan of the reader's own tasks.
    pub(crate) fn plan(&self) -> &Plan<i64> {
        &self.plan
    }

    /// The reader's today (S8).
    pub(crate) fn today(&self) -> Date {
        self.today
    }

    /// The reader's free time; `None` while they haven't set it.
    pub(crate) fn free_time(&self) -> Option<&FreeTime> {
        self.free_time.as_ref()
    }

    /// The reader's free time without what they logged today (F10).
    pub(crate) fn free_time_left(&self) -> Option<&FreeTime> {
        self.free_time_left.as_ref()
    }

    /// The day `at` falls on for the reader (S8).
    pub(crate) fn date_of(&self, at: Timestamp) -> Date {
        at.to_zoned(self.time_zone.clone()).date()
    }

    /// The reader's limits for pacing nudges.
    pub(crate) fn limits(&self) -> Limits {
        self.limits
    }

    /// The day that counts as the deadline for the reader of a task in `category_id` with this
    /// deadline and remaining effort in minutes (M2, M4–M7): the due date moved earlier by their
    /// margin where it applies. Without free time to count it through, or an estimate to take a
    /// share of, there is no margin.
    pub(crate) fn effective_due(
        &self,
        category_id: i64,
        deadline: Deadline,
        remaining: Option<i64>,
        recurring: bool,
    ) -> Date {
        let due = deadline.due();
        let applies = !self.margin.is_empty()
            && (self.margin_soft_deadlines || matches!(deadline, Deadline::Hard(_)))
            && (self.margin_recurring || !recurring)
            && self.margin_in.get(&category_id).copied().unwrap_or(true);
        match (applies, remaining, &self.free_time) {
            (true, Some(remaining), Some(free_time)) => self
                .margin
                .effective_due(remaining, due, self.today, free_time),
            _ => due,
        }
    }

    /// Why a task of the tree ranks where it does by the deadline of the task `id`, its own or
    /// one of its sub-tasks', counting with the effective deadline (P1–P3, M7). In a shared
    /// category, the pressure ignores the reader's free time (P3).
    fn deadline(&self, tree: &Tree, id: i64, deadline: Deadline) -> ranking::Why {
        let task = tree.task(id);
        let capacity = match &self.free_time {
            Some(free_time) if !self.shared.contains(&foreign_key_id(&task.category)) => {
                Capacity::FreeTime(free_time)
            }
            _ => Capacity::Calendar,
        };
        let remaining = tree.effort(id).remaining();
        let task = DeadlineTask {
            due: self.effective_due(
                foreign_key_id(&task.category),
                deadline,
                remaining,
                tree.is_recurring(id),
            ),
            hard: matches!(deadline, Deadline::Hard(_)),
            start: tree.start_date(id),
            remaining,
            // dependencies aren't scheduled yet (docs/MILESTONES.md)
            unblocks: 0,
        };
        ranking::Why::of(task, self.today, capacity, self.weights)
    }

    /// Why a task ranked by a deadline ranks where it does: by its own deadline or an open
    /// sub-task's, whichever ranks it higher (T6), with the ID of that sub-task.
    pub(crate) fn most_pressing(&self, tree: &Tree, id: i64) -> (ranking::Why, Option<i64>) {
        tree.deadlines(id)
            .into_iter()
            .map(|(task_id, deadline)| {
                let why = self.deadline(tree, task_id, deadline);
                (why, (task_id != id).then_some(task_id))
            })
            // the task's own deadline comes first, so it wins a tie
            .min_by(|(a, _), (b, _)| a.cmp_rank(b))
            .expect("a task ranked by a deadline has one")
    }

    /// The effective deadline of the task `id` of the tree, if it has a deadline of its own.
    pub(crate) fn effective_due_of(&self, tree: &Tree, id: i64) -> Option<Date> {
        let task = tree.task(id);
        let deadline = deadline(task)?;
        if !tree.is_open(id) {
            return Some(deadline.due());
        }
        let category_id = foreign_key_id(&task.category);
        Some(self.effective_due(
            category_id,
            deadline,
            tree.effort(id).remaining(),
            tree.is_recurring(id),
        ))
    }

    /// How the task `id` of the tree is paced for the reader (F4, F5): for an open task with a
    /// deadline of its own and an estimate. A recurring task is paced only when its estimate is
    /// at or above the reader's limit for recurring tasks (F6).
    pub(crate) fn pacing(&self, tree: &Tree, id: i64) -> Option<api::Pacing> {
        if !tree.is_open(id) {
            return None;
        }
        if tree.is_recurring(id)
            && tree
                .effort(id)
                .estimate()
                .is_none_or(|estimate| estimate < self.limits.recurring_effort)
        {
            return None;
        }
        let due = self.effective_due_of(tree, id)?;
        let remaining = tree.effort(id).remaining()?;
        let task = Planned {
            id,
            remaining,
            start: tree.start_date(id),
            due,
        };
        let subtree: HashSet<i64> = tree.subtree(id).into_iter().collect();
        let pacing = self
            .plan
            .pacing(&task, self.limits, |other| subtree.contains(&other));
        let moved = tree.last_moved(id).to_zoned(self.time_zone.clone()).date();
        let idle_days = days_between(moved, self.today).map_or(0, |days| days - 1);
        let stalled = tree.has_started(id, self.today)
            && pacing::is_stalled(remaining, idle_days, self.limits);
        Some(pacing_view(&pacing, idle_days, stalled))
    }

    /// The API representation of the task `id` of the tree, as the reader sees it: with its
    /// effective deadline, pacing (M8, F4), and the day its next occurrence would land on if it
    /// recurs and were closed today (T14).
    pub(crate) fn view(&self, tree: &Tree, id: i64) -> api::Task {
        let mut view = tree.view(id);
        view.effective_due = self.effective_due_of(tree, id);
        view.pacing = self.pacing(tree, id);
        if let Some(recurrence) = &mut view.recurrence
            && tree.is_open(id)
        {
            let schedule = recurrence::schedule(tree.task(id)).expect("the task recurs");
            recurrence.next = Some(schedule.next(recurrence.occurrence, self.today));
        }
        view
    }
}

/// The remaining minutes the task `id` adds to all tasks together, by its own deadline: its
/// remaining effort without that of its open sub-tasks with deadlines of their own, which count
/// by theirs. `None` for an unestimated task.
pub(crate) fn own_share(tree: &Tree, id: i64) -> Option<i64> {
    fn dated_below(tree: &Tree, id: i64, out: &mut Vec<i64>) {
        for &child in tree.children(Some(id)) {
            if !tree.is_open(child) {
                continue;
            }
            if deadline(tree.task(child)).is_some() {
                out.push(child);
            } else {
                dated_below(tree, child, out);
            }
        }
    }

    let remaining = tree.effort(id).remaining()?;
    let mut below = Vec::new();
    dated_below(tree, id, &mut below);
    let counted: i64 = below
        .into_iter()
        .filter_map(|child| tree.effort(child).remaining())
        .sum();
    Some((remaining - counted).max(0))
}

/// The API representation of how a task is paced.
fn pacing_view(pacing: &Pacing, idle_days: i64, stalled: bool) -> api::Pacing {
    let days = |days: i64| u32::try_from(days.max(0)).unwrap_or(u32::MAX);
    api::Pacing {
        remaining: hours_from_minutes(pacing.remaining),
        days_left: days(pacing.days_left),
        work_days: days(pacing.work_days),
        needed_per_day: pacing.needed_per_day() / 60.0,
        free: pacing.free.map(hours_from_minutes),
        free_taken: pacing.taken.map(hours_from_minutes),
        free_days: days(pacing.free_days),
        free_per_day: pacing.free_per_day().map(|minutes| minutes / 60.0),
        status: pacing.status.map(status_view),
        idle_days: days(idle_days),
        stalled,
    }
}

/// The API representation of a pacing status.
pub(crate) fn status_view(status: Status) -> api::PacingStatus {
    match status {
        Status::OnTrack => api::PacingStatus::OnTrack,
        Status::Tight => api::PacingStatus::Tight,
        Status::Over => api::PacingStatus::Over,
    }
}
