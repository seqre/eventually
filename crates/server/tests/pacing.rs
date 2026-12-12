//! Pacing and the personal safety margin (F4, F5, F8, F9, M1–M8).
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
            "min_part": 0.5,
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
    // the exam gets all of the free time until Monday, with the rest on top of it: 5 h a day.
    // The thesis has to wait for it, and takes what is left, 2.2 h a day over 36 days (F8)
    let days = &summary["days"];
    assert_eq!(days.as_array().unwrap().len(), 14);
    assert_eq!(days[0]["date"], "2026-10-28");
    assert_eq!(days[0]["free"], 4.0);
    assert_eq!(
        days[0]["tasks"],
        json!([{ "task_id": exam["id"], "title": "Exam", "hours": 5.0, "must": 5.0 }])
    );
    assert_eq!(days[0]["planned"], 5.0);
    // none of the exam's can wait: the days after hold only 4 h each
    assert_eq!(days[0]["must"], 5.0);
    assert_eq!(days[5]["tasks"].as_array().unwrap().len(), 1);
    assert_eq!(days[6]["tasks"][0]["task_id"], thesis["id"]);
    // all of the thesis's could wait for a later day
    assert_eq!(days[6]["tasks"][0]["must"], 0.0);
    assert_eq!(days[6]["must"], 0.0);
    // its own figures say the same
    let waiting = get(&mut server, &mut bob, &thesis_path).await;
    let pacing = &waiting["pacing"];
    assert_eq!(pacing["days_left"], 42);
    assert_eq!(pacing["work_days"], 36);
    assert_eq!(pacing["free"], 144.0);
    assert_eq!(pacing["free_taken"], 24.0);
    assert_eq!(pacing["free_days"], 36);
    assert_eq!(pacing["free_per_day"], 4.0);
    assert!((pacing["needed_per_day"].as_f64().unwrap() - 80.0 / 36.0).abs() < 1e-9);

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
    // 12 h by the 29th take all of the free time then, which leaves Pack short too
    assert_eq!(
        warnings(&mut server, &mut bob).await,
        ["overall over", "Clean over", "Pack over"]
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

#[cot::test]
async fn earlier_deadlines_leave_later_tasks_what_is_left() {
    let mut server = TestServer::new(NOW).await;
    let mut bob = server.user("bob").await;
    let two_hours = json!({ "week": { "type": "every_day", "hours": 2.0 }, "overrides": [] });
    send(
        &mut server,
        &mut bob,
        "PUT",
        "/api/v1/me/free-time",
        two_hours,
    )
    .await;
    // on its own, 12 h of the 28 h free in 14 days
    let report = create(
        &mut server,
        &mut bob,
        "/api/v1/tasks",
        json!({ "title": "Report", "effort": 12,
                "deadline": { "type": "hard", "date": "2026-11-10" } }),
    )
    .await;
    let report_path = format!("/api/v1/tasks/{}", report["id"]);
    assert_eq!(report["pacing"]["status"], "on_track");
    assert_eq!(report["pacing"]["free"], 28.0);

    // 5 h by Friday leave it 23 h, and 12 h are still on track
    let exam = create(
        &mut server,
        &mut bob,
        "/api/v1/tasks",
        json!({ "title": "Exam", "effort": 5,
                "deadline": { "type": "hard", "date": "2026-10-30" } }),
    )
    .await;
    assert_eq!(exam["pacing"]["status"], "tight");
    let report = get(&mut server, &mut bob, &report_path).await;
    assert_eq!(report["pacing"]["free"], 23.0);
    assert_eq!(report["pacing"]["free_taken"], 5.0);
    assert_eq!(report["pacing"]["work_days"], 11);
    assert_eq!(report["pacing"]["status"], "on_track");
    assert_eq!(
        warnings(&mut server, &mut bob).await,
        ["overall tight", "Exam tight"]
    );

    // with a task that takes most of what's left, the report isn't on track any more, though it
    // would be on its own
    create(
        &mut server,
        &mut bob,
        "/api/v1/tasks",
        json!({ "title": "Slides", "effort": 14,
                "deadline": { "type": "hard", "date": "2026-11-05" } }),
    )
    .await;
    let report = get(&mut server, &mut bob, &report_path).await;
    assert_eq!(report["pacing"]["free"], 10.0);
    assert_eq!(report["pacing"]["status"], "over");
    let summary = get(&mut server, &mut bob, "/api/v1/me/pacing").await;
    assert_eq!(summary["tightest"]["status"], "over");
    // the plan gives the report none of the time before the 6th
    let days = summary["days"].as_array().unwrap();
    let on_report = |day: &Value| {
        day["tasks"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|task| task["task_id"] == report["id"])
            .count()
    };
    assert_eq!(days[..9].iter().map(on_report).sum::<usize>(), 0);
    assert_eq!(on_report(&days[9]), 1);
}

#[cot::test]
async fn a_task_is_not_split_below_the_smallest_part() {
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
    let call = create(
        &mut server,
        &mut bob,
        "/api/v1/tasks",
        json!({ "title": "Call the bank", "effort": 1,
                "deadline": { "type": "hard", "date": "2026-11-01" } }),
    )
    .await;
    let call_path = format!("/api/v1/tasks/{}", call["id"]);

    // an hour over 5 days is two parts of 30 minutes, on the soonest days
    assert_eq!(call["pacing"]["days_left"], 5);
    assert_eq!(call["pacing"]["work_days"], 2);
    assert_eq!(call["pacing"]["needed_per_day"], 0.5);
    let summary = get(&mut server, &mut bob, "/api/v1/me/pacing").await;
    let hours: Vec<f64> = summary["days"].as_array().unwrap()[..5]
        .iter()
        .map(|day| day["planned"].as_f64().unwrap())
        .collect();
    assert_eq!(hours, [0.5, 0.5, 0.0, 0.0, 0.0]);

    // 0 is no limit: 12 minutes a day
    let limits = |min_part: f64| {
        json!({ "pacing_limits": { "tight_percent": 80, "stalled_effort": 8.0, "stalled_days": 7,
                                   "recurring_effort": 4.0, "min_part": min_part } })
    };
    let user = send(&mut server, &mut bob, "PATCH", "/api/v1/me", limits(0.0)).await;
    assert_eq!(user["pacing_limits"]["min_part"], 0.0);
    let call = get(&mut server, &mut bob, &call_path).await;
    assert_eq!(call["pacing"]["work_days"], 5);
    assert_eq!(call["pacing"]["needed_per_day"], 0.2);

    // a limit left out is the usual one, and a negative one isn't taken
    let without = json!({ "pacing_limits": { "tight_percent": 80, "stalled_effort": 8.0,
                                             "stalled_days": 7 } });
    let user = send(&mut server, &mut bob, "PATCH", "/api/v1/me", without).await;
    assert_eq!(user["pacing_limits"]["min_part"], 0.5);
    let (status, _) = bob
        .request(&mut server, "PATCH", "/api/v1/me", Some(limits(-1.0)))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

/// Logs `hours` on a task as `user`.
async fn log(server: &mut TestServer, user: &mut Session, task: &Value, hours: f64) {
    create(
        server,
        user,
        &format!("/api/v1/tasks/{}/check-ins", task["id"]),
        json!({ "duration": hours }),
    )
    .await;
}

#[cot::test]
async fn time_logged_today_uses_up_its_free_time() {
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
    let report = create(
        &mut server,
        &mut bob,
        "/api/v1/tasks",
        json!({ "title": "Report", "effort": 8,
                "deadline": { "type": "hard", "date": "2026-10-31" } }),
    )
    .await;
    let other = create(
        &mut server,
        &mut bob,
        "/api/v1/tasks",
        json!({ "title": "Reading", "effort": 5 }),
    )
    .await;
    let report_path = format!("/api/v1/tasks/{}", report["id"]);
    let free_before = get(&mut server, &mut bob, &report_path).await["pacing"]["free"].clone();
    assert_eq!(free_before, 16.0);

    log(&mut server, &mut bob, &report, 1.0).await;
    log(&mut server, &mut bob, &other, 2.0).await;

    // 3 h of today's 4 h are gone, on any task, and the plan has only the hour left
    let summary = get(&mut server, &mut bob, "/api/v1/me/pacing").await;
    let today = &summary["days"][0];
    assert_eq!(today["free"], 4.0);
    assert_eq!(today["logged"], 3.0);
    assert_eq!(
        today["logged_tasks"],
        json!([{ "task_id": report["id"], "title": "Report", "hours": 1.0, "must": 0.0 },
               { "task_id": other["id"], "title": "Reading", "hours": 2.0, "must": 0.0 }])
    );
    assert!(today["planned"].as_f64().unwrap() <= 1.0);
    assert_eq!(summary["days"][1]["logged"], 0.0);
    let pacing = &get(&mut server, &mut bob, &report_path).await["pacing"];
    assert_eq!(pacing["remaining"], 7.0);
    assert_eq!(pacing["free"], 13.0);
    assert_eq!(summary["tightest"]["free"], 13.0);

    // undoing it gives the time back
    let check_ins = get(
        &mut server,
        &mut bob,
        &format!("/api/v1/tasks/{}/check-ins", other["id"]),
    )
    .await;
    let check_in = check_ins[0]["id"].clone();
    bob.delete(
        &mut server,
        &format!("/api/v1/tasks/{}/check-ins/{check_in}", other["id"]),
    )
    .await;
    let summary = get(&mut server, &mut bob, "/api/v1/me/pacing").await;
    assert_eq!(summary["days"][0]["logged"], 1.0);
    assert_eq!(summary["tightest"]["free"], 15.0);
}

#[cot::test]
async fn days_go_from_the_first_logged_through_the_last_planned() {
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
    let days = "/api/v1/me/pacing/days?from=2026-10-01&to=2027-12-31";

    // with nothing logged or planned: today and the 13 days after it
    let empty = get(&mut server, &mut bob, days).await;
    assert_eq!(empty["earliest"], "2026-10-28");
    assert_eq!(empty["latest"], "2026-11-10");
    assert_eq!(empty["days"].as_array().unwrap().len(), 14);

    let thesis = create(
        &mut server,
        &mut bob,
        "/api/v1/tasks",
        json!({ "title": "Thesis", "effort": 100,
                "deadline": { "type": "hard", "date": "2026-12-15" } }),
    )
    .await;
    // half past eleven at night in Warsaw on the 28th, then past midnight, on the 29th there
    server
        .clock
        .advance(SignedDuration::from_mins(12 * 60 + 30));
    log(&mut server, &mut bob, &thesis, 1.5).await;
    server.clock.advance(SignedDuration::from_hours(1));
    log(&mut server, &mut bob, &thesis, 0.5).await;
    server.clock.advance(SignedDuration::from_hours(100));
    log(&mut server, &mut bob, &thesis, 1.0).await;

    let all = get(&mut server, &mut bob, days).await;
    assert_eq!(all["earliest"], "2026-10-28");
    let latest = all["latest"].as_str().unwrap();
    assert!(("2026-12-01".."2026-12-16").contains(&latest), "{latest}");
    let list = all["days"].as_array().unwrap();
    assert_eq!(list[0]["date"], "2026-10-28");
    assert_eq!(list[0]["logged"], 1.5);
    assert_eq!(list[0]["planned"], 0.0);
    assert_eq!(list[0]["tasks"], json!([]));
    assert_eq!(list[0]["free"], 4.0);
    assert_eq!(list[1]["logged"], 0.5);
    assert_eq!(list[2]["logged"], 0.0);
    assert_eq!(list.last().unwrap()["date"], latest);

    // only the days asked for
    let some = get(
        &mut server,
        &mut bob,
        "/api/v1/me/pacing/days?from=2026-10-29&to=2026-10-30",
    )
    .await;
    let dates: Vec<&str> = some["days"]
        .as_array()
        .unwrap()
        .iter()
        .map(|day| day["date"].as_str().unwrap())
        .collect();
    assert_eq!(dates, ["2026-10-29", "2026-10-30"]);

    // once it is done, its time logged is still there, named by its title
    send(
        &mut server,
        &mut bob,
        "POST",
        &format!("/api/v1/tasks/{}/complete", thesis["id"]),
        json!({}),
    )
    .await;
    let done = get(&mut server, &mut bob, days).await;
    assert_eq!(
        done["days"][0]["logged_tasks"],
        json!([{ "task_id": thesis["id"], "title": "Thesis", "hours": 1.5, "must": 0.0 }])
    );

    // a range that ends before it starts is an error
    let (status, _) = bob
        .get(
            &mut server,
            "/api/v1/me/pacing/days?from=2026-10-30&to=2026-10-29",
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[cot::test]
async fn only_your_own_logged_time_counts_on_your_days() {
    let mut server = TestServer::new(NOW).await;
    let mut anna = server.user("anna").await;
    let mut ben = server.user("ben").await;
    let four_hours = json!({ "week": { "type": "every_day", "hours": 4.0 }, "overrides": [] });
    send(
        &mut server,
        &mut anna,
        "PUT",
        "/api/v1/me/free-time",
        four_hours.clone(),
    )
    .await;
    send(
        &mut server,
        &mut ben,
        "PUT",
        "/api/v1/me/free-time",
        four_hours,
    )
    .await;
    let house = create(
        &mut server,
        &mut anna,
        "/api/v1/categories",
        json!({ "name": "House" }),
    )
    .await;
    create(
        &mut server,
        &mut anna,
        &format!("/api/v1/categories/{}/members", house["id"]),
        json!({ "username": "ben" }),
    )
    .await;
    let fence = create(
        &mut server,
        &mut anna,
        "/api/v1/tasks",
        json!({ "title": "Fence", "effort": 6, "category_id": house["id"] }),
    )
    .await;

    log(&mut server, &mut ben, &fence, 2.0).await;
    log(&mut server, &mut anna, &fence, 1.0).await;

    let of = async |server: &mut TestServer, user: &mut Session| {
        get(server, user, "/api/v1/me/pacing").await["days"][0]["logged"].clone()
    };
    assert_eq!(of(&mut server, &mut anna).await, 1.0);
    assert_eq!(of(&mut server, &mut ben).await, 2.0);
    // the task itself has all of it
    let path = format!("/api/v1/tasks/{}", fence["id"]);
    assert_eq!(get(&mut server, &mut anna, &path).await["time_spent"], 3.0);
}
