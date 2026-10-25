//! A change and its event are stored in one transaction and roll back together (H1).
//!
//! The models here are stand-ins: the real `events` model comes with M1a. What this proves is that
//! Cot's transactions cover several model writes, so a change and its event can never be stored
//! one without the other.

use cot::db::migrations::{Field, Operation};
use cot::db::{Auto, Database, DatabaseField, Identifier, Model, model};
use cot::test::TestDatabase;

#[derive(Debug)]
#[model(table_name = "stack_change")]
struct Change {
    #[model(primary_key)]
    id: Auto<i64>,
    title: String,
}

#[derive(Debug)]
#[model(table_name = "stack_event")]
struct Event {
    #[model(primary_key)]
    id: Auto<i64>,
    action: String,
    entity_id: i64,
}

const CREATE_CHANGE: Operation = Operation::create_model()
    .table_name(Change::TABLE_NAME)
    .fields(&[
        Field::new(Identifier::new("id"), <Auto<i64> as DatabaseField>::TYPE)
            .primary_key()
            .auto(),
        Field::new(Identifier::new("title"), <String as DatabaseField>::TYPE),
    ])
    .build();

const CREATE_EVENT: Operation = Operation::create_model()
    .table_name(Event::TABLE_NAME)
    .fields(&[
        Field::new(Identifier::new("id"), <Auto<i64> as DatabaseField>::TYPE)
            .primary_key()
            .auto(),
        Field::new(Identifier::new("action"), <String as DatabaseField>::TYPE),
        Field::new(Identifier::new("entity_id"), <i64 as DatabaseField>::TYPE),
    ])
    .build();

async fn database() -> TestDatabase {
    let test_db = TestDatabase::new_sqlite().await.unwrap();
    CREATE_CHANGE.forwards(&test_db).await.unwrap();
    CREATE_EVENT.forwards(&test_db).await.unwrap();
    test_db
}

async fn counts(db: &Database) -> (u64, u64) {
    (
        Change::objects().count(db).await.unwrap(),
        Event::objects().count(db).await.unwrap(),
    )
}

fn change(title: &str) -> Change {
    Change {
        id: Auto::auto(),
        title: title.to_owned(),
    }
}

fn event_for(change: &Change) -> Event {
    Event {
        id: Auto::auto(),
        action: "change.created".to_owned(),
        entity_id: change.id.expect("the change is saved first"),
    }
}

#[cot::test]
async fn change_and_event_commit_together() {
    let test_db = database().await;

    let mut transaction = test_db.begin().await.unwrap();
    let mut change = change("Thesis: chapter 3 draft");
    change.insert(&mut transaction).await.unwrap();
    event_for(&change).insert(&mut transaction).await.unwrap();
    transaction.commit().await.unwrap();

    assert_eq!(counts(&test_db).await, (1, 1));
    let event = Event::objects().all(&*test_db).await.unwrap().remove(0);
    assert_eq!(event.entity_id, change.id.unwrap());

    test_db.cleanup().await.unwrap();
}

#[cot::test]
async fn change_and_event_roll_back_together() {
    let test_db = database().await;

    let mut transaction = test_db.begin().await.unwrap();
    let mut change = change("Pay rent");
    change.insert(&mut transaction).await.unwrap();
    event_for(&change).insert(&mut transaction).await.unwrap();
    transaction.rollback().await.unwrap();

    assert_eq!(counts(&test_db).await, (0, 0));

    test_db.cleanup().await.unwrap();
}

#[cot::test]
async fn failed_event_write_discards_the_change() {
    let test_db = database().await;
    let mut taken = Event {
        id: Auto::fixed(1),
        action: "existing".to_owned(),
        entity_id: 0,
    };
    taken.insert(&*test_db).await.unwrap();

    {
        let mut transaction = test_db.begin().await.unwrap();
        let mut change = change("Renew passport");
        change.insert(&mut transaction).await.unwrap();
        let mut event = Event {
            id: Auto::fixed(1),
            ..event_for(&change)
        };
        // the event can't be stored, so the transaction is dropped without a commit
        assert!(event.insert(&mut transaction).await.is_err());
    }

    assert_eq!(counts(&test_db).await, (0, 1));

    test_db.cleanup().await.unwrap();
}
