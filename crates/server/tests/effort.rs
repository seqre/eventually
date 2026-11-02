//! Effort, remaining effort, time spent and check-ins (T1, T3–T5).

mod common;

use common::{Session, TestServer};
use cot::StatusCode;
use serde_json::{Value, json};

const NOW: &str = "2026-10-28T10:00:00Z";

async fn task(server: &mut TestServer, user: &mut Session, body: Value) -> Value {
    user.ok(
        server,
        "POST",
        "/api/v1/tasks",
        Some(body),
        StatusCode::CREATED,
    )
    .await
}

async fn check_in(
    server: &mut TestServer,
    user: &mut Session,
    task: &Value,
    duration: Option<f64>,
) -> Value {
    user.ok(
        server,
        "POST",
        &format!("/api/v1/tasks/{}/check-ins", task["id"]),
        Some(json!({ "duration": duration })),
        StatusCode::CREATED,
    )
    .await
}

async fn get(server: &mut TestServer, user: &mut Session, task: &Value) -> Value {
    user.ok(
        server,
        "GET",
        &format!("/api/v1/tasks/{}", task["id"]),
        None,
        StatusCode::OK,
    )
    .await
}

async fn patch(server: &mut TestServer, user: &mut Session, task: &Value, body: Value) -> Value {
    user.ok(
        server,
        "PATCH",
        &format!("/api/v1/tasks/{}", task["id"]),
        Some(body),
        StatusCode::OK,
    )
    .await
}

#[cot::test]
async fn effort_is_stored_in_hours_with_fractions() {
    let mut server = TestServer::new(NOW).await;
    let mut bob = server.user("bob").await;

    let quick = task(
        &mut server,
        &mut bob,
        json!({ "title": "Water the plants", "effort": 0.25 }),
    )
    .await;
    assert_eq!(quick["effort"], 0.25);
    assert_eq!(quick["remaining_effort"], 0.25);

    let unestimated = task(&mut server, &mut bob, json!({ "title": "Think" })).await;
    assert_eq!(unestimated["effort"], Value::Null);
    assert_eq!(unestimated["remaining_effort"], Value::Null);
    assert_eq!(unestimated["time_spent"], 0.0);

    for effort in [json!(0), json!(-1), json!(20_000)] {
        let (status, body) = bob
            .post(
                &mut server,
                "/api/v1/tasks",
                json!({ "title": "x", "effort": effort }),
            )
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{effort}: {body}");
    }
}

#[cot::test]
async fn check_ins_on_unestimated_tasks_count_towards_time_spent() {
    let mut server = TestServer::new(NOW).await;
    let mut bob = server.user("bob").await;
    let think = task(&mut server, &mut bob, json!({ "title": "Think" })).await;

    check_in(&mut server, &mut bob, &think, Some(0.5)).await;
    let without_duration = check_in(&mut server, &mut bob, &think, None).await;
    assert_eq!(without_duration["duration"], Value::Null);

    let think = get(&mut server, &mut bob, &think).await;
    assert_eq!(think["time_spent"], 0.5);
    assert_eq!(think["remaining_effort"], Value::Null);

    // a first estimate is all still to do
    let estimated = patch(&mut server, &mut bob, &think, json!({ "effort": 2.0 })).await;
    assert_eq!(estimated["remaining_effort"], 2.0);
    assert_eq!(estimated["time_spent"], 0.5);
}

#[cot::test]
async fn remaining_effort_can_be_set_directly() {
    let mut server = TestServer::new(NOW).await;
    let mut bob = server.user("bob").await;
    let essay = task(
        &mut server,
        &mut bob,
        json!({ "title": "Essay", "effort": 10.0 }),
    )
    .await;
    check_in(&mut server, &mut bob, &essay, Some(2.0)).await;

    // overriding remaining effort doesn't change time spent, and may go above the estimate
    let essay = patch(
        &mut server,
        &mut bob,
        &essay,
        json!({ "remaining_effort": 12.0 }),
    )
    .await;
    assert_eq!(essay["remaining_effort"], 12.0);
    assert_eq!(essay["effort"], 10.0);
    assert_eq!(essay["time_spent"], 2.0);

    // a changed estimate moves remaining effort by the same amount
    let essay = patch(&mut server, &mut bob, &essay, json!({ "effort": 6.0 })).await;
    assert_eq!(essay["remaining_effort"], 8.0);

    // removing the estimate makes the task unestimated again
    let essay = patch(&mut server, &mut bob, &essay, json!({ "effort": null })).await;
    assert_eq!(essay["effort"], Value::Null);
    assert_eq!(essay["remaining_effort"], Value::Null);

    let (status, body) = bob
        .patch(
            &mut server,
            &format!("/api/v1/tasks/{}", essay["id"]),
            json!({ "remaining_effort": 1.0 }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
}

#[cot::test]
async fn a_check_in_longer_than_what_is_left_ends_at_zero() {
    let mut server = TestServer::new(NOW).await;
    let mut bob = server.user("bob").await;
    let dishes = task(
        &mut server,
        &mut bob,
        json!({ "title": "Dishes", "effort": 0.5 }),
    )
    .await;

    check_in(&mut server, &mut bob, &dishes, Some(1.0)).await;
    let dishes = get(&mut server, &mut bob, &dishes).await;
    assert_eq!(dishes["remaining_effort"], 0.0);
    assert_eq!(dishes["time_spent"], 1.0);
    assert_eq!(dishes["state"], "open");
}

#[cot::test]
async fn only_the_latest_check_in_can_be_undone() {
    let mut server = TestServer::new(NOW).await;
    let mut bob = server.user("bob").await;
    let essay = task(
        &mut server,
        &mut bob,
        json!({ "title": "Essay", "effort": 1.0 }),
    )
    .await;
    let first = check_in(&mut server, &mut bob, &essay, Some(0.5)).await;
    let second = check_in(&mut server, &mut bob, &essay, Some(1.0)).await;
    let check_ins = format!("/api/v1/tasks/{}/check-ins", essay["id"]);

    let listed = bob
        .ok(&mut server, "GET", &check_ins, None, StatusCode::OK)
        .await;
    assert_eq!(listed, json!([second, first]));

    let (status, body) = bob
        .delete(&mut server, &format!("{check_ins}/{}", first["id"]))
        .await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");

    // the second check-in only took the last half hour off, so that is what comes back
    bob.ok(
        &mut server,
        "DELETE",
        &format!("{check_ins}/{}", second["id"]),
        None,
        StatusCode::NO_CONTENT,
    )
    .await;
    let undone = get(&mut server, &mut bob, &essay).await;
    assert_eq!(undone["remaining_effort"], 0.5);
    assert_eq!(undone["time_spent"], 0.5);

    let (status, _) = bob
        .delete(&mut server, &format!("{check_ins}/{}", second["id"]))
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let events = eventually::events::all(server.client.context().database())
        .await
        .unwrap();
    assert_eq!(events.last().unwrap().action, "task.check_in_undone");
}

#[cot::test]
async fn completed_tasks_take_check_ins_and_rejected_ones_dont() {
    let mut server = TestServer::new(NOW).await;
    let mut bob = server.user("bob").await;
    let done = task(&mut server, &mut bob, json!({ "title": "Done" })).await;
    let dropped = task(&mut server, &mut bob, json!({ "title": "Dropped" })).await;
    bob.ok(
        &mut server,
        "POST",
        &format!("/api/v1/tasks/{}/complete", done["id"]),
        None,
        StatusCode::OK,
    )
    .await;
    bob.ok(
        &mut server,
        "POST",
        &format!("/api/v1/tasks/{}/reject", dropped["id"]),
        None,
        StatusCode::OK,
    )
    .await;

    let logged = check_in(&mut server, &mut bob, &done, Some(1.0)).await;
    let done_path = format!("/api/v1/tasks/{}", done["id"]);
    let spent = bob
        .ok(&mut server, "GET", &done_path, None, StatusCode::OK)
        .await;
    assert_eq!(spent["time_spent"], 1.0);
    bob.delete(
        &mut server,
        &format!("{done_path}/check-ins/{}", logged["id"]),
    )
    .await;
    let spent = bob
        .ok(&mut server, "GET", &done_path, None, StatusCode::OK)
        .await;
    assert_eq!(spent["time_spent"], 0.0);

    let (status, body) = bob
        .post(
            &mut server,
            &format!("/api/v1/tasks/{}/check-ins", dropped["id"]),
            json!({ "duration": 1.0 }),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
}

#[cot::test]
async fn check_ins_of_other_users_tasks_are_not_found() {
    let mut server = TestServer::new(NOW).await;
    let mut bob = server.user("bob").await;
    let mut eve = server.user("eve").await;
    let secret = task(&mut server, &mut bob, json!({ "title": "Secret" })).await;
    let path = format!("/api/v1/tasks/{}/check-ins", secret["id"]);

    let (status, _) = eve.get(&mut server, &path).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = eve.post(&mut server, &path, json!({})).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[cot::test]
async fn deleting_a_task_deletes_its_check_ins() {
    let mut server = TestServer::new(NOW).await;
    let mut bob = server.user("bob").await;
    let essay = task(&mut server, &mut bob, json!({ "title": "Essay" })).await;
    check_in(&mut server, &mut bob, &essay, Some(1.0)).await;

    bob.ok(
        &mut server,
        "DELETE",
        &format!("/api/v1/tasks/{}", essay["id"]),
        None,
        StatusCode::NO_CONTENT,
    )
    .await;

    let events = eventually::events::all(server.client.context().database())
        .await
        .unwrap();
    let deleted = events.last().unwrap();
    assert_eq!(deleted.action, "task.deleted");
    let before: Value = serde_json::from_str(deleted.before.as_deref().unwrap()).unwrap();
    assert_eq!(before["time_spent"], 1.0);
}
