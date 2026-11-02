//! Taking back closing a task (K8): it comes back with what closing it brought along, the
//! sub-tasks closed with it and the next occurrence it made, and nothing else.

mod common;

use common::{Session, TestServer};
use cot::StatusCode;
use serde_json::{Value, json};

/// 10:00 on Sunday, 1 November 2026, in Warsaw.
const NOW: &str = "2026-11-01T09:00:00Z";

async fn create(server: &mut TestServer, user: &mut Session, body: Value) -> Value {
    user.ok(
        server,
        "POST",
        "/api/v1/tasks",
        Some(body),
        StatusCode::CREATED,
    )
    .await
}

async fn act(server: &mut TestServer, user: &mut Session, task: &Value, action: &str) -> Value {
    let path = format!("/api/v1/tasks/{}/{action}", task["id"]);
    user.ok(server, "POST", &path, None, StatusCode::OK).await
}

async fn state(server: &mut TestServer, user: &mut Session, task: &Value) -> Value {
    let path = format!("/api/v1/tasks/{}", task["id"]);
    user.ok(server, "GET", &path, None, StatusCode::OK).await["state"].clone()
}

async fn refused(server: &mut TestServer, user: &mut Session, task: &Value) -> Value {
    let path = format!("/api/v1/tasks/{}/reopen", task["id"]);
    let (status, body) = user.post(server, &path, json!({})).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    body
}

#[cot::test]
async fn a_closed_task_opens_again() {
    let mut server = TestServer::new(NOW).await;
    let mut bob = server.user("bob").await;
    let done = create(&mut server, &mut bob, json!({ "title": "Done" })).await;
    let dropped = create(&mut server, &mut bob, json!({ "title": "Dropped" })).await;

    act(&mut server, &mut bob, &done, "complete").await;
    act(&mut server, &mut bob, &dropped, "reject").await;
    let reopened = act(&mut server, &mut bob, &done, "reopen").await;
    assert_eq!(reopened["state"], "open");
    assert_eq!(reopened["closed"], Value::Null);
    let reopened = act(&mut server, &mut bob, &dropped, "reopen").await;
    assert_eq!(reopened["state"], "open");

    refused(&mut server, &mut bob, &done).await;
    let events = eventually::events::all(server.client.context().database())
        .await
        .unwrap();
    assert_eq!(events.last().unwrap().action, "task.reopened");
}

#[cot::test]
async fn sub_tasks_closed_with_it_come_back_and_those_closed_before_stay_closed() {
    let mut server = TestServer::new(NOW).await;
    let mut bob = server.user("bob").await;
    let parent = create(&mut server, &mut bob, json!({ "title": "Thesis" })).await;
    let sub_task = |title: &str| json!({ "title": title, "parent_id": parent["id"] });
    let earlier = create(&mut server, &mut bob, sub_task("Outline")).await;
    let along = create(&mut server, &mut bob, sub_task("Draft")).await;
    let rejected = create(&mut server, &mut bob, sub_task("Survey")).await;
    let below = create(
        &mut server,
        &mut bob,
        json!({ "title": "Chapter 1", "parent_id": along["id"] }),
    )
    .await;

    act(&mut server, &mut bob, &earlier, "complete").await;
    act(&mut server, &mut bob, &rejected, "reject").await;
    server.clock.set("2026-11-01T10:00:00Z".parse().unwrap());
    let path = format!(
        "/api/v1/tasks/{}/complete?with_sub_tasks=true",
        parent["id"]
    );
    bob.ok(&mut server, "POST", &path, None, StatusCode::OK)
        .await;

    // a sub-task can't come back into a closed parent
    refused(&mut server, &mut bob, &along).await;

    act(&mut server, &mut bob, &parent, "reopen").await;
    assert_eq!(state(&mut server, &mut bob, &parent).await, "open");
    assert_eq!(state(&mut server, &mut bob, &along).await, "open");
    assert_eq!(state(&mut server, &mut bob, &below).await, "open");
    assert_eq!(state(&mut server, &mut bob, &earlier).await, "completed");
    assert_eq!(state(&mut server, &mut bob, &rejected).await, "rejected");
}

#[cot::test]
async fn the_next_occurrence_goes_unless_it_has_changed() {
    let mut server = TestServer::new(NOW).await;
    let mut bob = server.user("bob").await;
    let routine = create(
        &mut server,
        &mut bob,
        json!({
            "title": "Vacuum",
            "recurrence": { "schedule": { "type": "days", "every": 7 } },
        }),
    )
    .await;

    // skipped, then taken back: nothing is left of the next one
    let skipped = act(&mut server, &mut bob, &routine, "skip").await;
    let next = skipped["recurrence"]["next_id"].clone();
    assert!(next.is_i64(), "{skipped}");
    let reopened = act(&mut server, &mut bob, &routine, "reopen").await;
    assert_eq!(reopened["state"], "open");
    assert_eq!(reopened["recurrence"]["next_id"], Value::Null);
    let (status, _) = bob.get(&mut server, &format!("/api/v1/tasks/{next}")).await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // once the next one has been worked on, this one stays closed and the next one stays
    let completed = act(&mut server, &mut bob, &routine, "complete").await;
    let next = json!({ "id": completed["recurrence"]["next_id"] });
    let check_ins = format!("/api/v1/tasks/{}/check-ins", next["id"]);
    bob.ok(
        &mut server,
        "POST",
        &check_ins,
        Some(json!({ "duration": 0.5 })),
        StatusCode::CREATED,
    )
    .await;
    refused(&mut server, &mut bob, &routine).await;
    assert_eq!(state(&mut server, &mut bob, &routine).await, "completed");
    assert_eq!(state(&mut server, &mut bob, &next).await, "open");
}

#[cot::test]
async fn others_tasks_are_not_found() {
    let mut server = TestServer::new(NOW).await;
    let mut bob = server.user("bob").await;
    let mut eve = server.user("eve").await;
    let secret = create(&mut server, &mut bob, json!({ "title": "Secret" })).await;
    act(&mut server, &mut bob, &secret, "complete").await;

    let path = format!("/api/v1/tasks/{}/reopen", secret["id"]);
    let (status, _) = eve.post(&mut server, &path, json!({})).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}
