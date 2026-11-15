//! Free time, ranking, Next up, Whenever and Quick wins (F1, F2, P1–P13, C5).
//!
//! The M4a scenario (docs/MILESTONES.md): through the API, with 2 h a day of free time, a 40 h
//! task due in a week ranks above a 5 min task due in two days, its explanation says why, and
//! the "I have 15 minutes" filter returns only tasks that fit.

mod common;

use common::{Session, TestServer};
use cot::StatusCode;
use serde_json::{Value, json};

// a Wednesday, 11:00 in Warsaw
const NOW: &str = "2026-10-28T10:00:00Z";

async fn category(
    server: &mut TestServer,
    user: &mut Session,
    name: &str,
    parent: Option<&Value>,
) -> Value {
    let parent_id = parent.map_or(Value::Null, |parent| parent["id"].clone());
    user.ok(
        server,
        "POST",
        "/api/v1/categories",
        Some(json!({ "name": name, "parent_id": parent_id })),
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

async fn place(server: &mut TestServer, user: &mut Session, task: &Value, body: Value) {
    user.ok(
        server,
        "POST",
        &format!("/api/v1/tasks/{}/place", task["id"]),
        Some(body),
        StatusCode::OK,
    )
    .await;
}

async fn tasks(server: &mut TestServer, user: &mut Session, path: &str) -> Vec<Value> {
    let tasks = user.ok(server, "GET", path, None, StatusCode::OK).await;
    tasks.as_array().unwrap().clone()
}

/// The titles of a list, in order.
async fn titles(server: &mut TestServer, user: &mut Session, path: &str) -> Vec<String> {
    tasks(server, user, path)
        .await
        .iter()
        .map(|task| task["title"].as_str().unwrap().to_owned())
        .collect()
}

/// The titles of a list with why each task is where it is.
async fn explained(server: &mut TestServer, user: &mut Session, path: &str) -> Value {
    let tasks = tasks(server, user, path).await;
    tasks
        .iter()
        .map(|task| json!({ "title": task["title"], "why": task["why"] }))
        .collect()
}

#[cot::test]
async fn scenario() {
    let mut server = TestServer::new(NOW).await;
    let mut bob = server.user("bob").await;
    let university = category(&mut server, &mut bob, "University", None).await;
    task(
        &mut server,
        &mut bob,
        &university,
        json!({ "title": "Write the thesis", "effort": 40,
                "deadline": { "type": "hard", "date": "2026-11-04" } }),
    )
    .await;
    task(
        &mut server,
        &mut bob,
        &university,
        json!({ "title": "Sign up for the exam", "effort": 0.0833,
                "deadline": { "type": "hard", "date": "2026-10-30" } }),
    )
    .await;
    task(
        &mut server,
        &mut bob,
        &university,
        json!({ "title": "Ask about the grant",
                "deadline": { "type": "soft", "window": "day", "start": "2026-10-29" } }),
    )
    .await;

    // without free time set, pressure compares remaining effort with calendar days (P3)
    let free_time = bob
        .ok(
            &mut server,
            "GET",
            "/api/v1/me/free-time",
            None,
            StatusCode::OK,
        )
        .await;
    assert_eq!(free_time, json!({ "week": null, "overrides": [] }));
    insta::assert_json_snapshot!(
        "next_up_without_free_time",
        explained(&mut server, &mut bob, "/api/v1/next-up").await
    );

    // with 2 h a day, the 40 h task due in a week needs more than all of it (P1)
    let two_hours = json!({ "week": { "type": "every_day", "hours": 2.0 }, "overrides": [] });
    let saved = bob
        .ok(
            &mut server,
            "PUT",
            "/api/v1/me/free-time",
            Some(two_hours.clone()),
            StatusCode::OK,
        )
        .await;
    assert_eq!(saved, two_hours);
    insta::assert_json_snapshot!(
        "next_up",
        explained(&mut server, &mut bob, "/api/v1/next-up").await
    );

    // "I have 15 minutes": only tasks known to fit (P13)
    assert_eq!(
        titles(&mut server, &mut bob, "/api/v1/next-up?available=0.25").await,
        ["Sign up for the exam"]
    );
}

#[cot::test]
async fn free_time_with_date_overrides() {
    let mut server = TestServer::new(NOW).await;
    let mut bob = server.user("bob").await;
    let house = category(&mut server, &mut bob, "House", None).await;
    task(
        &mut server,
        &mut bob,
        &house,
        json!({ "title": "Paint the fence", "effort": 4,
                "deadline": { "type": "hard", "date": "2026-10-31" } }),
    )
    .await;

    // weekdays and weekends differ, and a busy Thursday and a weekend away override them (F1, F2)
    let free_time = json!({
        "week": { "type": "weekdays_and_weekend", "weekdays": 1, "weekend": 5 },
        "overrides": [
            { "first": "2026-10-31", "last": "2026-11-01", "hours": 0 },
            { "first": "2026-10-29", "last": "2026-10-29", "hours": 0.5 },
        ],
    });
    let saved = bob
        .ok(
            &mut server,
            "PUT",
            "/api/v1/me/free-time",
            Some(free_time),
            StatusCode::OK,
        )
        .await;
    // overrides come back earliest first
    assert_eq!(saved["overrides"][0]["first"], "2026-10-29");
    let next_up = tasks(&mut server, &mut bob, "/api/v1/next-up").await;
    // Wednesday 1 h, Thursday 0.5 h, Friday 1 h, Saturday off
    assert_eq!(
        next_up[0]["why"]["urgency"],
        json!({ "type": "pressure", "remaining": 4.0, "days_left": 4, "free": 2.5, "pressure": 1.6 })
    );

    for (body, message) in [
        (
            json!({ "week": null, "overrides": [{ "first": "2026-10-29", "last": "2026-10-29", "hours": 0 }] }),
            "set the usual free time in a week before overriding it for dates",
        ),
        (
            json!({ "week": { "type": "every_day", "hours": 25 } }),
            "a day can have between 0 and 24 hours of free time",
        ),
        (
            json!({ "week": { "type": "every_day", "hours": 1 }, "overrides": [
                { "first": "2026-10-29", "last": "2026-11-02", "hours": 0 },
                { "first": "2026-11-01", "last": "2026-11-01", "hours": 3 },
            ] }),
            "two date overrides both cover 2026-11-01",
        ),
    ] {
        let (status, problem) = bob
            .request(&mut server, "PUT", "/api/v1/me/free-time", Some(body))
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{problem}");
        assert_eq!(problem["detail"], message);
    }

    // clearing it goes back to counting calendar days
    bob.ok(
        &mut server,
        "PUT",
        "/api/v1/me/free-time",
        Some(json!({ "week": null })),
        StatusCode::OK,
    )
    .await;
    let next_up = tasks(&mut server, &mut bob, "/api/v1/next-up").await;
    assert_eq!(next_up[0]["why"]["urgency"]["free"], Value::Null);

    let actions: Vec<String> = eventually::events::all(server.client.context().database())
        .await
        .unwrap()
        .into_iter()
        .map(|event| event.action)
        .filter(|action| action.starts_with("free_time"))
        .collect();
    assert_eq!(actions, ["free_time.updated", "free_time.updated"]);
}

#[cot::test]
async fn next_up_leaves_out_tasks_due_later() {
    let mut server = TestServer::new(NOW).await;
    let mut bob = server.user("bob").await;
    let house = category(&mut server, &mut bob, "House", None).await;
    let hard = |date: &str| json!({ "type": "hard", "date": date });
    task(
        &mut server,
        &mut bob,
        &house,
        json!({ "title": "Paint the fence", "deadline": hard("2026-12-28") }),
    )
    .await;
    task(
        &mut server,
        &mut bob,
        &house,
        json!({ "title": "Fix the roof", "deadline": hard("2026-12-29") }),
    )
    .await;
    let garden = task(
        &mut server,
        &mut bob,
        &house,
        json!({ "title": "Redo the garden", "deadline": hard("2027-05-01") }),
    )
    .await;
    task(
        &mut server,
        &mut bob,
        &house,
        json!({ "title": "Order soil", "parent_id": garden["id"], "deadline": hard("2026-11-20") }),
    )
    .await;
    let shed = task(
        &mut server,
        &mut bob,
        &house,
        json!({ "title": "Build a shed", "deadline": hard("2027-04-01") }),
    )
    .await;
    task(
        &mut server,
        &mut bob,
        &house,
        json!({ "title": "Buy wood", "parent_id": shed["id"] }),
    )
    .await;

    // two months from 28 October is 28 December; a sub-task due sooner keeps its parent in
    assert_eq!(
        titles(&mut server, &mut bob, "/api/v1/next-up").await,
        ["Redo the garden", "Order soil", "Paint the fence"]
    );
    assert_eq!(
        titles(&mut server, &mut bob, "/api/v1/next-up?later=true").await,
        [
            "Redo the garden",
            "Order soil",
            "Paint the fence",
            "Fix the roof",
            "Build a shed",
            "Buy wood"
        ]
    );
}

#[cot::test]
async fn the_admin_sets_the_ranking_weights() {
    let mut server = TestServer::new(NOW).await;
    let mut admin = server.admin().await;
    let mut bob = server.user("bob").await;
    let house = category(&mut server, &mut bob, "House", None).await;
    for (title, kind) in [
        ("Renew the insurance", "hard"),
        ("Clean the gutters", "soft"),
    ] {
        let deadline = if kind == "hard" {
            json!({ "type": "hard", "date": "2026-11-03" })
        } else {
            json!({ "type": "soft", "window": "week", "start": "2026-11-02" })
        };
        task(
            &mut server,
            &mut bob,
            &house,
            json!({ "title": title, "effort": 2, "deadline": deadline }),
        )
        .await;
    }

    let defaults = bob
        .ok(
            &mut server,
            "GET",
            "/api/v1/ranking-weights",
            None,
            StatusCode::OK,
        )
        .await;
    assert_eq!(
        defaults,
        json!({ "deadline_pressure": 1.0, "hard_deadline": 1.5, "unblocking": 0.25 })
    );
    // the hard deadline is sooner and weighs more
    assert_eq!(
        titles(&mut server, &mut bob, "/api/v1/next-up").await,
        ["Renew the insurance", "Clean the gutters"]
    );

    // only the admin can change them (P5, S2)
    let weights = json!({ "deadline_pressure": 1.0, "hard_deadline": 0.1, "unblocking": 0.25 });
    let (status, _) = bob
        .request(
            &mut server,
            "PUT",
            "/api/v1/ranking-weights",
            Some(weights.clone()),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = admin
        .request(
            &mut server,
            "PUT",
            "/api/v1/ranking-weights",
            Some(json!({ "deadline_pressure": -1.0, "hard_deadline": 1.0, "unblocking": 0.0 })),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    admin
        .ok(
            &mut server,
            "PUT",
            "/api/v1/ranking-weights",
            Some(weights.clone()),
            StatusCode::OK,
        )
        .await;

    // with hard deadlines counting a tenth, the soft one goes first for everyone
    assert_eq!(
        bob.ok(
            &mut server,
            "GET",
            "/api/v1/ranking-weights",
            None,
            StatusCode::OK
        )
        .await,
        weights
    );
    assert_eq!(
        titles(&mut server, &mut bob, "/api/v1/next-up").await,
        ["Clean the gutters", "Renew the insurance"]
    );
}

#[cot::test]
#[expect(
    clippy::too_many_lines,
    reason = "the scenario reads best in one piece"
)]
async fn whenever_quick_wins_and_merged_lists() {
    let mut server = TestServer::new(NOW).await;
    let mut bob = server.user("bob").await;
    let house = category(&mut server, &mut bob, "House", None).await;
    let university = category(&mut server, &mut bob, "University", None).await;
    let thesis = category(&mut server, &mut bob, "Thesis", Some(&university)).await;

    let tap = task(
        &mut server,
        &mut bob,
        &house,
        json!({ "title": "Fix the tap", "effort": 1 }),
    )
    .await;
    let garage = task(
        &mut server,
        &mut bob,
        &house,
        json!({ "title": "Sort the garage", "effort": 6 }),
    )
    .await;
    task(
        &mut server,
        &mut bob,
        &house,
        json!({ "title": "Descale the kettle", "effort": 0.25 }),
    )
    .await;
    let papers = task(
        &mut server,
        &mut bob,
        &thesis,
        json!({ "title": "Read the papers", "effort": 6 }),
    )
    .await;
    let figures = task(
        &mut server,
        &mut bob,
        &thesis,
        json!({ "title": "Make the figures", "effort": 2 }),
    )
    .await;
    task(
        &mut server,
        &mut bob,
        &university,
        json!({ "title": "Email the supervisor" }),
    )
    .await;
    task(
        &mut server,
        &mut bob,
        &thesis,
        json!({ "title": "Fix the citations", "effort": 0.4,
                "deadline": { "type": "hard", "date": "2026-11-02" } }),
    )
    .await;
    task(
        &mut server,
        &mut bob,
        &house,
        json!({ "title": "Plan the move", "effort": 0.2, "start_date": "2026-11-10" }),
    )
    .await;

    place(&mut server, &mut bob, &tap, json!({ "type": "first" })).await;
    place(
        &mut server,
        &mut bob,
        &garage,
        json!({ "type": "after", "task_id": tap["id"] }),
    )
    .await;
    place(&mut server, &mut bob, &papers, json!({ "type": "first" })).await;
    place(
        &mut server,
        &mut bob,
        &figures,
        json!({ "type": "after", "task_id": papers["id"] }),
    )
    .await;

    // the orders interleave by rank, in sidebar order, and Unranked tasks come last, the longest
    // waiting first; tasks that haven't started yet are left out (P8)
    insta::assert_json_snapshot!(
        "whenever",
        explained(&mut server, &mut bob, "/api/v1/whenever").await
    );
    assert_eq!(
        titles(&mut server, &mut bob, "/api/v1/whenever?available=1").await,
        ["Fix the tap", "Descale the kettle"]
    );
    assert_eq!(
        titles(
            &mut server,
            &mut bob,
            &format!("/api/v1/whenever?category_id={}", university["id"]),
        )
        .await,
        [
            "Read the papers",
            "Make the figures",
            "Email the supervisor"
        ]
    );

    // a parent category's merged list has the same sections (C5)
    assert_eq!(
        titles(
            &mut server,
            &mut bob,
            &format!("/api/v1/categories/{}/tasks?subtree=true", university["id"]),
        )
        .await,
        [
            "Fix the citations",
            "Read the papers",
            "Make the figures",
            "Email the supervisor"
        ]
    );
    assert_eq!(
        titles(
            &mut server,
            &mut bob,
            &format!("/api/v1/categories/{}/tasks", university["id"]),
        )
        .await,
        ["Email the supervisor"]
    );

    // Quick wins: an original estimate of at most 30 minutes unless changed, those with a
    // deadline first (P12)
    let me = bob
        .ok(&mut server, "GET", "/api/v1/me", None, StatusCode::OK)
        .await;
    assert_eq!(
        (&me["quick_wins"], &me["quick_win_limit"]),
        (&json!(false), &json!(0.5))
    );
    assert_eq!(
        titles(&mut server, &mut bob, "/api/v1/quick-wins").await,
        ["Fix the citations", "Descale the kettle"]
    );
    let me = bob
        .ok(
            &mut server,
            "PATCH",
            "/api/v1/me",
            Some(json!({ "quick_wins": true, "quick_win_limit": 0.25 })),
            StatusCode::OK,
        )
        .await;
    assert_eq!(
        (&me["quick_wins"], &me["quick_win_limit"]),
        (&json!(true), &json!(0.25))
    );
    assert_eq!(
        titles(&mut server, &mut bob, "/api/v1/quick-wins").await,
        ["Descale the kettle"]
    );
    let (status, _) = bob
        .patch(&mut server, "/api/v1/me", json!({ "quick_win_limit": 0 }))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // another user's category can't be filtered on
    let mut alice = server.user("alice").await;
    let (status, _) = alice
        .get(
            &mut server,
            &format!("/api/v1/next-up?category_id={}", house["id"]),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert!(
        titles(&mut server, &mut alice, "/api/v1/whenever")
            .await
            .is_empty()
    );
}
