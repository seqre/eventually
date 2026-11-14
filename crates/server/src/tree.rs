//! A category's tasks as trees of sub-tasks (T6, T7): each task's effort and time spent rolled
//! up from its sub-tasks, the section it is in and its rank among its siblings (C4, O1), and its
//! API representation built from them.

use std::collections::{HashMap, HashSet};

use cot::db::{Auto, DatabaseBackend, ForeignKey, query};
use eventually_api as api;
use eventually_core::deadline::Deadline;
use eventually_core::effort::{Effort, SubTask, hours_from_minutes};
use eventually_core::order::Order;
use jiff::Timestamp;
use jiff::civil::Date;

use crate::access::foreign_key_id;
use crate::api::tasks::{deadline, deadline_view, effort};
use crate::models::{Category, CheckIn, Task};
use crate::queries::CheckIns;
use crate::recurrence;

/// The tasks of one category, with what is needed to tell their effort, time spent, section
/// and rank.
#[derive(Debug)]
pub(crate) struct Tree {
    tasks: HashMap<i64, Task>,
    /// The IDs of each task's sub-tasks, and of the top-level tasks under `None`, oldest first.
    children: HashMap<Option<i64>, Vec<i64>>,
    /// The check-ins on each task itself, without its sub-tasks'; a task that isn't here has
    /// none.
    check_ins: HashMap<i64, CheckIns>,
    /// The tasks whose check-ins are known, with their sub-tasks; `None` when they are known for
    /// all of them.
    timed: Option<HashSet<i64>>,
    /// The occurrence that followed each closed occurrence of a recurring task (T13).
    next_occurrences: HashMap<i64, i64>,
}

impl Tree {
    /// The tree of these tasks of one category, with the check-ins on each of them (T5): the
    /// tasks without any can be left out.
    pub(crate) fn new(tasks: Vec<Task>, check_ins: HashMap<i64, CheckIns>) -> Self {
        let mut children: HashMap<Option<i64>, Vec<i64>> = HashMap::new();
        let tasks: HashMap<i64, Task> = tasks
            .into_iter()
            .map(|task| (task.id.expect("stored tasks have an ID"), task))
            .collect();
        for (&id, task) in &tasks {
            children
                .entry(task.parent.as_ref().map(foreign_key_id))
                .or_default()
                .push(id);
        }
        for siblings in children.values_mut() {
            siblings.sort_unstable();
        }
        let next_occurrences = tasks
            .iter()
            .filter_map(|(&id, task)| Some((foreign_key_id(task.previous.as_ref()?), id)))
            .collect();
        Self {
            tasks,
            children,
            check_ins,
            timed: None,
            next_occurrences,
        }
    }

    /// The tree of a task's category, with the time spent known for the task and its
    /// sub-tasks, as a change to the task needs it.
    pub(crate) async fn around<DB: DatabaseBackend>(mut db: DB, task: &Task) -> cot::Result<Self> {
        let category = task.category.clone();
        let tasks = query!(Task, $category == category).all(&mut db).await?;
        let mut tree = Self::new(tasks, HashMap::new());
        let id = task.id.expect("stored tasks have an ID");
        let subtree = tree.subtree(id);
        for &task_id in &subtree {
            let key = ForeignKey::<Task>::PrimaryKey(Auto::fixed(task_id));
            let check_ins = query!(CheckIn, $task == key).all(&mut db).await?;
            if let Some(last) = check_ins.iter().map(|check_in| check_in.at).max() {
                let minutes = check_ins
                    .iter()
                    .filter_map(|check_in| check_in.minutes)
                    .sum();
                tree.check_ins.insert(task_id, CheckIns { minutes, last });
            }
        }
        tree.timed = Some(subtree.into_iter().collect());
        Ok(tree)
    }

    /// The tree of a category, with no check-ins loaded: for telling sections and ranks only.
    pub(crate) async fn of_category<DB: DatabaseBackend>(
        db: DB,
        category: &ForeignKey<Category>,
    ) -> cot::Result<Self> {
        let category = category.clone();
        let tasks = query!(Task, $category == category).all(db).await?;
        let mut tree = Self::new(tasks, HashMap::new());
        tree.timed = Some(HashSet::new());
        Ok(tree)
    }

    /// The task with this ID.
    ///
    /// # Panics
    ///
    /// Panics if the task isn't in the tree.
    pub(crate) fn task(&self, id: i64) -> &Task {
        &self.tasks[&id]
    }

    /// The IDs of every task in the tree.
    pub(crate) fn ids(&self) -> impl Iterator<Item = i64> + '_ {
        self.tasks.keys().copied()
    }

    /// The IDs of the task's sub-tasks, oldest first, or of the top-level tasks for `None`.
    pub(crate) fn children(&self, parent: Option<i64>) -> &[i64] {
        self.children.get(&parent).map_or(&[], Vec::as_slice)
    }

    /// The IDs of the task and all its sub-tasks at any depth, each before its own sub-tasks.
    pub(crate) fn subtree(&self, id: i64) -> Vec<i64> {
        let mut ids = vec![id];
        let mut next = 0;
        while let Some(&id) = ids.get(next) {
            ids.extend_from_slice(self.children(Some(id)));
            next += 1;
        }
        ids
    }

    /// Whether the task is still open (K1).
    pub(crate) fn is_open(&self, id: i64) -> bool {
        is_open(self.task(id))
    }

    /// The first day the task can be worked on, if it has to wait: its own start date or that of
    /// a task above it, whichever is latest, since a sub-task waits with its parent (T8).
    pub(crate) fn start_date(&self, id: i64) -> Option<Date> {
        let mut start = None;
        let mut task = Some(self.task(id));
        while let Some(current) = task {
            start = start.max(current.start_date);
            task = current
                .parent
                .as_ref()
                .and_then(|parent| self.tasks.get(&foreign_key_id(parent)));
        }
        start
    }

    /// Whether the start date of the task, and of every task above it, has come by `today` (T8).
    pub(crate) fn has_started(&self, id: i64, today: Date) -> bool {
        self.start_date(id).is_none_or(|start| start <= today)
    }

    /// Whether the task recurs, or is a sub-task of one that does (T12): what the safety
    /// margin's and pacing's limits for recurring tasks apply to (M6, F6).
    pub(crate) fn is_recurring(&self, id: i64) -> bool {
        let mut task = Some(self.task(id));
        while let Some(current) = task {
            if current.recurrence.is_some() {
                return true;
            }
            task = current
                .parent
                .as_ref()
                .and_then(|parent| self.tasks.get(&foreign_key_id(parent)));
        }
        false
    }

    /// The task's effort, rolled up from its sub-tasks if it has any (T6).
    pub(crate) fn effort(&self, id: i64) -> Effort {
        let own = effort(self.task(id));
        let children = self.children(Some(id));
        if children.is_empty() {
            return own;
        }
        Effort::rolled_up(
            own,
            children.iter().map(|&child| {
                let task = self.task(child);
                SubTask {
                    effort: self.effort(child),
                    open: is_open(task),
                    rejected: task.rejected.is_some(),
                }
            }),
        )
    }

    /// The time spent on the task and its sub-tasks, in minutes (T5).
    ///
    /// # Panics
    ///
    /// Panics if the time spent on the task wasn't loaded.
    pub(crate) fn time_spent(&self, id: i64) -> i64 {
        assert!(
            self.timed.as_ref().is_none_or(|timed| timed.contains(&id)),
            "the time spent on task {id} wasn't loaded"
        );
        self.check_ins
            .get(&id)
            .map_or(0, |check_ins| check_ins.minutes)
            + self
                .children(Some(id))
                .iter()
                .map(|&child| self.time_spent(child))
                .sum::<i64>()
    }

    /// When the task last moved (F5): its latest check-in or one of its sub-tasks', or when it
    /// was created if that was later.
    ///
    /// # Panics
    ///
    /// Panics if the check-ins on the task weren't loaded.
    pub(crate) fn last_moved(&self, id: i64) -> Timestamp {
        assert!(
            self.timed.as_ref().is_none_or(|timed| timed.contains(&id)),
            "the check-ins on task {id} weren't loaded"
        );
        self.subtree(id)
            .into_iter()
            .filter_map(|id| self.check_ins.get(&id).map(|check_ins| check_ins.last))
            .fold(self.task(id).created, Timestamp::max)
    }

    /// Whether the task is open and ranked by a deadline: its own, or an open sub-task's at any
    /// depth (P3).
    pub(crate) fn is_dated(&self, id: i64) -> bool {
        self.is_open(id)
            && (self.task(id).deadline.is_some()
                || self
                    .children(Some(id))
                    .iter()
                    .any(|&child| self.is_dated(child)))
    }

    /// The order of the sub-tasks of `parent`, or of the category's top-level tasks for `None`
    /// (O1): the keys of the open ones without a deadline that have been placed.
    pub(crate) fn order(&self, parent: Option<i64>) -> Order {
        self.order_of(parent, None)
    }

    /// [`Self::order`] without the task `left_out`, as the order it is placed into.
    pub(crate) fn order_without(&self, parent: Option<i64>, left_out: i64) -> Order {
        self.order_of(parent, Some(left_out))
    }

    fn order_of(&self, parent: Option<i64>, left_out: Option<i64>) -> Order {
        Order::new(
            self.children(parent)
                .iter()
                .filter(|&&id| Some(id) != left_out && self.is_open(id) && !self.is_dated(id))
                .filter_map(|&id| self.task(id).position.clone()),
        )
    }

    /// The deadlines a task is ranked by: its own and those of its open sub-tasks that are
    /// ranked by one, at any depth, each with the ID of the task it is on.
    pub(crate) fn deadlines(&self, id: i64) -> Vec<(i64, Deadline)> {
        let mut deadlines: Vec<(i64, Deadline)> = deadline(self.task(id))
            .filter(|_| self.is_open(id))
            .map(|deadline| (id, deadline))
            .into_iter()
            .collect();
        for &child in self.children(Some(id)) {
            if self.is_dated(child) {
                deadlines.extend(self.deadlines(child));
            }
        }
        deadlines
    }

    /// The API representation of the task.
    ///
    /// # Panics
    ///
    /// Panics if the task isn't in the tree or the time spent on it wasn't loaded.
    pub(crate) fn view(&self, id: i64) -> api::Task {
        let task = self.task(id);
        let state = match (task.completed, task.rejected) {
            (Some(_), _) => api::TaskState::Completed,
            (None, Some(_)) if task.skipped => api::TaskState::Skipped,
            (None, Some(_)) => api::TaskState::Rejected,
            (None, None) => api::TaskState::Open,
        };
        let parent_id = task.parent.as_ref().map(foreign_key_id);
        let (section, rank) = match (state, &task.position) {
            (api::TaskState::Open, _) if self.is_dated(id) => (Some(api::Section::Deadline), None),
            (api::TaskState::Open, Some(key)) => (
                Some(api::Section::Ordered),
                Some(self.order(parent_id).rank(key)),
            ),
            (api::TaskState::Open, None) => (Some(api::Section::Unranked), None),
            _ => (None, None),
        };
        let deadline = deadline(task);
        let effort = self.effort(id);
        let children = self.children(Some(id));
        let count = |ids: &mut dyn Iterator<Item = &i64>| {
            u32::try_from(ids.count()).expect("far fewer than 2^32 sub-tasks")
        };
        api::Task {
            id,
            title: task.title.clone(),
            description: (!task.description.is_empty()).then(|| task.description.clone()),
            category_id: foreign_key_id(&task.category),
            assignee_id: task.assignee.as_ref().map(foreign_key_id),
            parent_id,
            deadline: deadline.map(deadline_view),
            due: deadline.map(Deadline::due),
            effective_due: None,
            start_date: task.start_date,
            effort: effort.estimate().map(hours_from_minutes),
            remaining_effort: effort.remaining().map(hours_from_minutes),
            own_effort: task.effort.map(hours_from_minutes),
            time_spent: hours_from_minutes(self.time_spent(id)),
            sub_tasks: count(&mut children.iter()),
            open_sub_tasks: count(&mut children.iter().filter(|&&child| self.is_open(child))),
            state,
            section,
            rank,
            why: None,
            pacing: None,
            recurrence: recurrence::schedule(task).map(|schedule| api::Recurrence {
                schedule: recurrence::view(schedule),
                keep_assignee: task.keep_assignee,
                occurrence: task.occurrence.expect("recurring tasks have an occurrence"),
                next: None,
                previous_id: task.previous.as_ref().map(foreign_key_id),
                next_id: self.next_occurrences.get(&id).copied(),
            }),
            created: task.created,
            closed: task.completed.or(task.rejected),
        }
    }
}

/// Whether a task is still open (K1).
pub(crate) fn is_open(task: &Task) -> bool {
    task.completed.is_none() && task.rejected.is_none()
}
