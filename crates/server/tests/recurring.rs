//! Recurring tasks (T12–T15, F6, M6, A5).
//!
//! The M9a scenario (docs/MILESTONES.md): with a faked clock, "water plants every 5 days after
//! last time" completed on day 3 reappears on day 8, a weekly task left open for two weeks
//! produces one occurrence, not three, a Monday task completed on the Sunday before comes back a
//! week after that Monday, not the next day, and a shared recurring task comes back unassigned
//! unless "keep assignee" is set.

mod common;

use common::{Session, TestServer};
use cot::StatusCode;
use jiff::SignedDuration;
use serde_json::{Value, json};

/// 10:00 on Sunday, 1 November 2026, in Warsaw: day 0.
const SUNDAY: &str = "2026-11-01T09:00:00Z";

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

async fn post(server: &mut TestServer, user: &mut Session, path: &str) -> Value {
    send(server, user, "POST", path, None, StatusCode::OK).await
}

/// Quick-adds a line: parses it, then creates the task it describes.
async fn quick_add(server: &mut TestServer, user: &mut Session, text: &str) -> Value {
    let parsed = send(
        server,
        user,
        "POST",
        "/api/v1/tasks/parse",
        Some(json!({ "text": text })),
        StatusCode::OK,
    )
    .await;
    create(server, user, parsed).await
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

async fn task(server: &mut TestServer, user: &mut Session, id: &Value) -> Value {
    get(server, user, &format!("/api/v1/tasks/{id}")).await
}

/// Every task of a category, open or closed, started or not.
async fn all_tasks(server: &mut TestServer, user: &mut Session, category_id: &Value) -> Vec<Value> {
    get(
        server,
        user,
        &format!("/api/v1/categories/{category_id}/tasks?state=all"),
    )
    .await
    .as_array()
    .unwrap()
    .clone()
}

async fn titles(server: &mut TestServer, user: &mut Session, path: &str) -> Vec<String> {
    get(server, user, path)
        .await
        .as_array()
        .unwrap()
        .iter()
        .map(|task| task["title"].as_str().unwrap().to_owned())
        .collect()
}

fn days(n: i64) -> SignedDuration {
    SignedDuration::from_hours(24 * n)
}

#[cot::test]
async fn water_plants_comes_back_five_days_after_the_last_time() {
    let mut server = TestServer::new(SUNDAY).await;
    let mut bob = server.user("bob").await;

    let plants = quick_add(
        &mut server,
        &mut bob,
        "water plants every 5 days after last time",
    )
    .await;
    assert_eq!(plants["title"], "water plants");
    assert_eq!(
        plants["recurrence"],
        json!({
            "schedule": { "type": "after", "count": 5, "unit": "days" },
            "keep_assignee": false,
            "occurrence": "2026-11-01",
            "next": "2026-11-06",
            "previous_id": null,
            "next_id": null,
        })
    );
    // a relative schedule starts today
    assert_eq!(plants["start_date"], Value::Null);

    // done on day 3
    server.clock.advance(days(3));
    let done = post(
        &mut server,
        &mut bob,
        &format!("/api/v1/tasks/{}/complete", plants["id"]),
    )
    .await;
    assert_eq!(done["state"], "completed");
    let next_id = done["recurrence"]["next_id"].clone();
    assert!(next_id.is_i64(), "{done}");
    let next = task(&mut server, &mut bob, &next_id).await;
    assert_eq!(next["recurrence"]["occurrence"], "2026-11-09");
    assert_eq!(next["recurrence"]["previous_id"], plants["id"]);
    assert_eq!(next["start_date"], "2026-11-09");
    assert_eq!(next["state"], "open");

    // back on day 8, not before
    assert!(
        !titles(&mut server, &mut bob, "/api/v1/whenever")
            .await
            .contains(&"water plants".to_owned())
    );
    server.clock.advance(days(4));
    assert!(
        !titles(&mut server, &mut bob, "/api/v1/whenever")
            .await
            .contains(&"water plants".to_owned())
    );
    server.clock.advance(days(1));
    assert_eq!(
        titles(&mut server, &mut bob, "/api/v1/whenever").await,
        ["water plants"]
    );
}

#[cot::test]
async fn a_weekly_task_left_open_for_two_weeks_comes_back_once() {
    // Monday, 2 November
    let mut server = TestServer::new("2026-11-02T09:00:00Z").await;
    let mut bob = server.user("bob").await;
    let bins = quick_add(&mut server, &mut bob, "take out the bins every mon").await;
    assert_eq!(bins["recurrence"]["occurrence"], "2026-11-02");
    let inbox = bins["category_id"].clone();

    // left open over two more Mondays, then done on a Wednesday
    server.clock.advance(days(16));
    assert_eq!(all_tasks(&mut server, &mut bob, &inbox).await.len(), 1);
    let bins = task(&mut server, &mut bob, &bins["id"]).await;
    assert_eq!(bins["recurrence"]["next"], "2026-11-23");
    post(
        &mut server,
        &mut bob,
        &format!("/api/v1/tasks/{}/complete", bins["id"]),
    )
    .await;

    let tasks = all_tasks(&mut server, &mut bob, &inbox).await;
    assert_eq!(tasks.len(), 2, "one occurrence, not three");
    let open: Vec<&Value> = tasks
        .iter()
        .filter(|task| task["state"] == "open")
        .collect();
    assert_eq!(open.len(), 1);
    assert_eq!(open[0]["recurrence"]["occurrence"], "2026-11-23");
}

#[cot::test]
async fn a_monday_task_done_the_sunday_before_comes_back_a_week_after_that_monday() {
    let mut server = TestServer::new(SUNDAY).await;
    let mut bob = server.user("bob").await;

    // made on a Sunday, it is for the next day, and appears then
    let vacuum = quick_add(&mut server, &mut bob, "vacuum every mon ~30min").await;
    assert_eq!(vacuum["recurrence"]["occurrence"], "2026-11-02");
    assert_eq!(vacuum["start_date"], "2026-11-02");

    let done = post(
        &mut server,
        &mut bob,
        &format!("/api/v1/tasks/{}/complete", vacuum["id"]),
    )
    .await;
    let next = task(&mut server, &mut bob, &done["recurrence"]["next_id"]).await;
    assert_eq!(next["recurrence"]["occurrence"], "2026-11-09");
    assert_eq!(next["start_date"], "2026-11-09");
    assert_eq!(next["effort"], 0.5);
}

#[cot::test]
async fn a_shared_recurring_task_comes_back_unassigned_unless_it_keeps_its_assignee() {
    let mut server = TestServer::new(SUNDAY).await;
    let mut anna = server.user("anna").await;
    let mut ben = server.user("ben").await;
    let house = send(
        &mut server,
        &mut anna,
        "POST",
        "/api/v1/categories",
        Some(json!({ "name": "House" })),
        StatusCode::CREATED,
    )
    .await;
    send(
        &mut server,
        &mut anna,
        "POST",
        &format!("/api/v1/categories/{}/members", house["id"]),
        Some(json!({ "username": "ben" })),
        StatusCode::CREATED,
    )
    .await;
    let ben_id = get(&mut server, &mut ben, "/api/v1/me").await["id"].clone();

    // the quick-add way: unassigned next time
    let vacuum = quick_add(&mut server, &mut anna, "vacuum every sun #house @ben").await;
    assert_eq!(vacuum["assignee_id"], ben_id);
    assert_eq!(vacuum["recurrence"]["keep_assignee"], false);
    let done = post(
        &mut server,
        &mut ben,
        &format!("/api/v1/tasks/{}/complete", vacuum["id"]),
    )
    .await;
    let next = task(&mut server, &mut ben, &done["recurrence"]["next_id"]).await;
    assert_eq!(next["recurrence"]["occurrence"], "2026-11-08");
    assert_eq!(next["assignee_id"], Value::Null);

    // with "keep assignee", Ben's again
    let bins = create(
        &mut server,
        &mut anna,
        json!({
            "title": "bins",
            "category_id": house["id"],
            "assignee_id": ben_id,
            "recurrence": {
                "schedule": { "type": "weeks", "every": 1, "on": ["sunday"] },
                "keep_assignee": true,
            },
        }),
    )
    .await;
    let done = post(
        &mut server,
        &mut ben,
        &format!("/api/v1/tasks/{}/complete", bins["id"]),
    )
    .await;
    let next = task(&mut server, &mut ben, &done["recurrence"]["next_id"]).await;
    assert_eq!(next["assignee_id"], ben_id);
    assert_eq!(next["recurrence"]["keep_assignee"], true);

    // a week later, the vacuuming is up for grabs and the bins are Ben's
    server.clock.advance(days(7));
    assert_eq!(
        titles(&mut server, &mut ben, "/api/v1/up-for-grabs").await,
        ["vacuum"]
    );
    assert_eq!(
        titles(&mut server, &mut ben, "/api/v1/whenever").await,
        ["bins"]
    );

    // the switch can be turned off again
    let next = send(
        &mut server,
        &mut ben,
        "PATCH",
        &format!("/api/v1/tasks/{}", next["id"]),
        Some(json!({
            "recurrence": {
                "schedule": { "type": "weeks", "every": 1, "on": ["sunday"] },
                "keep_assignee": false,
            },
        })),
        StatusCode::OK,
    )
    .await;
    assert_eq!(next["recurrence"]["keep_assignee"], false);
    assert_eq!(next["recurrence"]["occurrence"], "2026-11-08");
}

#[cot::test]
async fn each_occurrence_gets_fresh_sub_tasks_and_the_same_deadline_offset() {
    let mut server = TestServer::new(SUNDAY).await;
    let mut bob = server.user("bob").await;

    // on the 1st, due on the 5th
    let rent = create(
        &mut server,
        &mut bob,
        json!({
            "title": "pay rent",
            "deadline": { "type": "hard", "date": "2026-11-05" },
            "recurrence": { "schedule": { "type": "month_day", "every": 1, "day": 1 } },
        }),
    )
    .await;
    assert_eq!(rent["recurrence"]["occurrence"], "2026-11-01");
    for (title, effort) in [("check the statement", 1.0), ("transfer", 0.5)] {
        create(
            &mut server,
            &mut bob,
            json!({ "title": title, "parent_id": rent["id"], "effort": effort }),
        )
        .await;
    }
    let call = create(
        &mut server,
        &mut bob,
        json!({ "title": "call the landlord", "parent_id": rent["id"] }),
    )
    .await;
    post(
        &mut server,
        &mut bob,
        &format!("/api/v1/tasks/{}/reject", call["id"]),
    )
    .await;
    let sub_tasks = get(
        &mut server,
        &mut bob,
        &format!("/api/v1/tasks/{}/sub-tasks", rent["id"]),
    )
    .await;
    let statement = sub_tasks[0]["id"].clone();
    send(
        &mut server,
        &mut bob,
        "POST",
        &format!("/api/v1/tasks/{statement}/check-ins"),
        Some(json!({ "duration": 0.5 })),
        StatusCode::CREATED,
    )
    .await;

    // a task with open sub-tasks is completed with them
    server.clock.advance(days(2));
    let (status, _) = bob
        .post(
            &mut server,
            &format!("/api/v1/tasks/{}/complete", rent["id"]),
            Value::Null,
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    let done = post(
        &mut server,
        &mut bob,
        &format!("/api/v1/tasks/{}/complete?with_sub_tasks=true", rent["id"]),
    )
    .await;

    let next = task(&mut server, &mut bob, &done["recurrence"]["next_id"]).await;
    assert_eq!(next["recurrence"]["occurrence"], "2026-12-01");
    assert_eq!(next["start_date"], "2026-12-01");
    assert_eq!(next["due"], "2026-12-05");
    assert_eq!(next["time_spent"], 0.0);
    assert_eq!(next["remaining_effort"], 1.5);
    let copies = get(
        &mut server,
        &mut bob,
        &format!("/api/v1/tasks/{}/sub-tasks?state=all", next["id"]),
    )
    .await;
    let copies: Vec<(&str, &str, f64)> = copies
        .as_array()
        .unwrap()
        .iter()
        .map(|task| {
            (
                task["title"].as_str().unwrap(),
                task["state"].as_str().unwrap(),
                task["remaining_effort"].as_f64().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        copies,
        [
            ("check the statement", "open", 1.0),
            ("transfer", "open", 0.5)
        ]
    );
}

#[cot::test]
#[expect(
    clippy::too_many_lines,
    reason = "the scenario reads best in one piece"
)]
async fn skipping_brings_the_next_one_and_rejecting_or_deleting_ends_the_routine() {
    let mut server = TestServer::new(SUNDAY).await;
    let mut bob = server.user("bob").await;

    // skipped ahead of time, before it appears
    let vacuum = quick_add(&mut server, &mut bob, "vacuum every mon").await;
    let sub_task = create(
        &mut server,
        &mut bob,
        json!({ "title": "empty the bag", "parent_id": vacuum["id"] }),
    )
    .await;
    let skipped = post(
        &mut server,
        &mut bob,
        &format!("/api/v1/tasks/{}/skip", vacuum["id"]),
    )
    .await;
    assert_eq!(skipped["state"], "skipped");
    assert_eq!(
        task(&mut server, &mut bob, &sub_task["id"]).await["state"],
        "skipped"
    );
    let next = task(&mut server, &mut bob, &skipped["recurrence"]["next_id"]).await;
    assert_eq!(next["recurrence"]["occurrence"], "2026-11-09");
    // a skipped sub-task comes back with the next one
    assert_eq!(next["open_sub_tasks"], 1);

    // a one-off task can't be skipped
    let one_off = create(&mut server, &mut bob, json!({ "title": "call mum" })).await;
    let (status, _) = bob
        .post(
            &mut server,
            &format!("/api/v1/tasks/{}/skip", one_off["id"]),
            Value::Null,
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT);

    // rejecting ends the routine
    let rejected = post(
        &mut server,
        &mut bob,
        &format!("/api/v1/tasks/{}/reject?with_sub_tasks=true", next["id"]),
    )
    .await;
    assert_eq!(rejected["state"], "rejected");
    assert_eq!(rejected["recurrence"]["next_id"], Value::Null);
    let inbox = vacuum["category_id"].clone();
    let open = |tasks: Vec<Value>| -> Vec<String> {
        tasks
            .into_iter()
            .filter(|task| task["state"] == "open")
            .map(|task| task["title"].as_str().unwrap().to_owned())
            .collect()
    };
    assert_eq!(
        open(all_tasks(&mut server, &mut bob, &inbox).await),
        ["call mum"]
    );

    // stopping it makes a one-off task
    let dishes = quick_add(&mut server, &mut bob, "dishes every day").await;
    let dishes = send(
        &mut server,
        &mut bob,
        "PATCH",
        &format!("/api/v1/tasks/{}", dishes["id"]),
        Some(json!({ "recurrence": null })),
        StatusCode::OK,
    )
    .await;
    assert_eq!(dishes["recurrence"], Value::Null);
    let done = post(
        &mut server,
        &mut bob,
        &format!("/api/v1/tasks/{}/complete", dishes["id"]),
    )
    .await;
    assert_eq!(done["recurrence"], Value::Null);

    // deleting ends it too
    let laundry = quick_add(&mut server, &mut bob, "laundry every sat").await;
    send(
        &mut server,
        &mut bob,
        "DELETE",
        &format!("/api/v1/tasks/{}", laundry["id"]),
        None,
        StatusCode::NO_CONTENT,
    )
    .await;
    assert_eq!(
        open(all_tasks(&mut server, &mut bob, &inbox).await),
        ["call mum"]
    );

    // a closed task can't start recurring
    let (status, _) = bob
        .patch(
            &mut server,
            &format!("/api/v1/tasks/{}", done["id"]),
            json!({ "recurrence": { "schedule": { "type": "days", "every": 1 } } }),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    // nor recur on a schedule that isn't one
    let (status, _) = bob
        .post(
            &mut server,
            "/api/v1/tasks",
            json!({
                "title": "x",
                "recurrence": { "schedule": { "type": "weeks", "every": 1, "on": [] } },
            }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[cot::test]
async fn small_recurring_tasks_get_no_pacing_and_the_margin_has_a_switch_for_them() {
    let mut server = TestServer::new(SUNDAY).await;
    let mut bob = server.user("bob").await;
    send(
        &mut server,
        &mut bob,
        "PUT",
        "/api/v1/me/free-time",
        Some(json!({ "week": { "type": "every_day", "hours": 4.0 }, "overrides": [] })),
        StatusCode::OK,
    )
    .await;

    // under 4 h, a recurring task gets no pacing nudges (F6)
    let review = quick_add(&mut server, &mut bob, "weekly review every sun due sat ~2h").await;
    assert_eq!(review["pacing"], Value::Null);
    let one_off = quick_add(&mut server, &mut bob, "tax return due sat ~2h").await;
    assert!(one_off["pacing"].is_object());
    let big = quick_add(&mut server, &mut bob, "deep clean every sun due sat ~8h").await;
    assert!(big["pacing"].is_object());
    // the limit is the user's
    let limits = json!({
        "tight_percent": 80,
        "stalled_effort": 8.0,
        "stalled_days": 7,
        "recurring_effort": 1.0,
    });
    send(
        &mut server,
        &mut bob,
        "PATCH",
        "/api/v1/me",
        Some(json!({ "pacing_limits": limits })),
        StatusCode::OK,
    )
    .await;
    assert!(task(&mut server, &mut bob, &review["id"]).await["pacing"].is_object());

    // half of 8 h is 4 h, a day of free time; recurring tasks don't get it unless turned on (M6)
    let mut margin = json!({
        "ranges": [{ "from": 0.0, "percent": 50 }],
        "soft_deadlines": true,
        "recurring": false,
        "categories": [],
    });
    send(
        &mut server,
        &mut bob,
        "PUT",
        "/api/v1/me/margin",
        Some(margin.clone()),
        StatusCode::OK,
    )
    .await;
    let big = task(&mut server, &mut bob, &big["id"]).await;
    assert_eq!(big["due"], "2026-11-07");
    assert_eq!(big["effective_due"], "2026-11-07");
    margin["recurring"] = json!(true);
    send(
        &mut server,
        &mut bob,
        "PUT",
        "/api/v1/me/margin",
        Some(margin),
        StatusCode::OK,
    )
    .await;
    let big = task(&mut server, &mut bob, &big["id"]).await;
    assert_eq!(big["effective_due"], "2026-11-06");
}

#[cot::test]
async fn a_schedule_shows_its_dates_before_it_is_saved() {
    let mut server = TestServer::new(SUNDAY).await;
    let mut bob = server.user("bob").await;
    let dates = send(
        &mut server,
        &mut bob,
        "POST",
        "/api/v1/schedules/preview",
        Some(json!({
            "schedule": { "type": "weeks", "every": 1, "on": ["monday"] },
        })),
        StatusCode::OK,
    )
    .await;
    assert_eq!(
        dates,
        json!({
            "occurrence": "2026-11-02",
            "next": "2026-11-09",
            "upcoming": ["2026-11-09", "2026-11-16", "2026-11-23"],
        })
    );
    let dates = send(
        &mut server,
        &mut bob,
        "POST",
        "/api/v1/schedules/preview",
        Some(json!({
            "schedule": { "type": "month_weekday", "every": 1, "nth": "last", "weekday": "friday" },
            "occurrence": "2026-10-30",
        })),
        StatusCode::OK,
    )
    .await;
    assert_eq!(dates["next"], "2026-11-27");
    assert_eq!(
        dates["upcoming"],
        json!(["2026-11-27", "2026-12-25", "2027-01-29"])
    );
    let (status, _) = bob
        .post(
            &mut server,
            "/api/v1/schedules/preview",
            json!({ "schedule": { "type": "month_day", "every": 1, "day": 32 } }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}
