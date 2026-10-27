//! Relative ordering (O1, O2): within a category, tasks without a deadline form one ordered list
//! with ties.
//!
//! A placed task has a key, and the list is sorted by key. Keys are base-62 fractions compared as
//! plain strings, so a task can always be put between two others by giving it a key between
//! theirs, without renumbering any other task. Tied tasks share a key. Ranks aren't stored: a
//! task's rank is 1 for the first key and one more for each key after it.

/// The digits of a key, in the order strings compare them.
const DIGITS: &[u8; 62] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";

/// The keys of the placed tasks of a category, one per position: tied tasks count once.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Order {
    keys: Vec<String>,
}

/// Where to put a task in an [`Order`] (O2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Placement<'a> {
    /// Before every other task.
    First,
    /// Just before the task with this key, and the tasks tied with it.
    Before(&'a str),
    /// Just after the task with this key, and the tasks tied with it.
    After(&'a str),
    /// Tied with the task with this key.
    TieWith(&'a str),
}

impl Order {
    /// The order of tasks with these keys.
    pub fn new(keys: impl IntoIterator<Item = String>) -> Self {
        let mut keys: Vec<String> = keys.into_iter().collect();
        keys.sort_unstable();
        keys.dedup();
        Self { keys }
    }

    /// The rank of the task with this key: 1 for the first, and the same for tied tasks.
    #[must_use]
    pub fn rank(&self, key: &str) -> u32 {
        let before = self.keys.partition_point(|other| other.as_str() < key);
        u32::try_from(before + 1).unwrap_or(u32::MAX)
    }

    /// The key that puts a task at `placement`. The order must not contain the task itself.
    /// A task that is already there keeps its key `current`, so placing it again changes nothing.
    #[must_use]
    pub fn place(&self, current: Option<&str>, placement: Placement<'_>) -> String {
        let (low, high) = match placement {
            Placement::TieWith(key) => return key.to_owned(),
            Placement::First => (None, self.keys.first().map(String::as_str)),
            Placement::Before(key) => (self.previous(key), Some(key)),
            Placement::After(key) => (Some(key), self.next(key)),
        };
        match current {
            Some(current)
                if low.is_none_or(|low| low < current)
                    && high.is_none_or(|high| current < high) =>
            {
                current.to_owned()
            }
            _ => key_between(low, high),
        }
    }

    /// The last key before `key`.
    fn previous(&self, key: &str) -> Option<&str> {
        let index = self.keys.partition_point(|other| other.as_str() < key);
        index.checked_sub(1).map(|index| self.keys[index].as_str())
    }

    /// The first key after `key`.
    fn next(&self, key: &str) -> Option<&str> {
        let index = self.keys.partition_point(|other| other.as_str() <= key);
        self.keys.get(index).map(String::as_str)
    }
}

/// A key after `low` and before `high`; a missing bound leaves that side open. Keys are never
/// empty and never end in a zero, so there is always room for another key before any of them.
fn key_between(low: Option<&str>, high: Option<&str>) -> String {
    let low = low.unwrap_or("");
    debug_assert!(
        high.is_none_or(|high| low < high),
        "{low:?} must come before {high:?}"
    );
    let mut key = String::new();
    midpoint(low.as_bytes(), high.map(str::as_bytes), &mut key);
    key
}

fn midpoint(low: &[u8], high: Option<&[u8]>, key: &mut String) {
    if let Some(high) = high {
        // the digits both start with, counting the digits `low` is missing as zeros
        let shared = high
            .iter()
            .enumerate()
            .take_while(|&(index, &digit)| low.get(index).copied().unwrap_or(b'0') == digit)
            .count();
        if shared > 0 {
            key.extend(high[..shared].iter().copied().map(char::from));
            let low = low.get(shared..).unwrap_or_default();
            return midpoint(low, Some(&high[shared..]), key);
        }
    }
    let low_digit = low.first().map_or(0, |&digit| value(digit));
    let high_digit = high.map_or(DIGITS.len(), |high| value(high[0]));
    if high_digit - low_digit > 1 {
        key.push(char::from(DIGITS[(low_digit + high_digit).div_ceil(2)]));
    } else if let Some(high) = high.filter(|high| high.len() > 1) {
        key.push(char::from(high[0]));
    } else {
        key.push(char::from(DIGITS[low_digit]));
        midpoint(low.get(1..).unwrap_or_default(), None, key);
    }
}

fn value(digit: u8) -> usize {
    DIGITS
        .iter()
        .position(|&other| other == digit)
        .expect("keys are made of base-62 digits")
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use proptest::prelude::*;

    use super::*;

    #[test]
    fn keys_fall_between_their_neighbours() {
        assert_eq!(key_between(None, None), "V");
        assert_eq!(key_between(Some("V"), None), "l");
        assert_eq!(key_between(None, Some("V")), "G");
        assert_eq!(key_between(Some("1"), Some("2")), "1V");
        assert_eq!(key_between(None, Some("1")), "0V");
        assert_eq!(key_between(Some("a"), Some("a1")), "a0V");
        assert_eq!(key_between(Some("z"), None), "zV");
        assert_eq!(key_between(Some("V"), Some("VV")), "VG");
    }

    #[test]
    fn ranks_count_tied_tasks_once() {
        let order = Order::new([
            "F".to_owned(),
            "V".to_owned(),
            "F".to_owned(),
            "k".to_owned(),
        ]);
        assert_eq!(order.rank("F"), 1);
        assert_eq!(order.rank("V"), 2);
        assert_eq!(order.rank("k"), 3);
    }

    #[test]
    fn placing_a_task_where_it_is_keeps_its_key() {
        let order = Order::new(["F".to_owned(), "k".to_owned()]);
        assert_eq!(order.place(Some("V"), Placement::Before("k")), "V");
        assert_eq!(order.place(Some("V"), Placement::After("F")), "V");
        assert_eq!(order.place(Some("A"), Placement::First), "A");
        // tied with F, so not a place of its own before k yet
        assert_ne!(order.place(Some("F"), Placement::Before("k")), "F");
        assert_eq!(order.place(Some("V"), Placement::TieWith("k")), "k");
    }

    #[derive(Debug, Clone, Copy)]
    enum Op {
        First,
        Before(u8),
        After(u8),
        TieWith(u8),
        Unrank,
    }

    fn op() -> impl Strategy<Value = (u8, Op)> {
        let task = 0..6_u8;
        let op = prop_oneof![
            Just(Op::First),
            task.clone().prop_map(Op::Before),
            task.clone().prop_map(Op::After),
            task.clone().prop_map(Op::TieWith),
            Just(Op::Unrank),
        ];
        (task, op)
    }

    /// The groups of tied tasks, first to last, as the keys put them.
    fn groups(keys: &HashMap<u8, String>) -> Vec<Vec<u8>> {
        let mut tasks: Vec<(&String, u8)> = keys.iter().map(|(&task, key)| (key, task)).collect();
        tasks.sort_unstable();
        tasks
            .chunk_by(|a, b| a.0 == b.0)
            .map(|group| group.iter().map(|&(_, task)| task).collect())
            .collect()
    }

    proptest! {
        #[test]
        fn placing_tasks_orders_them_like_a_list_of_groups(
            ops in prop::collection::vec(op(), 0..60),
        ) {
            let mut keys: HashMap<u8, String> = HashMap::new();
            let mut model: Vec<Vec<u8>> = Vec::new();
            for (task, op) in ops {
                let reference = match op {
                    Op::Before(other) | Op::After(other) | Op::TieWith(other) => {
                        match keys.get(&other) {
                            Some(key) if other != task => Some((other, key.clone())),
                            _ => continue,
                        }
                    }
                    Op::First | Op::Unrank => None,
                };

                let current = keys.remove(&task);
                let order = Order::new(keys.values().cloned());
                let placement = match (op, &reference) {
                    (Op::Before(_), Some((_, key))) => Some(Placement::Before(key)),
                    (Op::After(_), Some((_, key))) => Some(Placement::After(key)),
                    (Op::TieWith(_), Some((_, key))) => Some(Placement::TieWith(key)),
                    (Op::First, _) => Some(Placement::First),
                    _ => None,
                };
                if let Some(placement) = placement {
                    let key = order.place(current.as_deref(), placement);
                    prop_assert!(!key.is_empty() && !key.ends_with('0'), "bad key {key:?}");
                    keys.insert(task, key);
                }

                for group in &mut model {
                    group.retain(|&other| other != task);
                }
                model.retain(|group| !group.is_empty());
                let index = reference.map(|(other, _)| {
                    model.iter().position(|group| group.contains(&other)).unwrap()
                });
                match (op, index) {
                    (Op::First, _) => model.insert(0, vec![task]),
                    (Op::Before(_), Some(index)) => model.insert(index, vec![task]),
                    (Op::After(_), Some(index)) => model.insert(index + 1, vec![task]),
                    (Op::TieWith(_), Some(index)) => model[index].push(task),
                    _ => {}
                }
                for group in &mut model {
                    group.sort_unstable();
                }

                prop_assert_eq!(groups(&keys), model.clone());
                let order = Order::new(keys.values().cloned());
                for (rank, group) in model.iter().enumerate() {
                    for task in group {
                        prop_assert_eq!(order.rank(&keys[task]) as usize, rank + 1);
                    }
                }
            }
        }
    }
}
