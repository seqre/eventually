//! Tasks: the Inbox, deadlines, editing, moving, closing and deleting (C2, T10, T17, K1, K4, K6).

mod common;

use common::TestServer;
use cot::StatusCode;
use serde_json::{Value, json};

const NOW: &str = "2026-10-25T12:00:00Z";

#[cot::test]
async fn tasks_without_a_category_go_to_the_inbox() {
    let mut server = TestServer::new(NOW).await;
    let mut bob = server.user("bob").await;
    let categories = bob
        .ok(
            &mut server,
            "GET",
            "/api/v1/categories",
            None,
            StatusCode::OK,
        )
        .await;

    let task = bob
        .ok(
            &mut server,
            "POST",
            "/api/v1/tasks",
            Some(json!({ "title": "Renew passport" })),
            StatusCode::CREATED,
        )
        .await;

    assert_eq!(task["category_id"], categories[0]["id"]);
    assert_eq!(task["deadline"], Value::Null);
    assert_eq!(task["created"], NOW);
}

#[cot::test]
async fn tasks_can_be_edited_and_moved() {
    let mut server = TestServer::new(NOW).await;
    let mut bob = server.user("bob").await;
    let task = bob
        .ok(
            &mut server,
            "POST",
            "/api/v1/tasks",
            Some(json!({ "title": "Renew passport" })),
            StatusCode::CREATED,
        )
        .await;
    let errands = bob
        .ok(
            &mut server,
            "POST",
            "/api/v1/categories",
            Some(json!({ "name": "Errands" })),
            StatusCode::CREATED,
        )
        .await;
    let path = format!("/api/v1/tasks/{}", task["id"]);

    let deadline = json!({ "type": "hard", "date": "2026-12-01" });
    let edited = bob
        .ok(
            &mut server,
            "PATCH",
            &path,
            Some(json!({ "title": "Renew the passport", "deadline": deadline })),
            StatusCode::OK,
        )
        .await;
    assert_eq!(edited["title"], "Renew the passport");
    assert_eq!(edited["deadline"], deadline);

    let moved = bob
        .ok(
            &mut server,
            "PATCH",
            &path,
            Some(json!({ "category_id": errands["id"], "deadline": null })),
            StatusCode::OK,
        )
        .await;
    assert_eq!(moved["category_id"], errands["id"]);
    assert_eq!(moved["deadline"], Value::Null);
    assert_eq!(moved["title"], "Renew the passport");

    let events = eventually::events::all(server.client.context().database())
        .await
        .unwrap();
    let actions: Vec<&str> = events
        .iter()
        .rev()
        .take(2)
        .map(|event| event.action.as_str())
        .collect();
    assert_eq!(actions, ["task.moved", "task.updated"]);
}

#[cot::test]
async fn closed_tasks_stay_closed() {
    let mut server = TestServer::new(NOW).await;
    let mut bob = server.user("bob").await;
    let task = bob
        .ok(
            &mut server,
            "POST",
            "/api/v1/tasks",
            Some(json!({ "title": "Renew passport" })),
            StatusCode::CREATED,
        )
        .await;
    let id = &task["id"];

    bob.ok(
        &mut server,
        "POST",
        &format!("/api/v1/tasks/{id}/complete"),
        None,
        StatusCode::OK,
    )
    .await;
    for action in ["complete", "reject"] {
        let (status, problem) = bob
            .request(
                &mut server,
                "POST",
                &format!("/api/v1/tasks/{id}/{action}"),
                None,
            )
            .await;
        assert_eq!(status, StatusCode::CONFLICT);
        assert_eq!(problem["detail"], "the task is already closed");
    }

    // a closed task can still be fetched (K4)
    let fetched = bob
        .ok(
            &mut server,
            "GET",
            &format!("/api/v1/tasks/{id}"),
            None,
            StatusCode::OK,
        )
        .await;
    assert_eq!(fetched["state"], "completed");
}

#[cot::test]
async fn tasks_can_be_deleted() {
    let mut server = TestServer::new(NOW).await;
    let mut bob = server.user("bob").await;
    let task = bob
        .ok(
            &mut server,
            "POST",
            "/api/v1/tasks",
            Some(json!({ "title": "Renew passport" })),
            StatusCode::CREATED,
        )
        .await;
    let path = format!("/api/v1/tasks/{}", task["id"]);

    bob.ok(&mut server, "DELETE", &path, None, StatusCode::NO_CONTENT)
        .await;

    let (status, _) = bob.get(&mut server, &path).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let events = eventually::events::all(server.client.context().database())
        .await
        .unwrap();
    let deletion = events.last().unwrap();
    assert_eq!(deletion.action, "task.deleted");
    assert!(deletion.after.is_none());
    assert!(
        deletion
            .before
            .as_deref()
            .unwrap()
            .contains("Renew passport")
    );
}

#[cot::test]
async fn titles_cant_be_empty() {
    let mut server = TestServer::new(NOW).await;
    let mut bob = server.user("bob").await;

    let (status, problem) = bob
        .post(&mut server, "/api/v1/tasks", json!({ "title": "  " }))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(problem["detail"], "the title can't be empty");
}

#[cot::test]
async fn the_api_takes_only_json() {
    let mut server = TestServer::new(NOW).await;
    let mut bob = server.user("bob").await;

    // a form post, as a cross-site form would send it, isn't accepted even with the session
    let (status, _) = bob
        .send(
            &mut server,
            "POST",
            "/api/v1/tasks",
            Some((
                "application/x-www-form-urlencoded",
                "title=Forged".to_owned(),
            )),
        )
        .await;
    assert!(status.is_client_error(), "{status}");
    let tasks = bob
        .ok(
            &mut server,
            "GET",
            "/api/v1/categories",
            None,
            StatusCode::OK,
        )
        .await;
    let inbox = &tasks[0]["id"];
    let tasks = bob
        .ok(
            &mut server,
            "GET",
            &format!("/api/v1/categories/{inbox}/tasks"),
            None,
            StatusCode::OK,
        )
        .await;
    assert_eq!(tasks, json!([]));
}
