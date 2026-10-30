//! The history of changes (H1, H2).
//!
//! The M12a scenario (docs/MILESTONES.md), its history part: through the API, a member reads a
//! shared category's history and sees who completed what.

mod common;

use common::{Session, TestServer};
use cot::StatusCode;
use serde_json::{Value, json};

const NOW: &str = "2026-10-30T09:00:00Z";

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

async fn post(server: &mut TestServer, user: &mut Session, path: &str, body: Value) -> Value {
    send(server, user, "POST", path, Some(body), StatusCode::CREATED).await
}

async fn category(server: &mut TestServer, user: &mut Session, name: &str) -> i64 {
    post(server, user, "/api/v1/categories", json!({ "name": name })).await["id"]
        .as_i64()
        .unwrap()
}

async fn task(server: &mut TestServer, user: &mut Session, category: i64, title: &str) -> i64 {
    post(
        server,
        user,
        "/api/v1/tasks",
        json!({ "title": title, "category_id": category }),
    )
    .await["id"]
        .as_i64()
        .unwrap()
}

async fn share(server: &mut TestServer, owner: &mut Session, category: i64, username: &str) {
    post(
        server,
        owner,
        &format!("/api/v1/categories/{category}/members"),
        json!({ "username": username, "existing_tasks": "owner" }),
    )
    .await;
}

/// The entries of a page of history, as `action title by`, newest first.
fn lines(page: &Value) -> Vec<String> {
    page["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| {
            let by = entry["actor"]["username"].as_str().unwrap_or("server");
            let title = entry["title"].as_str().unwrap_or("-");
            format!("{} {title} by {by}", entry["action"].as_str().unwrap())
        })
        .collect()
}

/// The change of one field in an entry.
fn change<'a>(entry: &'a Value, field: &str) -> &'a Value {
    entry["changes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|change| change["field"] == field)
        .unwrap_or_else(|| panic!("no change of {field} in {entry}"))
}

#[cot::test]
async fn a_member_reads_who_completed_what_in_a_shared_category() {
    let mut server = TestServer::new(NOW).await;
    let mut anna = server.user("anna").await;
    let mut bob = server.user("bob").await;
    let home = category(&mut server, &mut anna, "Home").await;
    share(&mut server, &mut anna, home, "bob").await;
    let gutters = task(&mut server, &mut bob, home, "Clean the gutters").await;
    let mut path = format!("/api/v1/tasks/{gutters}");
    send(
        &mut server,
        &mut anna,
        "PATCH",
        &path,
        Some(json!({ "title": "Clean the gutters and drains" })),
        StatusCode::OK,
    )
    .await;
    path.push_str("/complete");
    send(&mut server, &mut anna, "POST", &path, None, StatusCode::OK).await;

    let history = get(
        &mut server,
        &mut bob,
        &format!("/api/v1/categories/{home}/history"),
    )
    .await;
    assert_eq!(
        lines(&history),
        [
            "task.completed Clean the gutters and drains by anna",
            "task.updated Clean the gutters and drains by anna",
            "task.created Clean the gutters by bob",
            "category.member_added Home by anna",
            "category.created Home by anna",
        ]
    );
    let entries = history["entries"].as_array().unwrap();
    let completed = &entries[0];
    assert_eq!(completed["entity"], "task");
    assert_eq!(completed["entity_id"], gutters);
    assert_eq!(completed["category_id"], home);
    assert_eq!(completed["actor"]["display_name"], "anna");
    assert_eq!(change(completed, "state")["before"], "open");
    assert_eq!(change(completed, "state")["after"], "completed");
    let renamed = change(&entries[1], "title");
    assert_eq!(renamed["before"], "Clean the gutters");
    assert_eq!(renamed["after"], "Clean the gutters and drains");
    // the member added, named in the change
    assert_eq!(change(&entries[3], "username")["after"], "bob");

    // the task's own history is the same changes
    let task_history = get(
        &mut server,
        &mut bob,
        &format!("/api/v1/tasks/{gutters}/history"),
    )
    .await;
    assert_eq!(
        lines(&task_history),
        [
            "task.completed Clean the gutters and drains by anna",
            "task.updated Clean the gutters and drains by anna",
            "task.created Clean the gutters by bob",
        ]
    );
}

#[cot::test]
async fn a_task_shows_only_what_happened_where_the_reader_can_see() {
    let mut server = TestServer::new(NOW).await;
    let mut anna = server.user("anna").await;
    let mut bob = server.user("bob").await;
    let home = category(&mut server, &mut anna, "Home").await;
    share(&mut server, &mut anna, home, "bob").await;
    let private = category(&mut server, &mut bob, "Bob's things").await;
    let gift = task(&mut server, &mut bob, private, "Anna's birthday gift").await;
    let path = format!("/api/v1/tasks/{gift}");
    send(
        &mut server,
        &mut bob,
        "PATCH",
        &path,
        Some(json!({ "title": "Flowers" })),
        StatusCode::OK,
    )
    .await;
    send(
        &mut server,
        &mut bob,
        "PATCH",
        &path,
        Some(json!({ "category_id": home })),
        StatusCode::OK,
    )
    .await;

    // Anna sees the task from the move on, and not where it came from
    let history = get(&mut server, &mut anna, &format!("{path}/history")).await;
    assert_eq!(lines(&history), ["task.moved Flowers by bob"]);
    let moved = &history["entries"][0];
    assert_eq!(moved["category_id"], home);
    assert_eq!(change(moved, "category_id")["before"], Value::Null);
    assert_eq!(change(moved, "category_id")["after"], home);
    let in_home = get(
        &mut server,
        &mut anna,
        &format!("/api/v1/categories/{home}/history"),
    )
    .await;
    assert!(!lines(&in_home).iter().any(|line| line.contains("gift")));

    // Bob, who could see both, reads all of it
    let history = get(&mut server, &mut bob, &format!("{path}/history")).await;
    assert_eq!(
        lines(&history),
        [
            "task.moved Flowers by bob",
            "task.updated Flowers by bob",
            "task.created Anna's birthday gift by bob",
        ]
    );
    assert_eq!(
        change(&history["entries"][0], "category_id")["before"],
        private
    );

    // the admin reads any task's whole history, even once it's deleted
    let mut admin = server.admin().await;
    send(
        &mut server,
        &mut bob,
        "DELETE",
        &path,
        None,
        StatusCode::NO_CONTENT,
    )
    .await;
    let history = get(&mut server, &mut admin, &format!("{path}/history")).await;
    assert_eq!(
        lines(&history),
        [
            "task.deleted Flowers by bob",
            "task.moved Flowers by bob",
            "task.updated Flowers by bob",
            "task.created Anna's birthday gift by bob",
        ]
    );
    let (status, _) = anna.get(&mut server, &format!("{path}/history")).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[cot::test]
async fn a_member_who_leaves_no_longer_reads_the_history() {
    let mut server = TestServer::new(NOW).await;
    let mut anna = server.user("anna").await;
    let mut bob = server.user("bob").await;
    let mut carol = server.user("carol").await;
    let home = category(&mut server, &mut anna, "Home").await;
    let kitchen = post(
        &mut server,
        &mut anna,
        "/api/v1/categories",
        json!({ "name": "Kitchen", "parent_id": home }),
    )
    .await["id"]
        .as_i64()
        .unwrap();
    task(&mut server, &mut anna, kitchen, "Descale the kettle").await;
    // Bob joins later, and still reads what happened before
    share(&mut server, &mut anna, home, "bob").await;
    let history = get(
        &mut server,
        &mut bob,
        &format!("/api/v1/categories/{home}/history"),
    )
    .await;
    assert!(lines(&history).contains(&"task.created Descale the kettle by anna".to_owned()));

    let (status, _) = carol
        .get(&mut server, &format!("/api/v1/categories/{home}/history"))
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let bob_id = get(&mut server, &mut bob, "/api/v1/me").await["id"].clone();
    send(
        &mut server,
        &mut bob,
        "DELETE",
        &format!("/api/v1/categories/{home}/members/{bob_id}"),
        None,
        StatusCode::NO_CONTENT,
    )
    .await;
    let (status, _) = bob
        .get(&mut server, &format!("/api/v1/categories/{home}/history"))
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[cot::test]
async fn each_user_reads_the_history_of_their_own_settings() {
    let mut server = TestServer::new(NOW).await;
    let mut anna = server.user("anna").await;
    let mut bob = server.user("bob").await;
    send(
        &mut server,
        &mut anna,
        "PUT",
        "/api/v1/me/free-time",
        Some(json!({ "week": { "type": "every_day", "hours": 2 } })),
        StatusCode::OK,
    )
    .await;
    send(
        &mut server,
        &mut anna,
        "PATCH",
        "/api/v1/me",
        Some(json!({ "display_name": "Anna K." })),
        StatusCode::OK,
    )
    .await;

    let mine = get(&mut server, &mut anna, "/api/v1/me/history").await;
    let actions: Vec<&str> = mine["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| entry["action"].as_str().unwrap())
        .collect();
    assert_eq!(
        actions,
        ["user.updated", "free_time.updated", "user.created"]
    );
    assert_eq!(
        change(&mine["entries"][0], "display_name")["after"],
        "Anna K."
    );
    // the account was created by the admin
    assert_eq!(mine["entries"][2]["actor"]["username"], "admin");

    // nobody else reads them, but an admin reads everything
    let everything = get(&mut server, &mut bob, "/api/v1/history").await;
    assert!(
        !lines(&everything)
            .iter()
            .any(|line| line.contains("by anna"))
    );
    let mut admin = server.admin().await;
    let everything = get(
        &mut server,
        &mut admin,
        "/api/v1/history?action=free_time.*",
    )
    .await;
    assert_eq!(lines(&everything), ["free_time.updated - by anna"]);
}

#[cot::test]
async fn the_history_comes_in_pages() {
    let mut server = TestServer::new(NOW).await;
    let mut anna = server.user("anna").await;
    let errands = category(&mut server, &mut anna, "Errands").await;
    for n in 1..=5 {
        task(&mut server, &mut anna, errands, &format!("Errand {n}")).await;
    }
    let path = format!("/api/v1/categories/{errands}/history?limit=4");
    let first = get(&mut server, &mut anna, &path).await;
    assert_eq!(first["entries"].as_array().unwrap().len(), 4);
    assert_eq!(first["entries"][0]["title"], "Errand 5");
    let before = first["next_before"].as_i64().unwrap();
    let second = get(&mut server, &mut anna, &format!("{path}&before={before}")).await;
    assert_eq!(
        lines(&second),
        [
            "task.created Errand 1 by anna",
            "category.created Errands by anna"
        ]
    );
    assert_eq!(second["next_before"], Value::Null);
}
