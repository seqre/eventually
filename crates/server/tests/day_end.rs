//! A day that ends after midnight (S8): with the hour set, what happens before it counts for the
//! day before, today included.

mod common;

use common::{Session, TestServer};
use cot::StatusCode;
use serde_json::{Value, json};

/// Half past one at night on Thursday, 12 November 2026, in Warsaw.
const NOW: &str = "2026-11-12T00:30:00Z";

async fn ends_at(server: &mut TestServer, user: &mut Session, hour: u8) -> Value {
    user.ok(
        server,
        "PATCH",
        "/api/v1/me",
        Some(json!({ "day_end": hour })),
        StatusCode::OK,
    )
    .await
}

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

#[cot::test]
async fn the_hour_a_day_ends_is_a_setting() {
    let mut server = TestServer::new(NOW).await;
    let mut bob = server.user("bob").await;
    let me = bob
        .ok(&mut server, "GET", "/api/v1/me", None, StatusCode::OK)
        .await;
    assert_eq!(me["day_end"], 0);

    assert_eq!(ends_at(&mut server, &mut bob, 3).await["day_end"], 3);
    let (status, body) = bob
        .patch(&mut server, "/api/v1/me", json!({ "day_end": 7 }))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
}

#[cot::test]
async fn work_after_midnight_counts_for_the_day_before() {
    let mut server = TestServer::new(NOW).await;
    let mut bob = server.user("bob").await;
    ends_at(&mut server, &mut bob, 3).await;
    let essay = create(
        &mut server,
        &mut bob,
        json!({ "title": "Essay", "effort": 4 }),
    )
    .await;
    let check_ins = format!("/api/v1/tasks/{}/check-ins", essay["id"]);

    // logged at 1:30 without a day: still Wednesday's
    bob.ok(
        &mut server,
        "POST",
        &check_ins,
        Some(json!({ "duration": 2 })),
        StatusCode::CREATED,
    )
    .await;
    // Thursday hasn't started yet, and the day before Wednesday is stamped at 1:30 on Wednesday
    let (status, body) = bob
        .post(
            &mut server,
            &check_ins,
            json!({ "duration": 1, "on": "2026-11-12" }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    let earlier = bob
        .ok(
            &mut server,
            "POST",
            &check_ins,
            Some(json!({ "duration": 0.5, "on": "2026-11-10" })),
            StatusCode::CREATED,
        )
        .await;
    assert_eq!(earlier["at"], "2026-11-11T00:30:00Z");

    let days = bob
        .ok(
            &mut server,
            "GET",
            "/api/v1/me/pacing/days?from=2026-11-10&to=2026-11-12",
            None,
            StatusCode::OK,
        )
        .await;
    assert_eq!(days["days"][0]["date"], "2026-11-10");
    assert_eq!(days["days"][0]["logged"], 0.5);
    assert_eq!(days["days"][1]["date"], "2026-11-11");
    assert_eq!(days["days"][1]["logged"], 2.0);
    assert_eq!(days["days"][2]["logged"], 0.0);
}

#[cot::test]
async fn today_and_closes_follow_the_hour_too() {
    let mut server = TestServer::new(NOW).await;
    let mut bob = server.user("bob").await;
    ends_at(&mut server, &mut bob, 3).await;

    let (status, parsed) = bob
        .post(
            &mut server,
            "/api/v1/tasks/parse",
            json!({ "text": "call mum tomorrow" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{parsed}");
    assert_eq!(parsed["deadline"]["start"], "2026-11-12");

    // closed at 1:30 is closed on Wednesday, so moving it there changes nothing
    let task = create(&mut server, &mut bob, json!({ "title": "Bins" })).await;
    let path = format!("/api/v1/tasks/{}/complete", task["id"]);
    bob.ok(&mut server, "POST", &path, None, StatusCode::OK)
        .await;
    let path = format!("/api/v1/tasks/{}/closed-on", task["id"]);
    let moved = bob
        .ok(
            &mut server,
            "POST",
            &path,
            Some(json!({ "on": "2026-11-11" })),
            StatusCode::OK,
        )
        .await;
    assert_eq!(moved["closed"], NOW);
}
