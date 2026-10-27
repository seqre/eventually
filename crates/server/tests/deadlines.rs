//! Soft deadlines and start dates (T8, T9).

mod common;

use common::TestServer;
use cot::StatusCode;
use serde_json::{Value, json};

const NOW: &str = "2026-10-28T10:00:00Z";

#[cot::test]
async fn soft_deadlines_are_due_on_their_windows_last_day() {
    let mut server = TestServer::new(NOW).await;
    let mut bob = server.user("bob").await;

    for (window, start, due) in [
        ("day", "2026-10-29", "2026-10-29"),
        ("three_days", "2026-10-29", "2026-10-31"),
        ("week", "2026-11-02", "2026-11-08"),
        ("month", "2026-11-01", "2026-11-30"),
    ] {
        let deadline = json!({ "type": "soft", "window": window, "start": start });
        let task = bob
            .ok(
                &mut server,
                "POST",
                "/api/v1/tasks",
                Some(json!({ "title": window, "deadline": deadline })),
                StatusCode::CREATED,
            )
            .await;
        assert_eq!(task["deadline"], deadline, "{window}");
        assert_eq!(task["due"], due, "{window}");
    }
}

#[cot::test]
async fn weeks_start_on_monday_and_months_on_the_first() {
    let mut server = TestServer::new(NOW).await;
    let mut bob = server.user("bob").await;

    for (window, start) in [("week", "2026-11-03"), ("month", "2026-11-02")] {
        let (status, body) = bob
            .post(
                &mut server,
                "/api/v1/tasks",
                json!({
                    "title": "x",
                    "deadline": { "type": "soft", "window": window, "start": start },
                }),
            )
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{window}: {body}");
    }
}

#[cot::test]
async fn deadlines_can_change_between_hard_and_soft() {
    let mut server = TestServer::new(NOW).await;
    let mut bob = server.user("bob").await;
    let task = bob
        .ok(
            &mut server,
            "POST",
            "/api/v1/tasks",
            Some(json!({
                "title": "Essay",
                "deadline": { "type": "soft", "window": "week", "start": "2026-11-02" },
            })),
            StatusCode::CREATED,
        )
        .await;
    let path = format!("/api/v1/tasks/{}", task["id"]);

    let hard = json!({ "type": "hard", "date": "2026-11-05" });
    let task = bob
        .ok(
            &mut server,
            "PATCH",
            &path,
            Some(json!({ "deadline": hard })),
            StatusCode::OK,
        )
        .await;
    assert_eq!(task["deadline"], hard);
    assert_eq!(task["due"], "2026-11-05");

    let task = bob
        .ok(
            &mut server,
            "PATCH",
            &path,
            Some(json!({ "deadline": null })),
            StatusCode::OK,
        )
        .await;
    assert_eq!(task["deadline"], Value::Null);
    assert_eq!(task["due"], Value::Null);
}

#[cot::test]
async fn a_task_cant_start_after_its_deadline() {
    let mut server = TestServer::new(NOW).await;
    let mut bob = server.user("bob").await;

    let (status, body) = bob
        .post(
            &mut server,
            "/api/v1/tasks",
            json!({
                "title": "x",
                "start_date": "2026-11-09",
                "deadline": { "type": "soft", "window": "week", "start": "2026-11-02" },
            }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");

    // the last day of the window is still fine
    let task = bob
        .ok(
            &mut server,
            "POST",
            "/api/v1/tasks",
            Some(json!({
                "title": "x",
                "start_date": "2026-11-08",
                "deadline": { "type": "soft", "window": "week", "start": "2026-11-02" },
            })),
            StatusCode::CREATED,
        )
        .await;

    let (status, body) = bob
        .patch(
            &mut server,
            &format!("/api/v1/tasks/{}", task["id"]),
            json!({ "deadline": { "type": "hard", "date": "2026-11-07" } }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");

    let task = bob
        .ok(
            &mut server,
            "PATCH",
            &format!("/api/v1/tasks/{}", task["id"]),
            Some(json!({ "start_date": null })),
            StatusCode::OK,
        )
        .await;
    assert_eq!(task["start_date"], Value::Null);
}

#[cot::test]
async fn all_lists_tasks_that_havent_started_yet() {
    let mut server = TestServer::new(NOW).await;
    let mut bob = server.user("bob").await;
    let task = bob
        .ok(
            &mut server,
            "POST",
            "/api/v1/tasks",
            Some(json!({ "title": "Later", "start_date": "2026-12-01" })),
            StatusCode::CREATED,
        )
        .await;
    let tasks = format!("/api/v1/categories/{}/tasks", task["category_id"]);

    let all = bob
        .ok(
            &mut server,
            "GET",
            &format!("{tasks}?state=all"),
            None,
            StatusCode::OK,
        )
        .await;
    assert_eq!(all.as_array().unwrap().len(), 1);
    let open = bob
        .ok(&mut server, "GET", &tasks, None, StatusCode::OK)
        .await;
    assert!(open.as_array().unwrap().is_empty());
}
