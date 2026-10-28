//! The category tree, built from the flat list the API returns.

use eventually_api::Category;

/// A category with how deep it is nested: 0 for a top-level category.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Node {
    pub(crate) category: Category,
    pub(crate) depth: usize,
}

/// The categories in tree order: each category followed by its sub-categories, siblings in the
/// order the API lists them (the Inbox first, then by creation).
pub(crate) fn tree(categories: &[Category]) -> Vec<Node> {
    fn visit(categories: &[Category], parent: Option<i64>, depth: usize, out: &mut Vec<Node>) {
        for category in categories.iter().filter(|c| c.parent_id == parent) {
            out.push(Node {
                category: category.clone(),
                depth,
            });
            visit(categories, Some(category.id), depth + 1, out);
        }
    }

    let mut out = Vec::with_capacity(categories.len());
    visit(categories, None, 0, &mut out);
    out
}

/// The category with `id` and everything nested in it, at any depth.
pub(crate) fn with_descendants(categories: &[Category], id: i64) -> Vec<i64> {
    let mut ids = vec![id];
    let mut next = 0;
    while let Some(&parent) = ids.get(next) {
        ids.extend(
            categories
                .iter()
                .filter(|c| c.parent_id == Some(parent))
                .map(|c| c.id),
        );
        next += 1;
    }
    ids
}

/// The names from the top-level category down to the one with `id`, such as
/// `["University", "Course X"]`.
pub(crate) fn path(categories: &[Category], id: i64) -> Vec<String> {
    let mut names = Vec::new();
    let mut current = categories.iter().find(|c| c.id == id);
    while let Some(category) = current {
        names.push(category.name.clone());
        current = category
            .parent_id
            .and_then(|parent| categories.iter().find(|c| c.id == parent));
        // a cycle can't come from the API, but must not hang the page
        if names.len() > categories.len() {
            break;
        }
    }
    names.reverse();
    names
}

#[cfg(test)]
mod tests {
    use eventually_api::Role;

    use super::*;

    fn category(id: i64, name: &str, parent_id: Option<i64>) -> Category {
        Category {
            id,
            name: name.to_owned(),
            parent_id,
            is_inbox: id == 1,
            owner_id: 1,
            shared: false,
            role: Role::Owner,
        }
    }

    fn categories() -> Vec<Category> {
        vec![
            category(1, "Inbox", None),
            category(2, "University", None),
            category(3, "House", None),
            category(4, "Course X", Some(2)),
            category(5, "Week 1", Some(4)),
            category(6, "Thesis", Some(2)),
        ]
    }

    #[test]
    fn tree_puts_sub_categories_under_their_parent() {
        let order: Vec<_> = tree(&categories())
            .into_iter()
            .map(|node| (node.category.name, node.depth))
            .collect();

        assert_eq!(
            order,
            [
                ("Inbox".to_owned(), 0),
                ("University".to_owned(), 0),
                ("Course X".to_owned(), 1),
                ("Week 1".to_owned(), 2),
                ("Thesis".to_owned(), 1),
                ("House".to_owned(), 0),
            ]
        );
    }

    #[test]
    fn descendants_include_every_depth() {
        assert_eq!(with_descendants(&categories(), 2), [2, 4, 6, 5]);
        assert_eq!(with_descendants(&categories(), 3), [3]);
    }

    #[test]
    fn path_runs_from_the_top() {
        assert_eq!(path(&categories(), 5), ["University", "Course X", "Week 1"]);
        assert_eq!(path(&categories(), 3), ["House"]);
        assert!(path(&categories(), 99).is_empty());
    }
}
