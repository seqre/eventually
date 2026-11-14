//! A category's order as the list shows and changes it (C4, O1, O2, O4): the three sections,
//! what dropping a dragged task would do, and the moves a selected task offers without dragging.
//! The server keeps the order; this only reads the list and says which
//! `POST /api/v1/tasks/{id}/place` a gesture means.

use eventually_api::{Place, Section, Task};

/// A category's open tasks in their sections, in the order the server lists them.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Sections {
    pub(crate) deadline: Vec<Task>,
    /// Groups of tasks with the same rank: one task, or several tied ones.
    pub(crate) ordered: Vec<Vec<Task>>,
    pub(crate) unranked: Vec<Task>,
}

impl Sections {
    pub(crate) fn of(tasks: Vec<Task>) -> Self {
        let mut sections = Self::default();
        for task in tasks {
            match task.section {
                Some(Section::Deadline) => sections.deadline.push(task),
                Some(Section::Ordered) => match sections.ordered.last_mut() {
                    Some(group) if group[0].rank == task.rank => group.push(task),
                    _ => sections.ordered.push(vec![task]),
                },
                Some(Section::Unranked) | None => sections.unranked.push(task),
            }
        }
        sections
    }

    /// The IDs of the ordered tasks, group by group.
    pub(crate) fn groups(&self) -> Vec<Vec<i64>> {
        self.ordered
            .iter()
            .map(|group| group.iter().map(|task| task.id).collect())
            .collect()
    }

    pub(crate) fn task(&self, id: i64) -> Option<&Task> {
        self.deadline
            .iter()
            .chain(self.ordered.iter().flatten())
            .chain(&self.unranked)
            .find(|task| task.id == id)
    }

    /// The titles of these tasks.
    pub(crate) fn titles(&self, ids: &[i64]) -> Vec<String> {
        ids.iter()
            .filter_map(|&id| self.task(id).map(|task| task.title.clone()))
            .collect()
    }
}

/// What dropping the task in hand would do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Target {
    /// Just before this group of tasks.
    Before(Vec<i64>),
    /// Just after this group of tasks.
    After(Vec<i64>),
    /// Tied with this group of tasks.
    TieWith(Vec<i64>),
    /// Into an order with nothing else in it.
    First,
    /// Out of the order, at the end of Unranked.
    Unranked,
    /// Over the tasks with a deadline, which go by their date.
    Deadline,
    /// Where it already is, or nowhere.
    Stay,
}

impl Target {
    /// The place call that does it; `None` when dropping changes nothing.
    pub(crate) fn place(&self) -> Option<Place> {
        match self {
            Self::Before(group) => group.first().map(|&task_id| Place::Before { task_id }),
            Self::After(group) => group.last().map(|&task_id| Place::After { task_id }),
            Self::TieWith(group) => group.first().map(|&task_id| Place::TieWith { task_id }),
            Self::First => Some(Place::First),
            Self::Unranked => Some(Place::Unranked),
            Self::Deadline | Self::Stay => None,
        }
    }
}

/// The groups of the order without the task `id`, which is in hand.
pub(crate) fn without(groups: &[Vec<i64>], id: i64) -> Vec<Vec<i64>> {
    groups
        .iter()
        .map(|group| group.iter().copied().filter(|&other| other != id).collect())
        .filter(|group: &Vec<i64>| !group.is_empty())
        .collect()
}

/// What dropping onto the row of task `row` would do, `at` (0 to 1) of the way down it. The
/// row's top quarter is before its group and its bottom quarter after it; the rest ties them.
/// Inside a tied group only the group's outer edges are between, since tied tasks have no order
/// among themselves. `groups` leaves out the task in hand.
pub(crate) fn on_row(groups: &[Vec<i64>], row: i64, at: f64) -> Target {
    let Some(group) = groups.iter().find(|group| group.contains(&row)) else {
        return Target::Stay;
    };
    if at < 0.25 && group.first() == Some(&row) {
        Target::Before(group.clone())
    } else if at > 0.75 && group.last() == Some(&row) {
        Target::After(group.clone())
    } else {
        Target::TieWith(group.clone())
    }
}

/// What dropping between rows would do, such as under the section's head: before the first row
/// whose middle is below `y`, or after the last group. `middles` are the rows' IDs and the
/// heights of their middles, top to bottom; `groups` leaves out the task in hand.
pub(crate) fn between(groups: &[Vec<i64>], middles: &[(i64, f64)], y: f64) -> Target {
    let below = middles
        .iter()
        .find(|&&(_, middle)| middle > y)
        .and_then(|&(id, _)| groups.iter().find(|group| group.contains(&id)));
    match (below, groups.last()) {
        (Some(group), _) => Target::Before(group.clone()),
        (None, Some(last)) => Target::After(last.clone()),
        (None, None) => Target::First,
    }
}

/// How a selected task can be moved without dragging (WCAG 2.5.7), each move a single place
/// call; `None` where it would go nowhere.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Moves {
    /// A task in the order: up and down a place, tied with the one above, or back to Unranked.
    /// A tied task moving up or down leaves its tie, just before or after it.
    Ordered {
        up: Option<Place>,
        down: Option<Place>,
        tie_up: Option<Place>,
    },
    /// A task in Unranked: first or last in the order.
    Unranked { last: Place },
}

pub(crate) fn moves(groups: &[Vec<i64>], id: i64) -> Moves {
    let Some(index) = groups.iter().position(|group| group.contains(&id)) else {
        let last = groups
            .last()
            .and_then(|group| group.first())
            .map_or(Place::First, |&task_id| Place::After { task_id });
        return Moves::Unranked { last };
    };
    let tied_with = groups[index].iter().copied().find(|&other| other != id);
    let above = index.checked_sub(1).map(|above| groups[above][0]);
    let below = groups.get(index + 1).map(|group| group[0]);
    Moves::Ordered {
        up: tied_with.or(above).map(|task_id| Place::Before { task_id }),
        down: tied_with.or(below).map(|task_id| Place::After { task_id }),
        tie_up: above.map(|task_id| Place::TieWith { task_id }),
    }
}

/// Where a task is now, said after it moved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Spot {
    /// Tied with these tasks.
    Tied(Vec<i64>),
    /// First, ahead of this group if there is one.
    First(Option<Vec<i64>>),
    /// Right after this group.
    After(Vec<i64>),
    Unranked,
}

pub(crate) fn spot(groups: &[Vec<i64>], id: i64) -> Spot {
    let Some(index) = groups.iter().position(|group| group.contains(&id)) else {
        return Spot::Unranked;
    };
    let tied: Vec<i64> = groups[index]
        .iter()
        .copied()
        .filter(|&other| other != id)
        .collect();
    match index.checked_sub(1) {
        _ if !tied.is_empty() => Spot::Tied(tied),
        None => Spot::First(groups.get(1).cloned()),
        Some(above) => Spot::After(groups[above].clone()),
    }
}

#[cfg(test)]
mod tests {
    use eventually_api::TaskState;
    use jiff::Timestamp;

    use super::*;

    fn task(id: i64, section: Section, rank: Option<u32>) -> Task {
        Task {
            id,
            title: format!("task {id}"),
            description: None,
            category_id: 1,
            assignee_id: None,
            parent_id: None,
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
            section: Some(section),
            rank,
            why: None,
            pacing: None,
            recurrence: None,
            created: Timestamp::UNIX_EPOCH,
            closed: None,
        }
    }

    // 1, then 2 tied with 3, then 4
    const GROUPS: [&[i64]; 3] = [&[1], &[2, 3], &[4]];

    fn groups() -> Vec<Vec<i64>> {
        GROUPS.iter().map(|group| group.to_vec()).collect()
    }

    #[test]
    fn tasks_with_the_same_rank_are_one_group() {
        let sections = Sections::of(vec![
            task(9, Section::Deadline, None),
            task(1, Section::Ordered, Some(1)),
            task(2, Section::Ordered, Some(2)),
            task(3, Section::Ordered, Some(2)),
            task(4, Section::Ordered, Some(4)),
            task(5, Section::Unranked, None),
        ]);
        assert_eq!(sections.deadline.len(), 1);
        assert_eq!(sections.groups(), groups());
        assert_eq!(sections.unranked.len(), 1);
        assert_eq!(sections.titles(&[3, 5]), ["task 3", "task 5"]);
    }

    #[test]
    fn a_row_is_before_after_or_tied_by_where_it_is_dropped() {
        let groups = groups();
        assert_eq!(on_row(&groups, 4, 0.1), Target::Before(vec![4]));
        assert_eq!(on_row(&groups, 4, 0.5), Target::TieWith(vec![4]));
        assert_eq!(on_row(&groups, 4, 0.9), Target::After(vec![4]));
        // inside a tie only its outer edges are between
        assert_eq!(on_row(&groups, 2, 0.1), Target::Before(vec![2, 3]));
        assert_eq!(on_row(&groups, 2, 0.9), Target::TieWith(vec![2, 3]));
        assert_eq!(on_row(&groups, 3, 0.1), Target::TieWith(vec![2, 3]));
        assert_eq!(on_row(&groups, 3, 0.9), Target::After(vec![2, 3]));
        assert_eq!(
            Target::After(vec![2, 3]).place(),
            Some(Place::After { task_id: 3 })
        );
    }

    #[test]
    fn the_task_in_hand_leaves_its_group() {
        assert_eq!(without(&groups(), 1), [vec![2, 3], vec![4]]);
        assert_eq!(without(&groups(), 3), [vec![1], vec![2], vec![4]]);
    }

    #[test]
    fn between_rows_is_before_the_next_one_down() {
        let groups = groups();
        let middles = [(1, 10.0), (2, 30.0), (3, 50.0), (4, 70.0)];
        assert_eq!(between(&groups, &middles, 0.0), Target::Before(vec![1]));
        assert_eq!(between(&groups, &middles, 60.0), Target::Before(vec![4]));
        assert_eq!(between(&groups, &middles, 99.0), Target::After(vec![4]));
        assert_eq!(between(&[], &[], 0.0), Target::First);
    }

    #[test]
    fn moves_without_dragging() {
        let groups = groups();
        assert_eq!(
            moves(&groups, 1),
            Moves::Ordered {
                up: None,
                down: Some(Place::After { task_id: 2 }),
                tie_up: None,
            }
        );
        // a tied task leaves its tie, just before or after it
        assert_eq!(
            moves(&groups, 3),
            Moves::Ordered {
                up: Some(Place::Before { task_id: 2 }),
                down: Some(Place::After { task_id: 2 }),
                tie_up: Some(Place::TieWith { task_id: 1 }),
            }
        );
        assert_eq!(
            moves(&groups, 4),
            Moves::Ordered {
                up: Some(Place::Before { task_id: 2 }),
                down: None,
                tie_up: Some(Place::TieWith { task_id: 2 }),
            }
        );
        assert_eq!(
            moves(&groups, 9),
            Moves::Unranked {
                last: Place::After { task_id: 4 }
            }
        );
        assert_eq!(moves(&[], 9), Moves::Unranked { last: Place::First });
    }

    #[test]
    fn where_a_task_is_now() {
        let groups = groups();
        assert_eq!(spot(&groups, 1), Spot::First(Some(vec![2, 3])));
        assert_eq!(spot(&groups, 2), Spot::Tied(vec![3]));
        assert_eq!(spot(&groups, 4), Spot::After(vec![2, 3]));
        assert_eq!(spot(&groups, 9), Spot::Unranked);
        assert_eq!(spot(&[vec![1]], 1), Spot::First(None));
    }
}
