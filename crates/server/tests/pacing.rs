//! Pacing and the personal safety margin (F4, F5, M1–M8).
//!
//! The M6a scenario (docs/MILESTONES.md): through the API, a user with "≥ 40 h → 20%" and 4 h a
//! day of free time gets an 80 h task with an effective deadline 4 days before the real one, a
//! vacation just before the deadline pushes the effective deadline earlier, and a pacing warning
//! appears when the needed hours per day pass their free time.

mod common;

use common::{Session, TestServer};
use cot::StatusCode;
use jiff::SignedDuration;
use serde_json::{Value, json};

// a Wednesday, 11:00 in Warsaw
const NOW: &str = "2026-10-28T10:00:00Z";

async fn send(
    server: &mut TestServer,
    user: &mut Session,
    method: &str,
    path: &str,
    body: Value,
) -> Value {
    user.ok(server, method, path, Some(body), StatusCode::OK)
        .await
}

async fn get(server: &mut TestServer, user: &mut Session, path: &str) -> Value {
    user.ok(server, "GET", path, None, StatusCode::OK).await
}

async fn create(server: &mut TestServer, user: &mut Session, path: &str, body: Value) -> Value {
    user.ok(server, "POST", path, Some(body), StatusCode::CREATED)
        .await
}

/// The kinds of the pacing warnings, with the task each is about.
async fn warnings(server: &mut TestServer, user: &mut Session) -> Vec<String> {
    let summary = get(server, user, "/api/v1/me/pacing").await;
    summary["warnings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|warning| match warning["type"].as_str().unwrap() {
            "overall" => format!("overall {}", warning["status"].as_str().unwrap()),
            "task" => format!(
                "{} {}",
                warning["title"].as_str().unwrap(),
                warning["pacing"]["status"].as_str().unwrap()
            ),
            kind => format!("{} {kind}", warning["title"].as_str().unwrap()),
        })
        .collect()
}

#[cot::test]
#[expect(
    clippy::too_many_lines,
    reason = "the scenario reads best in one piece"
)]
async fn scenario() {
    let mut server = TestServer::new(NOW).await;
    let mut bob = server.user("bob").await;
    let university = create(
        &mut server,
        &mut bob,
        "/api/v1/categories",
        json!({ "name": "University" }),
    )
    .await;

    // no margin by default (M3)
    let margin = get(&mut server, &mut bob, "/api/v1/me/margin").await;
    assert_eq!(
        margin,
        json!({ "ranges": [], "soft_deadlines": false, "recurring": false, "categories": [] })
    );
    let user = get(&mut server, &mut bob, "/api/v1/me").await;
    assert_eq!(
        user["pacing_limits"],
        json!({
            "tight_percent": 80,
            "stalled_effort": 8.0,
            "stalled_days": 7,
            "recurring_effort": 4.0,
        })
    );

    let four_hours = json!({ "week": { "type": "every_day", "hours": 4.0 }, "overrides": [] });
    send(
        &mut server,
        &mut bob,
        "PUT",
        "/api/v1/me/free-time",
        four_hours,
    )
    .await;
    let margin = json!({
        "ranges": [{ "from": 40.0, "percent": 20 }],
        "soft_deadlines": false,
        "recurring": false,
        "categories": [],
    });
    let saved = send(
        &mut server,
        &mut bob,
        "PUT",
        "/api/v1/me/margin",
        margin.clone(),
    )
    .await;
    assert_eq!(saved, margin);

    // 20% of 80 h is 16 h: four days of 4 h before the real deadline (M2)
    let thesis = create(
        &mut server,
        &mut bob,
        "/api/v1/tasks",
        json!({ "title": "Thesis", "effort": 80, "category_id": university["id"],
                "deadline": { "type": "hard", "date": "2026-12-15" } }),
    )
    .await;
    assert_eq!(thesis["due"], "2026-12-15");
    assert_eq!(thesis["effective_due"], "2026-12-11");
    let thesis_path = format!("/api/v1/tasks/{}", thesis["id"]);
    // 45 days from today through 11 December, with 4 h free in each (F4)
    let pacing = &thesis["pacing"];
    assert_eq!(pacing["days_left"], 45);
    assert_eq!(pacing["free"], 180.0);
    assert_eq!(pacing["free_per_day"], 4.0);
    assert_eq!(pacing["status"], "on_track");
    assert!((pacing["needed_per_day"].as_f64().unwrap() - 80.0 / 45.0).abs() < 1e-9);
    assert_eq!(pacing["stalled"], false);

    // Next up ranks it by the effective deadline (M7)
    let next_up = get(&mut server, &mut bob, "/api/v1/next-up").await;
    assert_eq!(next_up[0]["effective_due"], "2026-12-11");
    assert_eq!(next_up[0]["why"]["urgency"]["days_left"], 45);

    // a vacation just before the deadline: 12–14 December cover nothing, so the margin reaches
    // back three more days
    let vacation = json!({
        "week": { "type": "every_day", "hours": 4.0 },
        "overrides": [{ "first": "2026-12-12", "last": "2026-12-14", "hours": 0.0 }],
    });
    send(
        &mut server,
        &mut bob,
        "PUT",
        "/api/v1/me/free-time",
        vacation,
    )
    .await;
    let thesis = get(&mut server, &mut bob, &thesis_path).await;
    assert_eq!(thesis["due"], "2026-12-15");
    assert_eq!(thesis["effective_due"], "2026-12-08");

    // nothing needs attention yet
    let summary = get(&mut server, &mut bob, "/api/v1/me/pacing").await;
    assert_eq!(summary["tightest"]["until"], "2026-12-08");
    assert_eq!(summary["tightest"]["status"], "on_track");
    assert_eq!(summary["warnings"], json!([]));

    // 30 h by Monday is more than the 24 h free until then: 5 h a day needed, 4 h free (F5)
    let exam = create(
        &mut server,
        &mut bob,
        "/api/v1/tasks",
        json!({ "title": "Exam", "effort": 30, "category_id": university["id"],
                "deadline": { "type": "hard", "date": "2026-11-02" } }),
    )
    .await;
    assert_eq!(exam["effective_due"], "2026-11-02");
    assert_eq!(exam["pacing"]["needed_per_day"], 5.0);
    assert_eq!(exam["pacing"]["free_per_day"], 4.0);
    assert_eq!(exam["pacing"]["status"], "over");
    let summary = get(&mut server, &mut bob, "/api/v1/me/pacing").await;
    assert_eq!(
        summary["tightest"],
        json!({ "until": "2026-11-02", "days": 6, "needed": 30.0, "needed_per_day": 5.0,
                "tasks": 1, "free": 24.0, "free_per_day": 4.0, "status": "over" })
    );
    assert_eq!(
        warnings(&mut server, &mut bob).await,
        ["overall over", "Exam over"]
    );
    // the plan puts 5 h of the exam on each day until Monday, and the thesis's 80 h over the
    // 168 free hours through 8 December: 1.9 h a day, without the vacation after it
    let days = &summary["days"];
    assert_eq!(days.as_array().unwrap().len(), 14);
    assert_eq!(days[0]["date"], "2026-10-28");
    assert_eq!(days[0]["free"], 4.0);
    assert_eq!(
        days[0]["tasks"][0],
        json!({ "task_id": exam["id"], "hours": 5.0 })
    );
    assert_eq!(days[0]["tasks"][1]["task_id"], thesis["id"]);
    assert_eq!(days[0]["planned"], 6.9);
    assert_eq!(days[6]["tasks"].as_array().unwrap().len(), 1);

    // with a lower tight limit, the thesis is tight too
    let limits = json!({ "tight_percent": 40, "stalled_effort": 8.0, "stalled_days": 7 });
    send(
        &mut server,
        &mut bob,
        "PATCH",
        "/api/v1/me",
        json!({ "pacing_limits": limits }),
    )
    .await;
    assert_eq!(
        warnings(&mut server, &mut bob).await,
        ["overall over", "Exam over", "Thesis tight"]
    );
    let limits = json!({ "tight_percent": 80, "stalled_effort": 8.0, "stalled_days": 7 });
    send(
        &mut server,
        &mut bob,
        "PATCH",
        "/api/v1/me",
        json!({ "pacing_limits": limits }),
    )
    .await;

    // a week with nothing logged on the thesis stalls it
    let exam_path = format!("/api/v1/tasks/{}", exam["id"]);
    send(
        &mut server,
        &mut bob,
        "POST",
        &format!("{exam_path}/complete"),
        json!({}),
    )
    .await;
    server.clock.advance(SignedDuration::from_hours(7 * 24));
    let thesis = get(&mut server, &mut bob, &thesis_path).await;
    assert_eq!(thesis["pacing"]["idle_days"], 7);
    assert_eq!(thesis["pacing"]["stalled"], true);
    assert_eq!(warnings(&mut server, &mut bob).await, ["Thesis stalled"]);
    create(
        &mut server,
        &mut bob,
        &format!("{thesis_path}/check-ins"),
        json!({ "duration": 2.0 }),
    )
    .await;
    let thesis = get(&mut server, &mut bob, &thesis_path).await;
    assert_eq!(thesis["pacing"]["idle_days"], 0);
    assert_eq!(warnings(&mut server, &mut bob).await, Vec::<String>::new());
}

#[cot::test]
#[expect(
    clippy::too_many_lines,
    reason = "the scenario reads best in one piece"
)]
async fn where_the_margin_applies() {
    let mut server = TestServer::new(NOW).await;
    let mut bob = server.user("bob").await;
    let personal = create(
        &mut server,
        &mut bob,
        "/api/v1/categories",
        json!({ "name": "Personal" }),
    )
    .await;
    let garden = create(
        &mut server,
        &mut bob,
        "/api/v1/categories",
        json!({ "name": "Garden", "parent_id": personal["id"] }),
    )
    .await;
    let mut margin = json!({
        "ranges": [{ "from": 0.0, "percent": 50 }],
        "soft_deadlines": false,
        "recurring": false,
        "categories": [],
    });
    send(
        &mut server,
        &mut bob,
        "PUT",
        "/api/v1/me/margin",
        margin.clone(),
    )
    .await;
    let hedge = create(
        &mut server,
        &mut bob,
        "/api/v1/tasks",
        json!({ "title": "Trim the hedge", "effort": 8, "category_id": garden["id"],
                "deadline": { "type": "hard", "date": "2026-11-20" } }),
    )
    .await;
    let hedge_path = format!("/api/v1/tasks/{}", hedge["id"]);
    // next Monday's week, due on its Sunday
    let photos = create(
        &mut server,
        &mut bob,
        "/api/v1/tasks",
        json!({ "title": "Sort the photos", "effort": 8, "category_id": personal["id"],
                "deadline": { "type": "soft", "window": "week", "start": "2026-11-02" } }),
    )
    .await;
    let photos_path = format!("/api/v1/tasks/{}", photos["id"]);

    // without free time there is nothing to count the margin through
    assert_eq!(hedge["effective_due"], "2026-11-20");
    assert_eq!(hedge["pacing"]["status"], Value::Null);
    let summary = get(&mut server, &mut bob, "/api/v1/me/pacing").await;
    assert_eq!(summary["tightest"]["free"], Value::Null);

    let four_hours = json!({ "week": { "type": "every_day", "hours": 4.0 }, "overrides": [] });
    send(
        &mut server,
        &mut bob,
        "PUT",
        "/api/v1/me/free-time",
        four_hours,
    )
    .await;
    // half of 8 h is a day of 4 h
    let hedge = get(&mut server, &mut bob, &hedge_path).await;
    assert_eq!(hedge["effective_due"], "2026-11-19");
    // soft deadlines keep theirs until the switch is on (M6)
    let photos = get(&mut server, &mut bob, &photos_path).await;
    assert_eq!(photos["effective_due"], "2026-11-08");
    margin["soft_deadlines"] = json!(true);
    send(
        &mut server,
        &mut bob,
        "PUT",
        "/api/v1/me/margin",
        margin.clone(),
    )
    .await;
    let photos = get(&mut server, &mut bob, &photos_path).await;
    assert_eq!(photos["effective_due"], "2026-11-07");

    // off for Personal is off for Garden too, and it can be turned back on for Garden (M5)
    margin["categories"] = json!([{ "category_id": personal["id"], "applies": false }]);
    send(
        &mut server,
        &mut bob,
        "PUT",
        "/api/v1/me/margin",
        margin.clone(),
    )
    .await;
    let hedge = get(&mut server, &mut bob, &hedge_path).await;
    assert_eq!(hedge["effective_due"], "2026-11-20");
    margin["categories"] = json!([
        { "category_id": garden["id"], "applies": true },
        { "category_id": personal["id"], "applies": false },
    ]);
    send(
        &mut server,
        &mut bob,
        "PUT",
        "/api/v1/me/margin",
        margin.clone(),
    )
    .await;
    let hedge = get(&mut server, &mut bob, &hedge_path).await;
    assert_eq!(hedge["effective_due"], "2026-11-19");
    let photos = get(&mut server, &mut bob, &photos_path).await;
    assert_eq!(photos["effective_due"], "2026-11-08");

    // the margin is the user's own: another user's categories can't be in it (M1)
    let mut alice = server.user("alice").await;
    let (status, _) = alice
        .request(&mut server, "PUT", "/api/v1/me/margin", Some(margin))
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = bob
        .request(
            &mut server,
            "PUT",
            "/api/v1/me/margin",
            Some(json!({ "ranges": [{ "from": 0.0, "percent": 101 }] })),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = bob
        .request(
            &mut server,
            "PATCH",
            "/api/v1/me",
            Some(json!({ "pacing_limits":
                { "tight_percent": 0, "stalled_effort": 8.0, "stalled_days": 7 } })),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[cot::test]
async fn sub_tasks_count_once_overall() {
    let mut server = TestServer::new(NOW).await;
    let mut bob = server.user("bob").await;
    let four_hours = json!({ "week": { "type": "every_day", "hours": 4.0 }, "overrides": [] });
    send(
        &mut server,
        &mut bob,
        "PUT",
        "/api/v1/me/free-time",
        four_hours,
    )
    .await;
    // a 20 h move by 15 November with a 6 h part due on Friday
    let moving = create(
        &mut server,
        &mut bob,
        "/api/v1/tasks",
        json!({ "title": "Move out", "effort": 20,
                "deadline": { "type": "hard", "date": "2026-11-15" } }),
    )
    .await;
    let packing = create(
        &mut server,
        &mut bob,
        "/api/v1/tasks",
        json!({ "title": "Pack", "effort": 6, "parent_id": moving["id"],
                "deadline": { "type": "hard", "date": "2026-10-30" } }),
    )
    .await;
    assert_eq!(packing["pacing"]["days_left"], 3);
    let moving = get(
        &mut server,
        &mut bob,
        &format!("/api/v1/tasks/{}", moving["id"]),
    )
    .await;
    assert_eq!(moving["pacing"]["remaining"], 20.0);

    // 6 h by Friday is half of 12 h free, and all 20 h by the 15th is 20 of 76
    let summary = get(&mut server, &mut bob, "/api/v1/me/pacing").await;
    assert_eq!(summary["tightest"]["until"], "2026-10-30");
    assert_eq!(summary["tightest"]["needed"], 6.0);

    // over on its own, the sub-task is named only while its parent isn't
    create(
        &mut server,
        &mut bob,
        "/api/v1/tasks",
        json!({ "title": "Clean", "effort": 12, "parent_id": moving["id"],
                "deadline": { "type": "hard", "date": "2026-10-29" } }),
    )
    .await;
    assert_eq!(
        warnings(&mut server, &mut bob).await,
        ["overall over", "Clean over"]
    );
    create(
        &mut server,
        &mut bob,
        "/api/v1/tasks",
        json!({ "title": "Unpack", "effort": 60, "parent_id": moving["id"] }),
    )
    .await;
    assert_eq!(
        warnings(&mut server, &mut bob).await,
        ["overall over", "Move out over"]
    );
}
