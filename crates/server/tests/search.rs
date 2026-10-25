//! Full-text search through FTS5 and raw SQL returns only rows that pass a visibility join (H3).
//!
//! The tables are stand-ins for tasks and category membership: the real search comes with M12a.
//! What this proves is that the bundled SQLite has FTS5, and that a `MATCH` query can be joined
//! against who may see a row, all through Cot's raw SQL API.

use cot::db::{Database, model};
use cot::test::TestDatabase;

/// One search result.
#[derive(Debug, PartialEq)]
#[model(table_name = "stack_item")]
struct Hit {
    #[model(primary_key)]
    id: i64,
    title: String,
}

const SCHEMA: &[&str] = &[
    "CREATE TABLE stack_item (id INTEGER PRIMARY KEY, owner_id INTEGER NOT NULL, title TEXT NOT NULL)",
    "CREATE TABLE stack_member (item_id INTEGER NOT NULL REFERENCES stack_item (id), user_id INTEGER NOT NULL)",
    "CREATE VIRTUAL TABLE stack_item_fts USING fts5(title, content = 'stack_item', content_rowid = 'id')",
];

const ITEMS: &[(i64, i64, &str)] = &[
    (1, 1, "Thesis: chapter 3 draft"),
    (2, 2, "Thesis defence slides"),
    (3, 2, "Print the thesis"),
    (4, 1, "Pay rent"),
];

/// Item 3 belongs to user 2 but is shared with user 1.
const MEMBERS: &[(i64, i64)] = &[(3, 1)];

const SEARCH: &str = "
    SELECT stack_item.id, stack_item.title
    FROM stack_item_fts
    JOIN stack_item ON stack_item.id = stack_item_fts.rowid
    WHERE stack_item_fts MATCH ?
      AND (
        stack_item.owner_id = ?
        OR EXISTS (
          SELECT 1 FROM stack_member
          WHERE stack_member.item_id = stack_item.id AND stack_member.user_id = ?
        )
      )
    ORDER BY stack_item.id";

async fn database() -> TestDatabase {
    let test_db = TestDatabase::new_sqlite().await.unwrap();
    for statement in SCHEMA {
        test_db.raw(statement).await.unwrap();
    }
    for &(id, owner_id, title) in ITEMS {
        test_db
            .raw_with(
                "INSERT INTO stack_item (id, owner_id, title) VALUES (?, ?, ?)",
                &[&id, &owner_id, &title.to_owned()],
            )
            .await
            .unwrap();
    }
    for &(item_id, user_id) in MEMBERS {
        test_db
            .raw_with(
                "INSERT INTO stack_member (item_id, user_id) VALUES (?, ?)",
                &[&item_id, &user_id],
            )
            .await
            .unwrap();
    }
    test_db
        .raw("INSERT INTO stack_item_fts (stack_item_fts) VALUES ('rebuild')")
        .await
        .unwrap();
    test_db
}

async fn search(db: &Database, query: &str, user_id: i64) -> Vec<i64> {
    db.raw_as_with::<Hit>(SEARCH, &[&query.to_owned(), &user_id, &user_id])
        .await
        .unwrap()
        .into_iter()
        .map(|hit| hit.id)
        .collect()
}

#[cot::test]
async fn search_returns_only_visible_rows() {
    let test_db = database().await;

    assert_eq!(search(&test_db, "thesis", 1).await, [1, 3]);
    assert_eq!(search(&test_db, "thesis", 2).await, [2, 3]);
    assert_eq!(search(&test_db, "rent", 2).await, [] as [i64; 0]);
    assert_eq!(search(&test_db, "thes*", 1).await, [1, 3]);

    test_db.cleanup().await.unwrap();
}

#[cot::test]
async fn search_returns_titles() {
    let test_db = database().await;

    let hits = test_db
        .raw_as_with::<Hit>(SEARCH, &[&"chapter".to_owned(), &1_i64, &1_i64])
        .await
        .unwrap();
    assert_eq!(
        hits,
        [Hit {
            id: 1,
            title: "Thesis: chapter 3 draft".to_owned(),
        }]
    );

    test_db.cleanup().await.unwrap();
}
