//! Sub-tasks (T5–T7, T16, K2, K3, P3, P7, P8).
//!
//! The M5a scenario (docs/MILESTONES.md): through the API, "Thesis" is estimated at 20 h and gets
//! two chapters of 6 h and 4 h, the parent still has 20 h remaining, a check-in on the parent is
//! refused, the chapters follow it in Next up, and completing it is refused until the chapters
//! are closed or it is closed together with them.

mod common;

use common::{Session, TestServer};
use cot::StatusCode;
use serde_json::{Value, json};

// a Wednesday, 11:00 in Warsaw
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

async fn get(server: &mut TestServer, user: &mut Session, task: &Value) -> Value {
    let path = format!("/api/v1/tasks/{}", task["id"]);
    user.ok(server, "GET", &path, None, StatusCode::OK).await
}

/// The titles of a list, in order, each with the title of its parent if it comes in the list.
async fn titles(server: &mut TestServer, user: &mut Session, path: &str) -> Vec<String> {
    let tasks = user.ok(server, "GET", path, None, StatusCode::OK).await;
    let tasks = tasks.as_array().unwrap();
    tasks
        .iter()
        .map(|task| {
            let title = task["title"].as_str().unwrap();
            match tasks
                .iter()
                .find(|parent| parent["id"] == task["parent_id"])
            {
                Some(parent) => format!("{} > {title}", parent["title"].as_str().unwrap()),
                None => title.to_owned(),
            }
        })
        .collect()
}

/// The detail of the problem a refused request reports.
async fn refused(
    server: &mut TestServer,
    user: &mut Session,
    method: &str,
    path: &str,
    body: Option<Value>,
    expected: StatusCode,
) -> String {
    let problem = user.ok(server, method, path, body, expected).await;
    problem["detail"].as_str().unwrap().to_owned()
}

async fn actions(server: &TestServer, count: usize) -> Vec<(String, i64)> {
    let events = eventually::events::all(server.client.context().database())
        .await
        .unwrap();
    let mut actions: Vec<(String, i64)> = events
        .iter()
        .rev()
        .take(count)
        .map(|event| (event.action.clone(), event.entity_id))
        .collect();
    actions.reverse();
    actions
}

#[cot::test]
#[expect(
    clippy::too_many_lines,
    reason = "the scenario reads best in one piece"
)]
async fn scenario() {
    let mut server = TestServer::new(NOW).await;
    let mut bob = server.user("bob").await;
    let university = category(&mut server, &mut bob, "University").await;
    let thesis = task(
        &mut server,
        &mut bob,
        json!({ "title": "Thesis", "effort": 20, "category_id": university["id"],
                "deadline": { "type": "hard", "date": "2026-11-20" } }),
    )
    .await;
    let chapter_1 = task(
        &mut server,
        &mut bob,
        json!({ "title": "Chapter 1", "effort": 6, "parent_id": thesis["id"] }),
    )
    .await;
    let chapter_2 = task(
        &mut server,
        &mut bob,
        json!({ "title": "Chapter 2", "effort": 4, "parent_id": thesis["id"] }),
    )
    .await;
    task(
        &mut server,
        &mut bob,
        json!({ "title": "Tax return", "effort": 3,
                "deadline": { "type": "hard", "date": "2026-11-09" } }),
    )
    .await;
    task(
        &mut server,
        &mut bob,
        json!({ "title": "Read the papers", "category_id": university["id"] }),
    )
    .await;

    // a sub-task is in its parent's category (T7)
    assert_eq!(chapter_1["category_id"], university["id"]);
    assert_eq!(chapter_1["parent_id"], thesis["id"]);

    // 6 + 4 + the 10 h not split off yet (T6)
    let parent = get(&mut server, &mut bob, &thesis).await;
    assert_eq!(parent["effort"], 20.0);
    assert_eq!(parent["remaining_effort"], 20.0);
    assert_eq!(parent["own_effort"], 20.0);
    assert_eq!(parent["sub_tasks"], 2);
    assert_eq!(parent["open_sub_tasks"], 2);

    // progress is reported on the sub-tasks (T5, T6)
    let check_ins = format!("/api/v1/tasks/{}/check-ins", thesis["id"]);
    let problem = refused(
        &mut server,
        &mut bob,
        "POST",
        &check_ins,
        Some(json!({ "duration": 1 })),
        StatusCode::CONFLICT,
    )
    .await;
    assert_eq!(
        problem,
        "a task with sub-tasks gets its progress from them; check in on a sub-task"
    );
    let path = format!("/api/v1/tasks/{}", thesis["id"]);
    refused(
        &mut server,
        &mut bob,
        "PATCH",
        &path,
        Some(json!({ "remaining_effort": 5 })),
        StatusCode::CONFLICT,
    )
    .await;

    // the chapters follow their parent, which alone is ranked (P7)
    assert_eq!(
        titles(&mut server, &mut bob, "/api/v1/next-up").await,
        [
            "Thesis",
            "Thesis > Chapter 1",
            "Thesis > Chapter 2",
            "Tax return"
        ]
    );
    let next_up = bob
        .ok(&mut server, "GET", "/api/v1/next-up", None, StatusCode::OK)
        .await;
    assert_eq!(next_up[0]["why"]["sub_task_id"], Value::Null);
    assert_eq!(next_up[1]["why"]["type"], "unranked");
    assert_eq!(
        titles(&mut server, &mut bob, "/api/v1/whenever").await,
        ["Read the papers"]
    );
    let list = format!("/api/v1/categories/{}/tasks", university["id"]);
    assert_eq!(
        titles(&mut server, &mut bob, &list).await,
        [
            "Thesis",
            "Thesis > Chapter 1",
            "Thesis > Chapter 2",
            "Read the papers"
        ]
    );

    // the chapters are ordered among themselves (O1)
    let place = format!("/api/v1/tasks/{}/place", chapter_2["id"]);
    let placed = bob
        .ok(
            &mut server,
            "POST",
            &place,
            Some(json!({ "type": "first" })),
            StatusCode::OK,
        )
        .await;
    assert_eq!(placed["section"], "ordered");
    assert_eq!(placed["rank"], 1);
    assert_eq!(
        titles(&mut server, &mut bob, "/api/v1/next-up").await,
        [
            "Thesis",
            "Thesis > Chapter 2",
            "Thesis > Chapter 1",
            "Tax return"
        ]
    );
    let papers = bob
        .ok(&mut server, "GET", "/api/v1/whenever", None, StatusCode::OK)
        .await[0]
        .clone();
    let problem = refused(
        &mut server,
        &mut bob,
        "POST",
        &format!("/api/v1/tasks/{}/place", chapter_1["id"]),
        Some(json!({ "type": "before", "task_id": papers["id"] })),
        StatusCode::BAD_REQUEST,
    )
    .await;
    assert_eq!(
        problem,
        format!(
            "task {} isn't in this task's parent's sub-tasks' order",
            papers["id"]
        )
    );

    // the parent can't be completed while its chapters are open (K2)
    let complete = format!("/api/v1/tasks/{}/complete", thesis["id"]);
    let problem = refused(
        &mut server,
        &mut bob,
        "POST",
        &complete,
        None,
        StatusCode::CONFLICT,
    )
    .await;
    assert_eq!(
        problem,
        "the task has 2 open sub-tasks, and it can be completed only once they are closed: \
         close them first, or complete them with it with `with_sub_tasks=true`"
    );

    // work on the chapters counts for the parent
    bob.ok(
        &mut server,
        "POST",
        &format!("/api/v1/tasks/{}/check-ins", chapter_2["id"]),
        Some(json!({ "duration": 1 })),
        StatusCode::CREATED,
    )
    .await;
    bob.ok(
        &mut server,
        "POST",
        &format!("/api/v1/tasks/{}/complete", chapter_1["id"]),
        None,
        StatusCode::OK,
    )
    .await;
    let parent = get(&mut server, &mut bob, &thesis).await;
    assert_eq!(parent["time_spent"], 1.0);
    assert_eq!(parent["remaining_effort"], 13.0);
    assert_eq!(parent["open_sub_tasks"], 1);

    // closing it with its sub-tasks closes the open ones the same way, deepest first (K3)
    let completed = bob
        .ok(
            &mut server,
            "POST",
            &format!("{complete}?with_sub_tasks=true"),
            None,
            StatusCode::OK,
        )
        .await;
    assert_eq!(completed["state"], "completed");
    assert_eq!(completed["open_sub_tasks"], 0);
    assert_eq!(
        get(&mut server, &mut bob, &chapter_2).await["state"],
        "completed"
    );
    assert_eq!(
        actions(&server, 2).await,
        [
            (
                "task.completed".to_owned(),
                chapter_2["id"].as_i64().unwrap()
            ),
            ("task.completed".to_owned(), thesis["id"].as_i64().unwrap()),
        ]
    );
    assert_eq!(
        titles(&mut server, &mut bob, "/api/v1/next-up").await,
        ["Tax return"]
    );
}

#[cot::test]
#[expect(
    clippy::too_many_lines,
    reason = "the scenario reads best in one piece"
)]
async fn estimates_and_deadlines_of_sub_tasks() {
    let mut server = TestServer::new(NOW).await;
    let mut bob = server.user("bob").await;
    let flat = task(
        &mut server,
        &mut bob,
        json!({ "title": "Move flat", "effort": 5 }),
    )
    .await;
    let pack = task(
        &mut server,
        &mut bob,
        json!({ "title": "Pack", "effort": 6, "parent_id": flat["id"],
                "deadline": { "type": "hard", "date": "2026-10-30" } }),
    )
    .await;
    let van = task(
        &mut server,
        &mut bob,
        json!({ "title": "Find a van", "effort": 4, "parent_id": flat["id"] }),
    )
    .await;

    // sub-tasks that add up to more than the parent's estimate replace it (T6)
    let parent = get(&mut server, &mut bob, &flat).await;
    assert_eq!(parent["effort"], 10.0);
    assert_eq!(parent["remaining_effort"], 10.0);
    assert_eq!(parent["own_effort"], 5.0);

    // a sub-task's deadline ranks its parent, which has none of its own
    assert_eq!(parent["section"], "deadline");
    let next_up = bob
        .ok(&mut server, "GET", "/api/v1/next-up", None, StatusCode::OK)
        .await;
    let titles: Vec<&str> = next_up
        .as_array()
        .unwrap()
        .iter()
        .map(|task| task["title"].as_str().unwrap())
        .collect();
    assert_eq!(titles, ["Move flat", "Pack", "Find a van"]);
    assert_eq!(next_up[0]["why"]["sub_task_id"], pack["id"]);
    assert_eq!(next_up[0]["why"]["urgency"]["remaining"], 6.0);
    assert_eq!(next_up[1]["why"]["sub_task_id"], Value::Null);
    let whenever = bob
        .ok(&mut server, "GET", "/api/v1/whenever", None, StatusCode::OK)
        .await;
    assert_eq!(whenever, json!([]));
    // while it is ranked by a sub-task's deadline, it isn't in the order
    refused(
        &mut server,
        &mut bob,
        "POST",
        &format!("/api/v1/tasks/{}/place", flat["id"]),
        Some(json!({ "type": "first" })),
        StatusCode::CONFLICT,
    )
    .await;

    // a rejected sub-task's estimate no longer counts
    bob.ok(
        &mut server,
        "POST",
        &format!("/api/v1/tasks/{}/reject", van["id"]),
        None,
        StatusCode::OK,
    )
    .await;
    let parent = get(&mut server, &mut bob, &flat).await;
    assert_eq!(parent["effort"], 6.0);
    assert_eq!(parent["remaining_effort"], 6.0);

    // sub-tasks of sub-tasks
    task(
        &mut server,
        &mut bob,
        json!({ "title": "Buy boxes", "effort": 0.5, "parent_id": pack["id"] }),
    )
    .await;
    let sub_tasks = format!("/api/v1/tasks/{}/sub-tasks", flat["id"]);
    let open = bob
        .ok(&mut server, "GET", &sub_tasks, None, StatusCode::OK)
        .await;
    let open: Vec<&str> = open
        .as_array()
        .unwrap()
        .iter()
        .map(|task| task["title"].as_str().unwrap())
        .collect();
    assert_eq!(open, ["Pack", "Buy boxes"]);
    let all = bob
        .ok(
            &mut server,
            "GET",
            &format!("{sub_tasks}?state=all"),
            None,
            StatusCode::OK,
        )
        .await;
    assert_eq!(all[2]["title"], "Find a van");
    assert_eq!(all[2]["state"], "rejected");

    // "I have 30 minutes": only what fits, ranked on its own when its parent doesn't fit
    let fits = bob
        .ok(
            &mut server,
            "GET",
            "/api/v1/whenever?available=0.5",
            None,
            StatusCode::OK,
        )
        .await;
    assert_eq!(fits[0]["title"], "Buy boxes");
    assert_eq!(fits[0]["parent_id"], pack["id"]);
}

#[cot::test]
#[expect(
    clippy::too_many_lines,
    reason = "the scenario reads best in one piece"
)]
async fn sub_tasks_move_with_their_parent() {
    let mut server = TestServer::new(NOW).await;
    let mut bob = server.user("bob").await;
    let home = category(&mut server, &mut bob, "Home").await;
    let garden = category(&mut server, &mut bob, "Garden").await;
    let shed = task(
        &mut server,
        &mut bob,
        json!({ "title": "Build a shed", "category_id": home["id"] }),
    )
    .await;
    let floor = task(
        &mut server,
        &mut bob,
        json!({ "title": "Lay the floor", "parent_id": shed["id"] }),
    )
    .await;
    let boards = task(
        &mut server,
        &mut bob,
        json!({ "title": "Buy boards", "parent_id": floor["id"] }),
    )
    .await;

    // a sub-task is always in its parent's category (T7)
    let problem = refused(
        &mut server,
        &mut bob,
        "POST",
        "/api/v1/tasks",
        Some(json!({ "title": "Paint it", "parent_id": shed["id"], "category_id": garden["id"] })),
        StatusCode::BAD_REQUEST,
    )
    .await;
    assert_eq!(
        problem,
        "a sub-task is always in its parent's category; leave `category_id` out"
    );
    let floor_path = format!("/api/v1/tasks/{}", floor["id"]);
    refused(
        &mut server,
        &mut bob,
        "PATCH",
        &floor_path,
        Some(json!({ "category_id": garden["id"] })),
        StatusCode::BAD_REQUEST,
    )
    .await;

    // moving the parent moves its sub-tasks at any depth (T16)
    let shed_path = format!("/api/v1/tasks/{}", shed["id"]);
    bob.ok(
        &mut server,
        "PATCH",
        &shed_path,
        Some(json!({ "category_id": garden["id"] })),
        StatusCode::OK,
    )
    .await;
    for moved in [&floor, &boards] {
        assert_eq!(
            get(&mut server, &mut bob, moved).await["category_id"],
            garden["id"]
        );
    }
    let moved: Vec<String> = actions(&server, 3)
        .await
        .into_iter()
        .map(|(action, _)| action)
        .collect();
    assert_eq!(moved, ["task.moved", "task.moved", "task.moved"]);

    // no task can be a sub-task of its own sub-task
    let problem = refused(
        &mut server,
        &mut bob,
        "PATCH",
        &shed_path,
        Some(json!({ "parent_id": boards["id"] })),
        StatusCode::BAD_REQUEST,
    )
    .await;
    assert_eq!(
        problem,
        "a task can't be a sub-task of itself or of one of its sub-tasks"
    );

    // taken out of its parent, a sub-task is a top-level task in Unranked, with its sub-tasks
    let taken_out = bob
        .ok(
            &mut server,
            "PATCH",
            &floor_path,
            Some(json!({ "parent_id": null, "category_id": home["id"] })),
            StatusCode::OK,
        )
        .await;
    assert_eq!(taken_out["parent_id"], Value::Null);
    assert_eq!(taken_out["category_id"], home["id"]);
    assert_eq!(taken_out["section"], "unranked");
    assert_eq!(taken_out["sub_tasks"], 1);
    assert_eq!(
        get(&mut server, &mut bob, &boards).await["category_id"],
        home["id"]
    );
    assert_eq!(get(&mut server, &mut bob, &shed).await["sub_tasks"], 0);

    // and a task can become a sub-task of another, in that task's category
    let made_sub_task = bob
        .ok(
            &mut server,
            "PATCH",
            &shed_path,
            Some(json!({ "parent_id": floor["id"] })),
            StatusCode::OK,
        )
        .await;
    assert_eq!(made_sub_task["parent_id"], floor["id"]);
    assert_eq!(made_sub_task["category_id"], home["id"]);

    // but not of a closed one
    bob.ok(
        &mut server,
        "POST",
        &format!("/api/v1/tasks/{}/complete?with_sub_tasks=true", floor["id"]),
        None,
        StatusCode::OK,
    )
    .await;
    let problem = refused(
        &mut server,
        &mut bob,
        "POST",
        "/api/v1/tasks",
        Some(json!({ "title": "Paint it", "parent_id": floor["id"] })),
        StatusCode::CONFLICT,
    )
    .await;
    assert_eq!(problem, "the parent task is closed");
}

#[cot::test]
async fn sub_tasks_wait_with_their_parent() {
    let mut server = TestServer::new(NOW).await;
    let mut bob = server.user("bob").await;
    let house = category(&mut server, &mut bob, "House").await;
    let list = format!("/api/v1/categories/{}/tasks", house["id"]);
    let plan = task(
        &mut server,
        &mut bob,
        json!({ "title": "Plan the move", "category_id": house["id"], "start_date": "2026-11-10" }),
    )
    .await;
    let boxes = task(
        &mut server,
        &mut bob,
        json!({ "title": "Pack boxes", "parent_id": plan["id"], "effort": 10.0,
                "deadline": { "type": "hard", "date": "2026-11-30" } }),
    )
    .await;
    // at any depth, and even with a start date of its own that has come
    task(
        &mut server,
        &mut bob,
        json!({ "title": "Buy boxes", "parent_id": boxes["id"], "start_date": "2026-10-28" }),
    )
    .await;

    for path in [
        list.as_str(),
        "/api/v1/next-up",
        "/api/v1/whenever",
        "/api/v1/quick-wins",
    ] {
        assert!(
            titles(&mut server, &mut bob, path).await.is_empty(),
            "{path} lists a task that has to wait"
        );
    }
    assert_eq!(
        titles(&mut server, &mut bob, &format!("{list}?state=upcoming")).await,
        [
            "Plan the move",
            "Plan the move > Pack boxes",
            "Pack boxes > Buy boxes"
        ]
    );
    let searched = |state: &str| format!("/api/v1/search?q=boxes&state={state}");
    let found = bob
        .ok(&mut server, "GET", &searched("open"), None, StatusCode::OK)
        .await;
    assert_eq!(found["tasks"], json!([]));
    let found = bob
        .ok(
            &mut server,
            "GET",
            &searched("upcoming"),
            None,
            StatusCode::OK,
        )
        .await;
    assert_eq!(found["tasks"].as_array().unwrap().len(), 2);

    // pacing counts the days from the parent's start date, and nothing has stalled before it
    server.clock.set("2026-11-08T10:00:00Z".parse().unwrap());
    let pacing = get(&mut server, &mut bob, &boxes).await["pacing"].clone();
    assert_eq!(pacing["days_left"], 21);
    assert_eq!(pacing["stalled"], false);

    server.clock.set("2026-11-10T10:00:00Z".parse().unwrap());
    assert_eq!(
        titles(&mut server, &mut bob, &list).await,
        [
            "Plan the move",
            "Plan the move > Pack boxes",
            "Pack boxes > Buy boxes"
        ]
    );
    let found = bob
        .ok(&mut server, "GET", &searched("open"), None, StatusCode::OK)
        .await;
    assert_eq!(found["tasks"].as_array().unwrap().len(), 2);
    assert_eq!(
        get(&mut server, &mut bob, &boxes).await["pacing"]["stalled"],
        true
    );
}

#[cot::test]
#[expect(
    clippy::too_many_lines,
    reason = "the scenario reads best in one piece"
)]
async fn closing_and_deleting_with_sub_tasks() {
    let mut server = TestServer::new(NOW).await;
    let mut bob = server.user("bob").await;
    let trip = task(&mut server, &mut bob, json!({ "title": "Plan the trip" })).await;
    let hotel = task(
        &mut server,
        &mut bob,
        json!({ "title": "Book a hotel", "parent_id": trip["id"] }),
    )
    .await;
    let train = task(
        &mut server,
        &mut bob,
        json!({ "title": "Book the train", "parent_id": trip["id"] }),
    )
    .await;
    bob.ok(
        &mut server,
        "POST",
        &format!("/api/v1/tasks/{}/complete", train["id"]),
        None,
        StatusCode::OK,
    )
    .await;

    // rejecting it with its sub-tasks rejects the open ones; the completed one stays completed
    let reject = format!("/api/v1/tasks/{}/reject", trip["id"]);
    let problem = refused(
        &mut server,
        &mut bob,
        "POST",
        &reject,
        None,
        StatusCode::CONFLICT,
    )
    .await;
    assert_eq!(
        problem,
        "the task has 1 open sub-task: reject them with it with `with_sub_tasks=true`"
    );
    bob.ok(
        &mut server,
        "POST",
        &format!("{reject}?with_sub_tasks=true"),
        None,
        StatusCode::OK,
    )
    .await;
    assert_eq!(
        get(&mut server, &mut bob, &hotel).await["state"],
        "rejected"
    );
    assert_eq!(
        get(&mut server, &mut bob, &train).await["state"],
        "completed"
    );

    // deleting it deletes its sub-tasks, open or closed, when asked to
    let path = format!("/api/v1/tasks/{}", trip["id"]);
    let problem = refused(
        &mut server,
        &mut bob,
        "DELETE",
        &path,
        None,
        StatusCode::CONFLICT,
    )
    .await;
    assert_eq!(
        problem,
        "the task has 2 sub-tasks: delete them with it with `with_sub_tasks=true`"
    );
    bob.ok(
        &mut server,
        "DELETE",
        &format!("{path}?with_sub_tasks=true"),
        None,
        StatusCode::NO_CONTENT,
    )
    .await;
    for deleted in [&trip, &hotel, &train] {
        let path = format!("/api/v1/tasks/{}", deleted["id"]);
        bob.ok(&mut server, "GET", &path, None, StatusCode::NOT_FOUND)
            .await;
    }

    // deleting a category deletes its tasks with their sub-tasks
    let errands = category(&mut server, &mut bob, "Errands").await;
    let parent = task(
        &mut server,
        &mut bob,
        json!({ "title": "Renew the passport", "category_id": errands["id"] }),
    )
    .await;
    task(
        &mut server,
        &mut bob,
        json!({ "title": "Take photos", "parent_id": parent["id"] }),
    )
    .await;
    let path = format!("/api/v1/categories/{}", errands["id"]);
    let problem = refused(
        &mut server,
        &mut bob,
        "DELETE",
        &path,
        None,
        StatusCode::CONFLICT,
    )
    .await;
    assert!(problem.starts_with("the category has 2 tasks"), "{problem}");
    bob.ok(
        &mut server,
        "DELETE",
        &format!("{path}?tasks=delete"),
        None,
        StatusCode::NO_CONTENT,
    )
    .await;
}
