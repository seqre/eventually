//! The timer for the work on a task (T5): one per user, paused and resumed, logged as a check-in
//! when it stops, and what closing its task does to it.

mod common;

use common::{Session, TestServer};
use cot::StatusCode;
use jiff::SignedDuration;
use serde_json::{Value, json};

/// Nine in the morning on Monday, 23 November 2026, in Warsaw.
const NOW: &str = "2026-11-23T08:00:00Z";
const TIMER: &str = "/api/v1/me/timer";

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

async fn start(server: &mut TestServer, user: &mut Session, task: &Value) -> (StatusCode, Value) {
    let body = json!({ "task_id": task["id"] });
    user.request(server, "PUT", TIMER, Some(body)).await
}

async fn timer(server: &mut TestServer, user: &mut Session) -> Value {
    user.ok(server, "GET", TIMER, None, StatusCode::OK).await
}

async fn running(server: &mut TestServer, user: &mut Session, running: bool) -> Value {
    let body = json!({ "running": running });
    user.ok(server, "PATCH", TIMER, Some(body), StatusCode::OK)
        .await
}

fn minutes(server: &TestServer, minutes: i64) {
    server.clock.advance(SignedDuration::from_mins(minutes));
}

#[cot::test]
async fn a_timer_measures_its_spells_and_is_logged_once() {
    let mut server = TestServer::new(NOW).await;
    let mut bob = server.user("bob").await;
    let essay = create(
        &mut server,
        &mut bob,
        json!({ "title": "Essay", "effort": 2 }),
    )
    .await;
    assert_eq!(timer(&mut server, &mut bob).await, Value::Null);

    let (status, started) = start(&mut server, &mut bob, &essay).await;
    assert_eq!(status, StatusCode::OK, "{started}");
    assert_eq!(started["task_id"], essay["id"]);
    assert_eq!(started["task_title"], "Essay");
    assert_eq!(started["task_open"], true);
    assert_eq!(started["started"], NOW);
    assert_eq!(started["running"], true);
    assert_eq!(started["elapsed_seconds"], 0);

    minutes(&server, 25);
    assert_eq!(
        timer(&mut server, &mut bob).await["elapsed_seconds"],
        25 * 60
    );
    let paused = running(&mut server, &mut bob, false).await;
    assert_eq!(paused["running"], false);
    minutes(&server, 10);
    assert_eq!(
        timer(&mut server, &mut bob).await["elapsed_seconds"],
        25 * 60,
        "a pause measures nothing"
    );
    running(&mut server, &mut bob, true).await;
    minutes(&server, 15);
    let measured = timer(&mut server, &mut bob).await;
    assert_eq!(measured["elapsed_seconds"], 40 * 60);
    assert_eq!(
        measured["started"], NOW,
        "it keeps when it was first started"
    );

    // what it measured, corrected before logging it
    let check_ins = format!("/api/v1/tasks/{}/check-ins", essay["id"]);
    let logged = bob
        .ok(
            &mut server,
            "POST",
            &check_ins,
            Some(json!({ "duration": 0.5, "ends_timer": true })),
            StatusCode::CREATED,
        )
        .await;
    assert_eq!(logged["duration"], 0.5);
    assert_eq!(timer(&mut server, &mut bob).await, Value::Null);

    // a second device logging the same timer is turned away
    let (status, body) = bob
        .post(
            &mut server,
            &check_ins,
            json!({ "duration": 0.5, "ends_timer": true }),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    let (status, body) = bob
        .request(
            &mut server,
            "PATCH",
            TIMER,
            Some(json!({ "running": false })),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{body}");

    let essay = bob
        .ok(
            &mut server,
            "GET",
            &format!("/api/v1/tasks/{}", essay["id"]),
            None,
            StatusCode::OK,
        )
        .await;
    assert_eq!(essay["time_spent"], 0.5);
    assert_eq!(essay["remaining_effort"], 1.5);
}

#[cot::test]
async fn one_timer_per_user() {
    let mut server = TestServer::new(NOW).await;
    let mut bob = server.user("bob").await;
    let mut eve = server.user("eve").await;
    let essay = create(&mut server, &mut bob, json!({ "title": "Essay" })).await;
    let slides = create(&mut server, &mut bob, json!({ "title": "Slides" })).await;
    let garden = create(&mut server, &mut eve, json!({ "title": "Garden" })).await;

    start(&mut server, &mut bob, &essay).await;
    minutes(&server, 5);
    let (status, again) = start(&mut server, &mut bob, &essay).await;
    assert_eq!(status, StatusCode::OK, "{again}");
    assert_eq!(
        again["elapsed_seconds"],
        5 * 60,
        "starting it again changes nothing"
    );
    let (status, body) = start(&mut server, &mut bob, &slides).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");

    // everyone has their own, and only on tasks they can see
    let (status, body) = start(&mut server, &mut eve, &essay).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{body}");
    let (status, body) = start(&mut server, &mut eve, &garden).await;
    assert_eq!(status, StatusCode::OK, "{body}");

    let (status, _) = bob.delete(&mut server, TIMER).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(timer(&mut server, &mut bob).await, Value::Null);
    let (status, _) = bob.delete(&mut server, TIMER).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(timer(&mut server, &mut eve).await["task_title"], "Garden");
    let (status, body) = start(&mut server, &mut bob, &slides).await;
    assert_eq!(status, StatusCode::OK, "{body}");
}

#[cot::test]
async fn only_open_tasks_without_sub_tasks_get_a_timer() {
    let mut server = TestServer::new(NOW).await;
    let mut bob = server.user("bob").await;
    let move_out = create(&mut server, &mut bob, json!({ "title": "Move out" })).await;
    let pack = json!({ "title": "Pack", "parent_id": move_out["id"] });
    let pack = create(&mut server, &mut bob, pack).await;

    let (status, body) = start(&mut server, &mut bob, &move_out).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    let path = format!("/api/v1/tasks/{}/complete", pack["id"]);
    bob.ok(&mut server, "POST", &path, None, StatusCode::OK)
        .await;
    let (status, body) = start(&mut server, &mut bob, &pack).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");

    // logging without a duration can't end it
    let errand = create(&mut server, &mut bob, json!({ "title": "Errand" })).await;
    start(&mut server, &mut bob, &errand).await;
    let check_ins = format!("/api/v1/tasks/{}/check-ins", errand["id"]);
    let (status, body) = bob
        .post(&mut server, &check_ins, json!({ "ends_timer": true }))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
}

#[cot::test]
async fn completing_pauses_the_timer_and_rejecting_discards_it() {
    let mut server = TestServer::new(NOW).await;
    let mut bob = server.user("bob").await;
    let essay = create(&mut server, &mut bob, json!({ "title": "Essay" })).await;
    start(&mut server, &mut bob, &essay).await;
    minutes(&server, 30);
    let path = format!("/api/v1/tasks/{}/complete", essay["id"]);
    bob.ok(&mut server, "POST", &path, None, StatusCode::OK)
        .await;
    minutes(&server, 30);

    let paused = timer(&mut server, &mut bob).await;
    assert_eq!(paused["running"], false);
    assert_eq!(paused["task_open"], false);
    assert_eq!(paused["elapsed_seconds"], 30 * 60);
    let (status, body) = bob
        .request(
            &mut server,
            "PATCH",
            TIMER,
            Some(json!({ "running": true })),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    // how long it took, right after completing it
    let check_ins = format!("/api/v1/tasks/{}/check-ins", essay["id"]);
    bob.ok(
        &mut server,
        "POST",
        &check_ins,
        Some(json!({ "duration": 0.5, "ends_timer": true })),
        StatusCode::CREATED,
    )
    .await;
    assert_eq!(timer(&mut server, &mut bob).await, Value::Null);

    let slides = create(&mut server, &mut bob, json!({ "title": "Slides" })).await;
    start(&mut server, &mut bob, &slides).await;
    let path = format!("/api/v1/tasks/{}/reject", slides["id"]);
    bob.ok(&mut server, "POST", &path, None, StatusCode::OK)
        .await;
    assert_eq!(timer(&mut server, &mut bob).await, Value::Null);

    // deleting the task takes it too
    let errand = create(&mut server, &mut bob, json!({ "title": "Errand" })).await;
    start(&mut server, &mut bob, &errand).await;
    let path = format!("/api/v1/tasks/{}", errand["id"]);
    let (status, _) = bob.delete(&mut server, &path).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(timer(&mut server, &mut bob).await, Value::Null);
}

#[cot::test]
async fn a_timer_goes_with_the_task_out_of_sight() {
    let mut server = TestServer::new(NOW).await;
    let mut alice = server.user("alice").await;
    let mut bob = server.user("bob").await;
    let house = alice
        .ok(
            &mut server,
            "POST",
            "/api/v1/categories",
            Some(json!({ "name": "House" })),
            StatusCode::CREATED,
        )
        .await;
    let members = format!("/api/v1/categories/{}/members", house["id"]);
    alice
        .ok(
            &mut server,
            "POST",
            &members,
            Some(json!({ "username": "bob" })),
            StatusCode::CREATED,
        )
        .await;
    let gutters = json!({ "title": "Gutters", "category_id": house["id"] });
    let gutters = create(&mut server, &mut alice, gutters).await;
    let (status, body) = start(&mut server, &mut bob, &gutters).await;
    assert_eq!(status, StatusCode::OK, "{body}");

    let me = bob
        .ok(&mut server, "GET", "/api/v1/me", None, StatusCode::OK)
        .await;
    let (status, body) = alice
        .delete(&mut server, &format!("{members}/{}", me["id"]))
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    assert_eq!(timer(&mut server, &mut bob).await, Value::Null);
}
