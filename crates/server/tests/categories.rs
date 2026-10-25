//! Nested categories, the Inbox and deleting categories with tasks (C1–C3, K7).

mod common;

use common::{Session, TestServer};
use cot::StatusCode;
use serde_json::{Value, json};

const NOW: &str = "2026-10-25T12:00:00Z";

async fn create(
    server: &mut TestServer,
    user: &mut Session,
    name: &str,
    parent: Option<&Value>,
) -> Value {
    user.ok(
        server,
        "POST",
        "/api/v1/categories",
        Some(json!({ "name": name, "parent_id": parent.map(|parent| &parent["id"]) })),
        StatusCode::CREATED,
    )
    .await
}

async fn add_task(
    server: &mut TestServer,
    user: &mut Session,
    title: &str,
    category: &Value,
) -> Value {
    user.ok(
        server,
        "POST",
        "/api/v1/tasks",
        Some(json!({ "title": title, "category_id": category["id"] })),
        StatusCode::CREATED,
    )
    .await
}

async fn inbox(server: &mut TestServer, user: &mut Session) -> Value {
    let categories = user
        .ok(server, "GET", "/api/v1/categories", None, StatusCode::OK)
        .await;
    categories[0].clone()
}

#[cot::test]
async fn categories_nest_to_any_depth() {
    let mut server = TestServer::new(NOW).await;
    let mut bob = server.user("bob").await;

    let mut parent = create(&mut server, &mut bob, "Level 0", None).await;
    for level in 1..5 {
        let child = create(
            &mut server,
            &mut bob,
            &format!("Level {level}"),
            Some(&parent),
        )
        .await;
        assert_eq!(child["parent_id"], parent["id"]);
        parent = child;
    }

    let categories = bob
        .ok(
            &mut server,
            "GET",
            "/api/v1/categories",
            None,
            StatusCode::OK,
        )
        .await;
    assert_eq!(categories.as_array().unwrap().len(), 6);
}

#[cot::test]
async fn categories_can_be_renamed_and_moved() {
    let mut server = TestServer::new(NOW).await;
    let mut bob = server.user("bob").await;
    let university = create(&mut server, &mut bob, "University", None).await;
    let course = create(&mut server, &mut bob, "Course X", Some(&university)).await;
    let path = format!("/api/v1/categories/{}", course["id"]);

    let renamed = bob
        .ok(
            &mut server,
            "PATCH",
            &path,
            Some(json!({ "name": "Course Y" })),
            StatusCode::OK,
        )
        .await;
    assert_eq!(renamed["name"], "Course Y");
    assert_eq!(renamed["parent_id"], university["id"]);

    let moved = bob
        .ok(
            &mut server,
            "PATCH",
            &path,
            Some(json!({ "parent_id": null })),
            StatusCode::OK,
        )
        .await;
    assert_eq!(moved["parent_id"], Value::Null);

    // a category can't move into itself or what's inside it
    let (status, _) = bob
        .patch(
            &mut server,
            &format!("/api/v1/categories/{}", university["id"]),
            json!({ "parent_id": university["id"] }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    bob.ok(
        &mut server,
        "PATCH",
        &path,
        Some(json!({ "parent_id": university["id"] })),
        StatusCode::OK,
    )
    .await;
    let (status, problem) = bob
        .patch(
            &mut server,
            &format!("/api/v1/categories/{}", university["id"]),
            json!({ "parent_id": course["id"] }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{problem}");
}

#[cot::test]
async fn the_inbox_stays_as_it_is() {
    let mut server = TestServer::new(NOW).await;
    let mut bob = server.user("bob").await;
    let inbox = inbox(&mut server, &mut bob).await;
    let path = format!("/api/v1/categories/{}", inbox["id"]);

    let (status, _) = bob
        .patch(&mut server, &path, json!({ "name": "Stuff" }))
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    let (status, _) = bob.delete(&mut server, &path).await;
    assert_eq!(status, StatusCode::CONFLICT);
    let (status, _) = bob
        .post(
            &mut server,
            "/api/v1/categories",
            json!({ "name": "Nested", "parent_id": inbox["id"] }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[cot::test]
async fn deleting_a_category_with_tasks_asks_what_to_do() {
    let mut server = TestServer::new(NOW).await;
    let mut bob = server.user("bob").await;
    let university = create(&mut server, &mut bob, "University", None).await;
    let course = create(&mut server, &mut bob, "Course X", Some(&university)).await;
    add_task(&mut server, &mut bob, "Read chapter 3", &course).await;
    let path = format!("/api/v1/categories/{}", university["id"]);

    // the tasks of sub-categories count, too
    let (status, problem) = bob.delete(&mut server, &path).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert!(
        problem["detail"].as_str().unwrap().contains("1 tasks"),
        "{problem}"
    );

    // nothing was deleted
    bob.ok(&mut server, "GET", &path, None, StatusCode::OK)
        .await;
}

#[cot::test]
async fn deleting_a_category_can_delete_its_tasks() {
    let mut server = TestServer::new(NOW).await;
    let mut bob = server.user("bob").await;
    let university = create(&mut server, &mut bob, "University", None).await;
    let course = create(&mut server, &mut bob, "Course X", Some(&university)).await;
    let task = add_task(&mut server, &mut bob, "Read chapter 3", &course).await;

    bob.ok(
        &mut server,
        "DELETE",
        &format!("/api/v1/categories/{}?tasks=delete", university["id"]),
        None,
        StatusCode::NO_CONTENT,
    )
    .await;

    let (status, _) = bob
        .get(&mut server, &format!("/api/v1/tasks/{}", task["id"]))
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = bob
        .get(&mut server, &format!("/api/v1/categories/{}", course["id"]))
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let events = eventually::events::all(server.client.context().database())
        .await
        .unwrap();
    let actions: Vec<&str> = events
        .iter()
        .rev()
        .take(3)
        .map(|event| event.action.as_str())
        .collect();
    assert_eq!(
        actions,
        ["category.deleted", "category.deleted", "task.deleted"]
    );
}

#[cot::test]
async fn deleting_a_category_can_move_its_tasks() {
    let mut server = TestServer::new(NOW).await;
    let mut bob = server.user("bob").await;
    let inbox = inbox(&mut server, &mut bob).await;
    let university = create(&mut server, &mut bob, "University", None).await;
    let course = create(&mut server, &mut bob, "Course X", Some(&university)).await;
    let task = add_task(&mut server, &mut bob, "Read chapter 3", &course).await;
    let path = format!("/api/v1/categories/{}", university["id"]);

    // not into a category that is deleted, too
    let (status, _) = bob
        .delete(
            &mut server,
            &format!("{path}?tasks=move&move_to={}", course["id"]),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    bob.ok(
        &mut server,
        "DELETE",
        &format!("{path}?tasks=move&move_to={}", inbox["id"]),
        None,
        StatusCode::NO_CONTENT,
    )
    .await;

    let moved = bob
        .ok(
            &mut server,
            "GET",
            &format!("/api/v1/tasks/{}", task["id"]),
            None,
            StatusCode::OK,
        )
        .await;
    assert_eq!(moved["category_id"], inbox["id"]);
}

#[cot::test]
async fn categories_are_private() {
    let mut server = TestServer::new(NOW).await;
    let mut bob = server.user("bob").await;
    let mut alice = server.user("alice").await;
    let private = create(&mut server, &mut bob, "Private", None).await;
    add_task(&mut server, &mut bob, "Secret", &private).await;

    for path in [
        format!("/api/v1/categories/{}", private["id"]),
        format!("/api/v1/categories/{}/tasks", private["id"]),
    ] {
        let (status, _) = alice.get(&mut server, &path).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{path}");
    }
    let (status, _) = alice
        .post(
            &mut server,
            "/api/v1/tasks",
            json!({ "title": "Intrude", "category_id": private["id"] }),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = alice
        .delete(
            &mut server,
            &format!("/api/v1/categories/{}?tasks=delete", private["id"]),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let categories = alice
        .ok(
            &mut server,
            "GET",
            "/api/v1/categories",
            None,
            StatusCode::OK,
        )
        .await;
    assert_eq!(
        categories.as_array().unwrap().len(),
        1,
        "only Alice's Inbox: {categories}"
    );
}
