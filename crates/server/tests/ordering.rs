//! Relative ordering: the three sections of a category's list, and one ordered list with ties for
//! tasks without a deadline (C4, O1, O2, O4).
//!
//! The M3a scenario (docs/MILESTONES.md): through the API, tasks are put into an order, two of
//! them are tied, the order stays the same across requests, and giving one of them a deadline
//! moves it to the deadline section.

mod common;

use common::{Session, TestServer};
use cot::StatusCode;
use serde_json::{Value, json};

const NOW: &str = "2026-10-28T10:00:00Z";

async fn category(server: &mut TestServer, user: &mut Session, name: &str) -> Value {
    user.ok(
        server,
        "POST",
        "/api/v1/categories",
        Some(json!({ "name": name })),
        StatusCode::CREATED,
    )
    .await
}

async fn task(server: &mut TestServer, user: &mut Session, category: &Value, body: Value) -> Value {
    let mut body = body;
    body["category_id"] = category["id"].clone();
    user.ok(
        server,
        "POST",
        "/api/v1/tasks",
        Some(body),
        StatusCode::CREATED,
    )
    .await
}

async fn place(server: &mut TestServer, user: &mut Session, task: &Value, body: Value) -> Value {
    user.ok(
        server,
        "POST",
        &format!("/api/v1/tasks/{}/place", task["id"]),
        Some(body),
        StatusCode::OK,
    )
    .await
}

/// The category's open list, one line per task: its title, section and rank.
async fn list(server: &mut TestServer, user: &mut Session, category: &Value) -> Vec<String> {
    let tasks = user
        .ok(
            server,
            "GET",
            &format!("/api/v1/categories/{}/tasks", category["id"]),
            None,
            StatusCode::OK,
        )
        .await;
    tasks.as_array().unwrap().iter().map(line).collect()
}

fn line(task: &Value) -> String {
    let title = task["title"].as_str().unwrap();
    let section = task["section"].as_str().unwrap_or("closed");
    match task["rank"].as_u64() {
        Some(rank) => format!("{title}: {section} {rank}"),
        None => format!("{title}: {section}"),
    }
}

#[cot::test]
#[expect(
    clippy::too_many_lines,
    reason = "the scenario reads best in one piece"
)]
async fn scenario() {
    let mut server = TestServer::new(NOW).await;
    let mut bob = server.user("bob").await;
    let earlier_events = eventually::events::all(server.client.context().database())
        .await
        .unwrap()
        .len();
    let house = category(&mut server, &mut bob, "House").await;

    // new tasks without a deadline wait in Unranked, longest waiting first
    let tap = task(
        &mut server,
        &mut bob,
        &house,
        json!({ "title": "Fix the tap" }),
    )
    .await;
    let windows = task(
        &mut server,
        &mut bob,
        &house,
        json!({ "title": "Clean the windows" }),
    )
    .await;
    let garage = task(
        &mut server,
        &mut bob,
        &house,
        json!({ "title": "Sort the garage" }),
    )
    .await;
    let fence = task(
        &mut server,
        &mut bob,
        &house,
        json!({ "title": "Paint the fence" }),
    )
    .await;
    assert_eq!(
        (&tap["section"], &tap["rank"]),
        (&json!("unranked"), &Value::Null)
    );
    task(
        &mut server,
        &mut bob,
        &house,
        json!({ "title": "Pay the bills", "deadline": { "type": "hard", "date": "2026-11-10" } }),
    )
    .await;
    task(
        &mut server,
        &mut bob,
        &house,
        json!({ "title": "Book the plumber", "deadline": { "type": "hard", "date": "2026-11-02" } }),
    )
    .await;
    assert_eq!(
        list(&mut server, &mut bob, &house).await,
        [
            "Book the plumber: deadline",
            "Pay the bills: deadline",
            "Fix the tap: unranked",
            "Clean the windows: unranked",
            "Sort the garage: unranked",
            "Paint the fence: unranked",
        ]
    );

    // put into an order: the garage, then the tap tied with the fence, then the windows
    let placed = place(&mut server, &mut bob, &tap, json!({ "type": "first" })).await;
    assert_eq!(
        (&placed["section"], &placed["rank"]),
        (&json!("ordered"), &json!(1))
    );
    place(
        &mut server,
        &mut bob,
        &windows,
        json!({ "type": "after", "task_id": tap["id"] }),
    )
    .await;
    place(
        &mut server,
        &mut bob,
        &garage,
        json!({ "type": "before", "task_id": tap["id"] }),
    )
    .await;
    let tied = place(
        &mut server,
        &mut bob,
        &fence,
        json!({ "type": "tie_with", "task_id": tap["id"] }),
    )
    .await;
    assert_eq!(tied["rank"], 2);
    let ordered = [
        "Book the plumber: deadline",
        "Pay the bills: deadline",
        "Sort the garage: ordered 1",
        "Fix the tap: ordered 2",
        "Paint the fence: ordered 2",
        "Clean the windows: ordered 3",
    ];
    assert_eq!(list(&mut server, &mut bob, &house).await, ordered);

    // the same across requests, and for a single task
    assert_eq!(list(&mut server, &mut bob, &house).await, ordered);
    let (_, fence_now) = bob
        .get(&mut server, &format!("/api/v1/tasks/{}", fence["id"]))
        .await;
    assert_eq!(fence_now["rank"], 2);

    // a deadline takes the fence out of the order, so the tap is on its own at 2
    let with_deadline = bob
        .ok(
            &mut server,
            "PATCH",
            &format!("/api/v1/tasks/{}", fence["id"]),
            Some(json!({ "deadline": { "type": "hard", "date": "2026-11-05" } })),
            StatusCode::OK,
        )
        .await;
    assert_eq!(
        (&with_deadline["section"], &with_deadline["rank"]),
        (&json!("deadline"), &Value::Null)
    );
    assert_eq!(
        list(&mut server, &mut bob, &house).await,
        [
            "Book the plumber: deadline",
            "Paint the fence: deadline",
            "Pay the bills: deadline",
            "Sort the garage: ordered 1",
            "Fix the tap: ordered 2",
            "Clean the windows: ordered 3",
        ]
    );

    // removing it again puts the fence into Unranked, not back next to the tap
    bob.ok(
        &mut server,
        "PATCH",
        &format!("/api/v1/tasks/{}", fence["id"]),
        Some(json!({ "deadline": null })),
        StatusCode::OK,
    )
    .await;
    assert_eq!(
        list(&mut server, &mut bob, &house).await.last().unwrap(),
        "Paint the fence: unranked"
    );

    // every placement is in the event stream
    let events = eventually::events::all(server.client.context().database())
        .await
        .unwrap();
    let actions: Vec<&str> = events[earlier_events..]
        .iter()
        .map(|event| event.action.as_str())
        .filter(|action| *action != "task.created")
        .collect();
    assert_eq!(
        actions,
        [
            "category.created",
            "task.placed",
            "task.placed",
            "task.placed",
            "task.placed",
            "task.updated",
            "task.updated",
        ]
    );
    let tie = events
        .iter()
        .filter(|event| event.action == "task.placed")
        .nth(3)
        .unwrap();
    let before: Value = serde_json::from_str(tie.before.as_deref().unwrap()).unwrap();
    let after: Value = serde_json::from_str(tie.after.as_deref().unwrap()).unwrap();
    assert_eq!(
        (&before["section"], &before["rank"]),
        (&json!("unranked"), &Value::Null)
    );
    assert_eq!(
        (&after["section"], &after["rank"]),
        (&json!("ordered"), &json!(2))
    );
}

#[cot::test]
async fn only_open_tasks_without_a_deadline_are_placed() {
    let mut server = TestServer::new(NOW).await;
    let mut bob = server.user("bob").await;
    let mut alice = server.user("alice").await;
    let house = category(&mut server, &mut bob, "House").await;
    let garden = category(&mut server, &mut bob, "Garden").await;
    let placed = task(&mut server, &mut bob, &house, json!({ "title": "Placed" })).await;
    place(&mut server, &mut bob, &placed, json!({ "type": "first" })).await;
    let unranked = task(
        &mut server,
        &mut bob,
        &house,
        json!({ "title": "Unranked" }),
    )
    .await;
    let due = task(
        &mut server,
        &mut bob,
        &house,
        json!({ "title": "Due", "deadline": { "type": "hard", "date": "2026-11-02" } }),
    )
    .await;
    let elsewhere = task(
        &mut server,
        &mut bob,
        &garden,
        json!({ "title": "Elsewhere" }),
    )
    .await;
    place(
        &mut server,
        &mut bob,
        &elsewhere,
        json!({ "type": "first" }),
    )
    .await;
    let closed = task(&mut server, &mut bob, &house, json!({ "title": "Closed" })).await;
    let complete = format!("/api/v1/tasks/{}/complete", closed["id"]);
    let (_, completed) = bob.request(&mut server, "POST", &complete, None).await;
    assert_eq!(completed["state"], "completed");
    assert_eq!(
        (&completed["section"], &completed["rank"]),
        (&Value::Null, &Value::Null)
    );
    let alices = category(&mut server, &mut alice, "Alice's").await;
    let hers = task(&mut server, &mut alice, &alices, json!({ "title": "Hers" })).await;
    place(&mut server, &mut alice, &hers, json!({ "type": "first" })).await;

    let path = |task: &Value| format!("/api/v1/tasks/{}/place", task["id"]);
    let cases = [
        (&due, json!({ "type": "first" }), StatusCode::CONFLICT),
        (&closed, json!({ "type": "first" }), StatusCode::CONFLICT),
        (
            &unranked,
            json!({ "type": "before", "task_id": unranked["id"] }),
            StatusCode::BAD_REQUEST,
        ),
        (
            &unranked,
            json!({ "type": "after", "task_id": due["id"] }),
            StatusCode::BAD_REQUEST,
        ),
        (
            &unranked,
            json!({ "type": "tie_with", "task_id": elsewhere["id"] }),
            StatusCode::BAD_REQUEST,
        ),
        (
            &placed,
            json!({ "type": "before", "task_id": unranked["id"] }),
            StatusCode::BAD_REQUEST,
        ),
        (
            &unranked,
            json!({ "type": "after", "task_id": hers["id"] }),
            StatusCode::NOT_FOUND,
        ),
        (
            &unranked,
            json!({ "type": "after", "task_id": 999_999 }),
            StatusCode::NOT_FOUND,
        ),
        (&hers, json!({ "type": "first" }), StatusCode::NOT_FOUND),
        (
            &unranked,
            json!({ "type": "sideways" }),
            StatusCode::BAD_REQUEST,
        ),
    ];
    for (task, body, expected) in cases {
        let (status, problem) = bob.post(&mut server, &path(task), body.clone()).await;
        assert_eq!(status, expected, "{body}: {problem}");
    }
    assert_eq!(
        list(&mut server, &mut bob, &house).await,
        ["Due: deadline", "Placed: ordered 1", "Unranked: unranked"]
    );
}

#[cot::test]
async fn unranked_tasks_wait_longest_first() {
    let mut server = TestServer::new(NOW).await;
    let mut bob = server.user("bob").await;
    let house = category(&mut server, &mut bob, "House").await;
    let garden = category(&mut server, &mut bob, "Garden").await;
    let first = task(&mut server, &mut bob, &house, json!({ "title": "First" })).await;
    task(&mut server, &mut bob, &house, json!({ "title": "Second" })).await;
    let moved = task(&mut server, &mut bob, &garden, json!({ "title": "Moved" })).await;
    place(&mut server, &mut bob, &moved, json!({ "type": "first" })).await;

    // sent back to Unranked by hand, the first task now waits behind the second
    server.clock.advance(jiff::SignedDuration::from_mins(1));
    place(&mut server, &mut bob, &first, json!({ "type": "first" })).await;
    let back = place(&mut server, &mut bob, &first, json!({ "type": "unranked" })).await;
    assert_eq!(
        (&back["section"], &back["rank"]),
        (&json!("unranked"), &Value::Null)
    );

    // a placed task moved to another category starts in its Unranked, behind the ones there
    server.clock.advance(jiff::SignedDuration::from_mins(1));
    let arrived = bob
        .ok(
            &mut server,
            "PATCH",
            &format!("/api/v1/tasks/{}", moved["id"]),
            Some(json!({ "category_id": house["id"] })),
            StatusCode::OK,
        )
        .await;
    assert_eq!(arrived["section"], "unranked");

    // and so do the tasks of a deleted category that move here
    let weeds = task(&mut server, &mut bob, &garden, json!({ "title": "Weeds" })).await;
    place(&mut server, &mut bob, &weeds, json!({ "type": "first" })).await;
    bob.ok(
        &mut server,
        "DELETE",
        &format!(
            "/api/v1/categories/{}?tasks=move&move_to={}",
            garden["id"], house["id"]
        ),
        None,
        StatusCode::NO_CONTENT,
    )
    .await;
    assert_eq!(
        list(&mut server, &mut bob, &house).await,
        [
            "Second: unranked",
            "First: unranked",
            "Moved: unranked",
            "Weeds: unranked"
        ]
    );
}

#[cot::test]
async fn placing_a_task_where_it_already_is_changes_nothing() {
    let mut server = TestServer::new(NOW).await;
    let mut bob = server.user("bob").await;
    let house = category(&mut server, &mut bob, "House").await;
    let a = task(&mut server, &mut bob, &house, json!({ "title": "A" })).await;
    let b = task(&mut server, &mut bob, &house, json!({ "title": "B" })).await;
    place(&mut server, &mut bob, &a, json!({ "type": "first" })).await;
    place(
        &mut server,
        &mut bob,
        &b,
        json!({ "type": "tie_with", "task_id": a["id"] }),
    )
    .await;
    let before = placements(&server).await;

    place(
        &mut server,
        &mut bob,
        &b,
        json!({ "type": "tie_with", "task_id": a["id"] }),
    )
    .await;
    place(&mut server, &mut bob, &a, json!({ "type": "unranked" })).await;
    place(&mut server, &mut bob, &a, json!({ "type": "unranked" })).await;
    place(
        &mut server,
        &mut bob,
        &a,
        json!({ "type": "after", "task_id": b["id"] }),
    )
    .await;
    place(
        &mut server,
        &mut bob,
        &a,
        json!({ "type": "after", "task_id": b["id"] }),
    )
    .await;
    place(&mut server, &mut bob, &b, json!({ "type": "first" })).await;
    assert_eq!(placements(&server).await, before + 2);
    assert_eq!(
        list(&mut server, &mut bob, &house).await,
        ["B: ordered 1", "A: ordered 2"]
    );
}

async fn placements(server: &TestServer) -> usize {
    eventually::events::all(server.client.context().database())
        .await
        .unwrap()
        .iter()
        .filter(|event| event.action == "task.placed")
        .count()
}

#[cot::test]
async fn tasks_that_havent_started_keep_their_place() {
    let mut server = TestServer::new(NOW).await;
    let mut bob = server.user("bob").await;
    let house = category(&mut server, &mut bob, "House").await;
    let now = task(&mut server, &mut bob, &house, json!({ "title": "Now" })).await;
    let later = task(&mut server, &mut bob, &house, json!({ "title": "Later" })).await;
    let last = task(&mut server, &mut bob, &house, json!({ "title": "Last" })).await;
    place(&mut server, &mut bob, &now, json!({ "type": "first" })).await;
    place(
        &mut server,
        &mut bob,
        &later,
        json!({ "type": "after", "task_id": now["id"] }),
    )
    .await;
    place(
        &mut server,
        &mut bob,
        &last,
        json!({ "type": "after", "task_id": later["id"] }),
    )
    .await;
    bob.ok(
        &mut server,
        "PATCH",
        &format!("/api/v1/tasks/{}", later["id"]),
        Some(json!({ "start_date": "2026-11-02" })),
        StatusCode::OK,
    )
    .await;

    assert_eq!(
        list(&mut server, &mut bob, &house).await,
        ["Now: ordered 1", "Last: ordered 3"]
    );
    server.clock.set("2026-11-02T10:00:00Z".parse().unwrap());
    assert_eq!(
        list(&mut server, &mut bob, &house).await,
        ["Now: ordered 1", "Later: ordered 2", "Last: ordered 3"]
    );
}
