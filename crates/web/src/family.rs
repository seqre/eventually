//! Sub-tasks as a list shows them (T6, T7). The server sends each task followed by its sub-tasks
//! that are in the same list; this tells which tasks lead the list and which follow which, and
//! keeps which parents the user folded away.

use std::collections::{HashMap, HashSet};

use eventually_api::Task;
use jiff::civil::Date;

/// A list's tasks: the ones it ranks, and under each the sub-tasks that follow it.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Family {
    /// The tasks whose parent isn't in the list, in the list's order.
    pub(crate) roots: Vec<Task>,
    /// The sub-tasks that follow each task in the list, in the list's order.
    children: HashMap<i64, Vec<Task>>,
}

impl Family {
    pub(crate) fn of(tasks: Vec<Task>) -> Self {
        let ids: HashSet<i64> = tasks.iter().map(|task| task.id).collect();
        let mut family = Self::default();
        for task in tasks {
            match task.parent_id.filter(|parent| ids.contains(parent)) {
                Some(parent) => family.children.entry(parent).or_default().push(task),
                None => family.roots.push(task),
            }
        }
        family
    }

    /// The sub-tasks of `id` that are in the list.
    pub(crate) fn children(&self, id: i64) -> &[Task] {
        self.children.get(&id).map_or(&[], Vec::as_slice)
    }

    /// Every task in the list.
    pub(crate) fn all(&self) -> impl Iterator<Item = &Task> {
        self.roots.iter().chain(self.children.values().flatten())
    }

    /// The soonest of the own dates (`effective_due`) of `task` and the sub-tasks that follow it.
    pub(crate) fn soonest_due(&self, task: &Task) -> Option<Date> {
        self.children(task.id)
            .iter()
            .filter_map(|child| self.soonest_due(child))
            .chain(task.effective_due)
            .min()
    }

    /// The task with `id`, anywhere in the list.
    pub(crate) fn task(&self, id: i64) -> Option<&Task> {
        self.all().find(|task| task.id == id)
    }

    /// The row that shows `id`: its own, or that of the outermost parent with `folded` sub-tasks
    /// above it. `None` for a task that isn't in the list.
    pub(crate) fn shown(&self, id: i64, folded: &HashSet<i64>) -> Option<i64> {
        let mut row = self.task(id)?;
        let mut above = row;
        while let Some(parent) = above.parent_id.and_then(|parent| self.task(parent)) {
            if folded.contains(&parent.id) {
                row = parent;
            }
            above = parent;
        }
        Some(row.id)
    }
}

/// How deep each task of a list is under the tasks the list ranks: 0 for those, 1 for their
/// sub-tasks in the list, and so on. A sub-task whose parent isn't in the list is ranked itself.
pub(crate) fn depths(tasks: &[Task]) -> HashMap<i64, usize> {
    let parents: HashMap<i64, Option<i64>> =
        tasks.iter().map(|task| (task.id, task.parent_id)).collect();
    tasks
        .iter()
        .map(|task| {
            let mut depth = 0;
            let mut parent = task.parent_id;
            while let Some(id) = parent.filter(|id| parents.contains_key(id)) {
                depth += 1;
                parent = parents[&id];
            }
            (task.id, depth)
        })
        .collect()
}

/// The task each task of a list is under at the top of the list: itself for the tasks the list
/// ranks.
pub(crate) fn roots(tasks: &[Task]) -> HashMap<i64, i64> {
    let parents: HashMap<i64, Option<i64>> =
        tasks.iter().map(|task| (task.id, task.parent_id)).collect();
    tasks
        .iter()
        .map(|task| {
            let mut root = task.id;
            while let Some(id) = parents[&root].filter(|id| parents.contains_key(id)) {
                root = id;
            }
            (task.id, root)
        })
        .collect()
}

/// Where the browser keeps the parents whose sub-tasks are folded away.
const FOLDED_KEY: &str = "eventually.folded";

/// The parents the user folded, as this browser remembers them.
pub(crate) fn folded() -> HashSet<i64> {
    storage()
        .and_then(|storage| storage.get_item(FOLDED_KEY).ok().flatten())
        .and_then(|value| serde_json::from_str(&value).ok())
        .unwrap_or_default()
}

/// Remembers the folded parents in this browser; nothing happens where storage isn't allowed.
pub(crate) fn remember_folded(folded: &HashSet<i64>) {
    if let (Some(storage), Ok(value)) = (storage(), serde_json::to_string(folded)) {
        let _ = storage.set_item(FOLDED_KEY, &value);
    }
}

fn storage() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok().flatten()
}

#[cfg(test)]
mod tests {
    use eventually_api::{Section, TaskState};
    use jiff::Timestamp;

    use super::*;

    fn task(id: i64, parent_id: Option<i64>) -> Task {
        Task {
            id,
            title: format!("task {id}"),
            description: None,
            category_id: 1,
            assignee_id: None,
            parent_id,
            deadline: None,
            due: None,
            effective_due: None,
            start_date: None,
            effort: None,
            remaining_effort: None,
            own_effort: None,
            time_spent: 0.0,
            sub_tasks: 0,
            open_sub_tasks: 0,
            state: TaskState::Open,
            section: Some(Section::Unranked),
            rank: None,
            why: None,
            pacing: None,
            recurrence: None,
            created: Timestamp::UNIX_EPOCH,
            closed: None,
        }
    }

    #[test]
    fn sub_tasks_follow_their_parent_when_it_is_in_the_list() {
        // 4 is a sub-task of 9, which the list left out, so 4 leads the list on its own
        let family = Family::of(vec![
            task(1, None),
            task(2, Some(1)),
            task(3, Some(2)),
            task(4, Some(9)),
        ]);
        let ids = |tasks: &[Task]| tasks.iter().map(|task| task.id).collect::<Vec<_>>();
        assert_eq!(ids(&family.roots), [1, 4]);
        assert_eq!(ids(family.children(1)), [2]);
        assert_eq!(ids(family.children(2)), [3]);
        assert!(family.children(3).is_empty());
        assert_eq!(family.task(3).map(|task| task.id), Some(3));
    }

    #[test]
    fn a_task_folded_away_shows_in_its_outermost_folded_parent() {
        let family = Family::of(vec![task(1, None), task(2, Some(1)), task(3, Some(2))]);
        let shown = |id, folded: &[i64]| family.shown(id, &folded.iter().copied().collect());
        assert_eq!(shown(3, &[]), Some(3));
        assert_eq!(shown(3, &[2]), Some(2));
        assert_eq!(shown(3, &[1, 2]), Some(1));
        assert_eq!(shown(2, &[2]), Some(2));
        assert_eq!(shown(9, &[]), None);
    }

    #[test]
    fn depths_and_roots_count_only_parents_in_the_list() {
        let tasks = [
            task(1, None),
            task(2, Some(1)),
            task(3, Some(2)),
            task(4, Some(9)),
        ];
        let depths = depths(&tasks);
        assert_eq!([1, 2, 3, 4].map(|id| depths[&id]), [0, 1, 2, 0]);
        let roots = roots(&tasks);
        assert_eq!([1, 2, 3, 4].map(|id| roots[&id]), [1, 1, 1, 4]);
    }
}
