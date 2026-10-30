//! Full-text search across every task the user can see, closed ones included (H3).
//!
//! The M12a scenario (docs/MILESTONES.md), its search part: through the API, a search finds a
//! task rejected months ago.

mod common;

use common::{Session, TestServer};
use cot::StatusCode;
use jiff::SignedDuration;
use serde_json::{Value, json};

const NOW: &str = "2026-06-01T09:00:00Z";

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

async fn category(server: &mut TestServer, user: &mut Session, name: &str) -> i64 {
    send(
        server,
        user,
        "POST",
        "/api/v1/categories",
        Some(json!({ "name": name })),
        StatusCode::CREATED,
    )
    .await["id"]
        .as_i64()
        .unwrap()
}

async fn task(server: &mut TestServer, user: &mut Session, category: i64, body: Value) -> i64 {
    let mut body = body;
    body["category_id"] = json!(category);
    send(
        server,
        user,
        "POST",
        "/api/v1/tasks",
        Some(body),
        StatusCode::CREATED,
    )
    .await["id"]
        .as_i64()
        .unwrap()
}

/// The titles and states of what a search finds.
async fn search(server: &mut TestServer, user: &mut Session, query: &str) -> Vec<String> {
    let found = send(
        server,
        user,
        "GET",
        &format!("/api/v1/search?{query}"),
        None,
        StatusCode::OK,
    )
    .await;
    found["tasks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|task| {
            format!(
                "{} ({})",
                task["title"].as_str().unwrap(),
                task["state"].as_str().unwrap()
            )
        })
        .collect()
}

#[cot::test]
async fn a_search_finds_a_task_rejected_months_ago() {
    let mut server = TestServer::new(NOW).await;
    let mut anna = server.user("anna").await;
    let health = category(&mut server, &mut anna, "Health").await;
    let dentist = task(
        &mut server,
        &mut anna,
        health,
        json!({ "title": "Book the dentist" }),
    )
    .await;
    send(
        &mut server,
        &mut anna,
        "POST",
        &format!("/api/v1/tasks/{dentist}/reject"),
        None,
        StatusCode::OK,
    )
    .await;
    task(
        &mut server,
        &mut anna,
        health,
        json!({ "title": "Renew the gym pass" }),
    )
    .await;

    server.clock.advance(SignedDuration::from_hours(24 * 150));
    // the start of a word is enough, and case doesn't matter
    assert_eq!(
        search(&mut server, &mut anna, "q=DENT").await,
        ["Book the dentist (rejected)"]
    );
    assert_eq!(
        search(&mut server, &mut anna, "q=the%20book").await,
        ["Book the dentist (rejected)"]
    );
    assert!(
        search(&mut server, &mut anna, "q=dentist%20gym")
            .await
            .is_empty()
    );
    assert!(search(&mut server, &mut anna, "q=%3F%21").await.is_empty());
}

#[cot::test]
async fn open_tasks_come_first_then_the_latest_closed() {
    let mut server = TestServer::new(NOW).await;
    let mut anna = server.user("anna").await;
    let garden = category(&mut server, &mut anna, "Garden").await;
    let mut ids = Vec::new();
    for title in [
        "Paint the fence",
        "Paint the shed",
        "Paint the bench",
        "Paint the gate",
    ] {
        ids.push(task(&mut server, &mut anna, garden, json!({ "title": title })).await);
        server.clock.advance(SignedDuration::from_hours(1));
    }
    for (id, how) in [(ids[1], "complete"), (ids[0], "reject")] {
        send(
            &mut server,
            &mut anna,
            "POST",
            &format!("/api/v1/tasks/{id}/{how}"),
            None,
            StatusCode::OK,
        )
        .await;
        server.clock.advance(SignedDuration::from_hours(1));
    }
    assert_eq!(
        search(&mut server, &mut anna, "q=paint").await,
        [
            "Paint the gate (open)",
            "Paint the bench (open)",
            "Paint the fence (rejected)",
            "Paint the shed (completed)",
        ]
    );
    assert_eq!(
        search(&mut server, &mut anna, "q=paint&state=closed").await,
        ["Paint the fence (rejected)", "Paint the shed (completed)"]
    );
    assert_eq!(
        search(&mut server, &mut anna, "q=paint&state=open&limit=1").await,
        ["Paint the gate (open)"]
    );
    let page = send(
        &mut server,
        &mut anna,
        "GET",
        "/api/v1/search?q=paint&limit=3&offset=2",
        None,
        StatusCode::OK,
    )
    .await;
    assert_eq!(page["tasks"].as_array().unwrap().len(), 2);
    assert_eq!(page["more"], false);
}

#[cot::test]
async fn accents_dont_matter_and_titles_stay_up_to_date() {
    let mut server = TestServer::new(NOW).await;
    let mut anna = server.user("anna").await;
    let inbox = send(
        &mut server,
        &mut anna,
        "GET",
        "/api/v1/categories",
        None,
        StatusCode::OK,
    )
    .await[0]["id"]
        .as_i64()
        .unwrap();
    let cafe = task(
        &mut server,
        &mut anna,
        inbox,
        json!({ "title": "Café with Zoë" }),
    )
    .await;
    assert_eq!(
        search(&mut server, &mut anna, "q=cafe%20zoe").await,
        ["Café with Zoë (open)"]
    );
    send(
        &mut server,
        &mut anna,
        "PATCH",
        &format!("/api/v1/tasks/{cafe}"),
        Some(json!({ "title": "Lunch with Zoë" })),
        StatusCode::OK,
    )
    .await;
    assert!(search(&mut server, &mut anna, "q=cafe").await.is_empty());
    assert_eq!(
        search(&mut server, &mut anna, "q=lunch").await,
        ["Lunch with Zoë (open)"]
    );
    send(
        &mut server,
        &mut anna,
        "DELETE",
        &format!("/api/v1/tasks/{cafe}"),
        None,
        StatusCode::NO_CONTENT,
    )
    .await;
    assert!(search(&mut server, &mut anna, "q=lunch").await.is_empty());
}

#[cot::test]
async fn a_search_finds_only_tasks_the_user_can_see() {
    let mut server = TestServer::new(NOW).await;
    let mut anna = server.user("anna").await;
    let mut bob = server.user("bob").await;
    let home = category(&mut server, &mut anna, "Home").await;
    let attic = send(
        &mut server,
        &mut anna,
        "POST",
        "/api/v1/categories",
        Some(json!({ "name": "Attic", "parent_id": home })),
        StatusCode::CREATED,
    )
    .await["id"]
        .as_i64()
        .unwrap();
    let private = category(&mut server, &mut anna, "Private").await;
    task(
        &mut server,
        &mut anna,
        home,
        json!({ "title": "Fix the boiler" }),
    )
    .await;
    task(
        &mut server,
        &mut anna,
        attic,
        json!({ "title": "Fix the attic window" }),
    )
    .await;
    task(
        &mut server,
        &mut anna,
        private,
        json!({ "title": "Fix the diary lock" }),
    )
    .await;
    send(
        &mut server,
        &mut anna,
        "POST",
        &format!("/api/v1/categories/{home}/members"),
        Some(json!({ "username": "bob", "existing_tasks": "owner" })),
        StatusCode::CREATED,
    )
    .await;

    assert_eq!(
        search(&mut server, &mut bob, "q=fix").await,
        ["Fix the attic window (open)", "Fix the boiler (open)"]
    );
    assert_eq!(
        search(&mut server, &mut bob, &format!("q=fix&category={attic}")).await,
        ["Fix the attic window (open)"]
    );
    assert_eq!(search(&mut server, &mut anna, "q=fix").await.len(), 3);
    let (status, _) = bob
        .get(
            &mut server,
            &format!("/api/v1/search?q=fix&category={private}"),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}
