//! Statistics (R1–R4): the tasks created and closed in each week or month, and how many stayed
//! open, counted for the reader on their own days.

mod common;

use common::{Session, TestServer};
use cot::StatusCode;
use jiff::SignedDuration;
use serde_json::{Value, json};

/// Monday, 2 November 2026, at 11:00 in Warsaw.
const MONDAY: &str = "2026-11-02T10:00:00Z";

async fn send(
    server: &mut TestServer,
    user: &mut Session,
    method: &str,
    path: &str,
    body: Option<Value>,
    expected: StatusCode,
) -> Value {
    user.ok(server, method, path, body, expected).await
}

async fn get(server: &mut TestServer, user: &mut Session, path: &str) -> Value {
    send(server, user, "GET", path, None, StatusCode::OK).await
}

async fn create(server: &mut TestServer, user: &mut Session, body: Value) -> Value {
    send(
        server,
        user,
        "POST",
        "/api/v1/tasks",
        Some(body),
        StatusCode::CREATED,
    )
    .await
}

async fn category(server: &mut TestServer, user: &mut Session, body: Value) -> Value {
    send(
        server,
        user,
        "POST",
        "/api/v1/categories",
        Some(body),
        StatusCode::CREATED,
    )
    .await
}

async fn act(server: &mut TestServer, user: &mut Session, task: &Value, action: &str) -> Value {
    let path = format!("/api/v1/tasks/{}/{action}", task["id"]);
    send(server, user, "POST", &path, None, StatusCode::OK).await
}

/// Each week or month as (first day, created, completed, rejected, skipped, open).
async fn statistics(
    server: &mut TestServer,
    user: &mut Session,
    query: &str,
) -> Vec<(String, u64, u64, u64, u64, u64)> {
    let body = get(server, user, &format!("/api/v1/me/statistics?{query}")).await;
    body["buckets"]
        .as_array()
        .unwrap()
        .iter()
        .map(|bucket| {
            let n = |field: &str| bucket[field].as_u64().unwrap();
            (
                bucket["first"].as_str().unwrap().to_owned(),
                n("created"),
                n("completed"),
                n("rejected"),
                n("skipped"),
                n("open"),
            )
        })
        .collect()
}

/// How many tasks were created in all of the period.
async fn created(server: &mut TestServer, user: &mut Session, query: &str) -> u64 {
    statistics(server, user, query)
        .await
        .iter()
        .map(|bucket| bucket.1)
        .sum()
}

fn days(n: i64) -> SignedDuration {
    SignedDuration::from_hours(24 * n)
}

#[cot::test]
async fn each_week_counts_what_was_created_closed_and_left_open() {
    let mut server = TestServer::new(MONDAY).await;
    let mut bob = server.user("bob").await;
    let move_out = create(&mut server, &mut bob, json!({ "title": "Move out" })).await;
    let pack = create(
        &mut server,
        &mut bob,
        json!({ "title": "Pack", "parent_id": move_out["id"] }),
    )
    .await;
    let clean = create(
        &mut server,
        &mut bob,
        json!({ "title": "Clean", "parent_id": move_out["id"] }),
    )
    .await;
    let essay = create(&mut server, &mut bob, json!({ "title": "Essay" })).await;

    // the next Monday
    server.clock.advance(days(7));
    act(&mut server, &mut bob, &pack, "complete").await;
    act(&mut server, &mut bob, &essay, "reject").await;
    let parsed = send(
        &mut server,
        &mut bob,
        "POST",
        "/api/v1/tasks/parse",
        Some(json!({ "text": "vacuum every mon" })),
        StatusCode::OK,
    )
    .await;
    let vacuum = create(&mut server, &mut bob, parsed).await;
    act(&mut server, &mut bob, &vacuum, "skip").await;

    // Friday of the week after, closed and then moved back to the Friday before
    server.clock.advance(days(11));
    act(&mut server, &mut bob, &clean, "complete").await;
    let (status, body) = bob
        .post(
            &mut server,
            &format!("/api/v1/tasks/{}/closed-on", clean["id"]),
            json!({ "on": "2026-11-13" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");

    // the parent "Move out" only groups its sub-tasks, so it doesn't count; the skipped
    // occurrence and the next one it brought count on their own
    let weeks = statistics(&mut server, &mut bob, "period=4w&by=week").await;
    let week = |first: &str, created, completed, rejected, skipped, open| {
        (
            first.to_owned(),
            created,
            completed,
            rejected,
            skipped,
            open,
        )
    };
    assert_eq!(
        weeks,
        [
            week("2026-10-26", 0, 0, 0, 0, 0),
            week("2026-11-02", 3, 0, 0, 0, 3),
            week("2026-11-09", 2, 2, 1, 1, 1),
            week("2026-11-16", 0, 0, 0, 0, 1),
        ]
    );

    let months = statistics(&mut server, &mut bob, "by=month").await;
    assert_eq!(
        months,
        [
            week("2026-09-01", 0, 0, 0, 0, 0),
            week("2026-10-01", 0, 0, 0, 0, 0),
            week("2026-11-01", 5, 2, 1, 1, 1),
        ],
        "three months by default"
    );
    let all = statistics(&mut server, &mut bob, "period=all&by=week").await;
    assert_eq!(
        all.first().unwrap().0,
        "2026-11-02",
        "back to the first task"
    );
    assert_eq!(all.len(), 3);
}

#[cot::test]
async fn a_task_made_before_the_day_ends_counts_for_the_day_before() {
    // half past one at night on Monday, 2 November, in Warsaw
    let mut server = TestServer::new("2026-11-02T00:30:00Z").await;
    let mut bob = server.user("bob").await;
    send(
        &mut server,
        &mut bob,
        "PATCH",
        "/api/v1/me",
        Some(json!({ "day_end": 3 })),
        StatusCode::OK,
    )
    .await;
    create(&mut server, &mut bob, json!({ "title": "Late idea" })).await;

    let weeks = statistics(&mut server, &mut bob, "period=4w").await;
    let last = weeks.last().unwrap();
    assert_eq!(last.0, "2026-10-26", "it's still Sunday");
    assert_eq!(last.1, 1);
}

#[cot::test]
async fn shared_categories_count_everyone_and_mine_counts_only_mine() {
    let mut server = TestServer::new(MONDAY).await;
    let mut anna = server.user("anna").await;
    let mut ben = server.user("ben").await;
    let anna_id = get(&mut server, &mut anna, "/api/v1/me").await["id"].clone();
    let ben_id = get(&mut server, &mut ben, "/api/v1/me").await["id"].clone();

    let house = category(&mut server, &mut anna, json!({ "name": "House" })).await;
    let (status, body) = anna
        .post(
            &mut server,
            &format!("/api/v1/categories/{}/members", house["id"]),
            json!({ "username": "ben" }),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let work = category(&mut server, &mut anna, json!({ "name": "Work" })).await;
    let reports = category(
        &mut server,
        &mut anna,
        json!({ "name": "Reports", "parent_id": work["id"] }),
    )
    .await;

    // anna's in the shared category, then one for ben and one left for anyone
    for body in [
        json!({ "title": "Fix the sink", "assignee_id": anna_id }),
        json!({ "title": "Clean the gutter", "assignee_id": ben_id }),
        json!({ "title": "Paint the fence" }),
    ] {
        let mut body = body;
        body["category_id"] = house["id"].clone();
        create(&mut server, &mut anna, body).await;
    }
    for (title, category) in [("Plan", &work), ("Q4 report", &reports)] {
        let body = json!({ "title": title, "category_id": category["id"] });
        create(&mut server, &mut anna, body).await;
    }
    create(&mut server, &mut ben, json!({ "title": "Ben's own" })).await;

    assert_eq!(created(&mut server, &mut anna, "period=4w").await, 5);
    assert_eq!(
        created(&mut server, &mut anna, "period=4w&whose=mine").await,
        3,
        "her own categories and the sink"
    );
    assert_eq!(created(&mut server, &mut ben, "period=4w").await, 4);
    assert_eq!(
        created(&mut server, &mut ben, "period=4w&whose=mine").await,
        2
    );
    let work_only = format!("period=4w&category_id={}", work["id"]);
    assert_eq!(created(&mut server, &mut anna, &work_only).await, 2);

    let (status, _) = ben
        .get(&mut server, &format!("/api/v1/me/statistics?{work_only}"))
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "Work isn't shared with ben");
}
