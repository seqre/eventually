//! A task's description: notes in Markdown, kept as written, found by search and copied to the
//! next occurrence of a recurring task (T17).

mod common;

use common::{Session, TestServer};
use cot::StatusCode;
use serde_json::{Value, json};

const NOW: &str = "2026-11-14T09:00:00Z";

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

async fn edit(server: &mut TestServer, user: &mut Session, task: &Value, body: Value) -> Value {
    send(
        server,
        user,
        "PATCH",
        &format!("/api/v1/tasks/{}", task["id"]),
        Some(body),
        StatusCode::OK,
    )
    .await
}

/// The titles of what a search finds.
async fn search(server: &mut TestServer, user: &mut Session, words: &str) -> Vec<String> {
    send(
        server,
        user,
        "GET",
        &format!("/api/v1/search?q={words}"),
        None,
        StatusCode::OK,
    )
    .await["tasks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|task| task["title"].as_str().unwrap().to_owned())
        .collect()
}

#[cot::test]
async fn a_description_is_kept_as_written_and_can_be_changed_or_removed() {
    let mut server = TestServer::new(NOW).await;
    let mut anna = server.user("anna").await;

    let plain = create(&mut server, &mut anna, json!({ "title": "Call the bank" })).await;
    assert_eq!(plain["description"], Value::Null);

    // the blank lines around it go, the indent of its first line and the Markdown stay
    let hall = create(
        &mut server,
        &mut anna,
        json!({
            "title": "Paint the hall",
            "description": "\n  \n    two tins\n\n- **matte** white\n- [shop](https://example.com)\n\n",
        }),
    )
    .await;
    assert_eq!(
        hall["description"],
        "    two tins\n\n- **matte** white\n- [shop](https://example.com)"
    );

    let edited = edit(
        &mut server,
        &mut anna,
        &hall,
        json!({ "description": "Ask Ben about the ladder" }),
    )
    .await;
    assert_eq!(edited["description"], "Ask Ben about the ladder");
    assert_eq!(edited["title"], "Paint the hall");

    // other changes leave it as it is
    let renamed = edit(
        &mut server,
        &mut anna,
        &hall,
        json!({ "title": "Paint the hallway" }),
    )
    .await;
    assert_eq!(renamed["description"], "Ask Ben about the ladder");

    // a blank one is none, and so is null
    let blank = edit(
        &mut server,
        &mut anna,
        &hall,
        json!({ "description": " \n " }),
    )
    .await;
    assert_eq!(blank["description"], Value::Null);
    edit(
        &mut server,
        &mut anna,
        &hall,
        json!({ "description": "again" }),
    )
    .await;
    let removed = edit(
        &mut server,
        &mut anna,
        &hall,
        json!({ "description": null }),
    )
    .await;
    assert_eq!(removed["description"], Value::Null);

    // the history has the change like any other field
    let history = send(
        &mut server,
        &mut anna,
        "GET",
        &format!("/api/v1/tasks/{}/history", hall["id"]),
        None,
        StatusCode::OK,
    )
    .await;
    let fields: Vec<&str> = history["entries"][0]["changes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|change| change["field"].as_str().unwrap())
        .collect();
    assert_eq!(fields, ["description"]);
}

#[cot::test]
async fn a_description_has_a_limit() {
    let mut server = TestServer::new(NOW).await;
    let mut anna = server.user("anna").await;

    let long = "é".repeat(20_000);
    let task = create(
        &mut server,
        &mut anna,
        json!({ "title": "Write it all down", "description": long }),
    )
    .await;
    assert_eq!(task["description"], long.as_str());

    let (status, problem) = anna
        .patch(
            &mut server,
            &format!("/api/v1/tasks/{}", task["id"]),
            json!({ "description": format!("{long}!") }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(
        problem["detail"],
        "a description can be at most 20000 characters long"
    );
}

#[cot::test]
async fn a_search_finds_words_in_the_description() {
    let mut server = TestServer::new(NOW).await;
    let mut anna = server.user("anna").await;
    let hall = create(
        &mut server,
        &mut anna,
        json!({ "title": "Paint the hall", "description": "Buy **matte** white, two tins" }),
    )
    .await;
    create(
        &mut server,
        &mut anna,
        json!({ "title": "Paint the fence" }),
    )
    .await;

    assert_eq!(
        search(&mut server, &mut anna, "matte").await,
        ["Paint the hall"]
    );
    // the words can be in either
    assert_eq!(
        search(&mut server, &mut anna, "paint%20tins").await,
        ["Paint the hall"]
    );

    edit(
        &mut server,
        &mut anna,
        &hall,
        json!({ "description": "Gloss, one tin" }),
    )
    .await;
    assert!(search(&mut server, &mut anna, "matte").await.is_empty());
    assert_eq!(
        search(&mut server, &mut anna, "gloss").await,
        ["Paint the hall"]
    );
}

#[cot::test]
async fn the_next_occurrence_keeps_the_description() {
    let mut server = TestServer::new(NOW).await;
    let mut anna = server.user("anna").await;
    let plants = create(
        &mut server,
        &mut anna,
        json!({
            "title": "Water the plants",
            "description": "The fern only needs half a can",
            "recurrence": {
                "schedule": { "type": "after", "count": 5, "unit": "days" },
                "keep_assignee": false,
            },
        }),
    )
    .await;

    let done = send(
        &mut server,
        &mut anna,
        "POST",
        &format!("/api/v1/tasks/{}/complete", plants["id"]),
        None,
        StatusCode::OK,
    )
    .await;
    let next = send(
        &mut server,
        &mut anna,
        "GET",
        &format!("/api/v1/tasks/{}", done["recurrence"]["next_id"]),
        None,
        StatusCode::OK,
    )
    .await;
    assert_eq!(next["description"], "The fern only needs half a can");
}
