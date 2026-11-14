//! The lists across categories as the page shows them (P6–P8, P12, P13): the place of each task,
//! the tasks around one with a deadline, and the "I have" filter. The server ranks; this only
//! reads the order and the explanation it sent.

use std::collections::HashMap;

use eventually_api::{Task, Why};

/// A task's place in a ranked list, as its rank column shows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Place {
    /// 1 for the first; tied tasks share the number of the first of them.
    pub(crate) number: usize,
    /// Tied with the task before or after it: tasks of one category at the same place in its
    /// order, shown as "3=".
    pub(crate) tied: bool,
}

/// The places of the tasks in a list, in the order the server sent them. Tasks in Unranked have
/// no number unless `number_unranked`, but still count.
pub(crate) fn places(tasks: &[Task], number_unranked: bool) -> HashMap<i64, Place> {
    let tie_key = |task: &Task| match task.why {
        Some(Why::Ordered { rank, .. }) => Some((task.category_id, rank)),
        _ => None,
    };
    let mut places = HashMap::with_capacity(tasks.len());
    let mut first_of_tie = 0;
    for (index, task) in tasks.iter().enumerate() {
        let key = tie_key(task);
        let with_previous = index > 0 && key.is_some() && tie_key(&tasks[index - 1]) == key;
        let with_next = key.is_some() && tasks.get(index + 1).map(tie_key) == Some(key);
        if !with_previous {
            first_of_tie = index + 1;
        }
        let unranked = matches!(task.why, Some(Why::Unranked { .. }));
        if !unranked || number_unranked {
            places.insert(
                task.id,
                Place {
                    number: first_of_tie,
                    tied: with_previous || with_next,
                },
            );
        }
    }
    places
}

/// How many tasks the Whenever rail shows.
const RAIL_ROWS: usize = 6;
/// How many of its rows the rail keeps for Unranked tasks, however long the order is.
const RAIL_UNRANKED: usize = 2;

/// How many ordered and Unranked tasks the Whenever rail shows, of as many as there are. Whatever
/// one part doesn't use goes to the other.
pub(crate) fn rail_rows(ordered: usize, unranked: usize) -> (usize, usize) {
    let ordered = ordered.min(RAIL_ROWS - unranked.min(RAIL_UNRANKED));
    (ordered, unranked.min(RAIL_ROWS - ordered))
}

/// The tasks ranked by deadline pressure just above and below the task `id`, which its
/// explanation compares it with.
pub(crate) fn neighbours(tasks: &[Task], id: i64) -> (Option<Task>, Option<Task>) {
    let ranked: Vec<&Task> = tasks
        .iter()
        .filter(|task| matches!(task.why, Some(Why::Deadline { .. })))
        .collect();
    let Some(index) = ranked.iter().position(|task| task.id == id) else {
        return (None, None);
    };
    let above = index.checked_sub(1).map(|above| ranked[above].clone());
    let below = ranked.get(index + 1).map(|&below| below.clone());
    (above, below)
}

/// How much time the "I have" filter asks for, in minutes: any length, or one of these.
pub(crate) const AVAILABLE: [Option<i64>; 5] = [None, Some(15), Some(30), Some(60), Some(120)];

/// Reads the `available` query value, in minutes; anything but a preset counts as any length.
pub(crate) fn available(value: Option<&str>) -> Option<i64> {
    let minutes = value?.parse().ok()?;
    AVAILABLE.contains(&Some(minutes)).then_some(minutes)
}

#[cfg(test)]
mod tests {
    use eventually_api::{Section, TaskState, Urgency};
    use jiff::Timestamp;

    use super::*;

    fn task(id: i64, category_id: i64, why: Why) -> Task {
        Task {
            id,
            title: format!("task {id}"),
            description: None,
            category_id,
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
            section: Some(Section::Ordered),
            rank: None,
            why: Some(why),
            pacing: None,
            recurrence: None,
            created: Timestamp::UNIX_EPOCH,
            closed: None,
        }
    }

    fn ordered(rank: u32) -> Why {
        Why::Ordered { rank, unblocks: 0 }
    }

    fn unranked() -> Why {
        Why::Unranked {
            since: Timestamp::UNIX_EPOCH,
            unblocks: 0,
        }
    }

    fn deadline() -> Why {
        Why::Deadline {
            urgency: Urgency::Unestimated { days_left: 3 },
            hard: true,
            unblocks: 0,
            score: 0.0,
            sub_task_id: None,
        }
    }

    #[test]
    fn tied_tasks_of_one_category_share_a_place() {
        // Whenever: two categories interleaved, a tie in each
        let tasks = [
            task(1, 10, ordered(1)),
            task(2, 20, ordered(1)),
            task(3, 10, ordered(2)),
            task(4, 10, ordered(2)),
            task(5, 20, ordered(2)),
            task(6, 10, unranked()),
        ];
        let places = places(&tasks, false);
        let place = |id| places.get(&id).map(|place| (place.number, place.tied));
        assert_eq!(place(1), Some((1, false)));
        // the same rank in another category is not a tie
        assert_eq!(place(2), Some((2, false)));
        assert_eq!(place(3), Some((3, true)));
        assert_eq!(place(4), Some((3, true)));
        assert_eq!(place(5), Some((5, false)));
        assert_eq!(place(6), None);
        assert_eq!(super::places(&tasks, true)[&6].number, 6);
    }

    #[test]
    fn the_rail_keeps_room_for_unranked_tasks() {
        assert_eq!(rail_rows(10, 0), (6, 0));
        assert_eq!(rail_rows(10, 1), (5, 1));
        assert_eq!(rail_rows(10, 5), (4, 2));
        assert_eq!(rail_rows(2, 10), (2, 4));
        assert_eq!(rail_rows(0, 10), (0, 6));
        assert_eq!(rail_rows(3, 1), (3, 1));
    }

    #[test]
    fn the_tasks_around_one_with_a_deadline() {
        let tasks = [
            task(1, 10, deadline()),
            task(2, 10, deadline()),
            task(3, 10, ordered(1)),
            task(4, 10, deadline()),
        ];
        let ids = |(above, below): (Option<Task>, Option<Task>)| {
            (above.map(|task| task.id), below.map(|task| task.id))
        };
        assert_eq!(ids(neighbours(&tasks, 1)), (None, Some(2)));
        assert_eq!(ids(neighbours(&tasks, 4)), (Some(2), None));
        assert_eq!(ids(neighbours(&tasks, 3)), (None, None));
    }

    #[test]
    fn only_presets_filter_by_time() {
        assert_eq!(available(Some("15")), Some(15));
        assert_eq!(available(Some("16")), None);
        assert_eq!(available(Some("soon")), None);
        assert_eq!(available(None), None);
    }
}
