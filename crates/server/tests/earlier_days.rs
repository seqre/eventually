//! Work and closes on an earlier day: a check-in can say the day the work was done (T5), and a
//! closed task can be moved to the day it was really closed, with what closed together with it
//! and the next occurrence it made (K9).

mod common;

use common::{Session, TestServer};
use cot::StatusCode;
use jiff::SignedDuration;
use serde_json::{Value, json};

/// Half past one at night on Thursday, 12 November 2026, in Warsaw.
const NOW: &str = "2026-11-12T00:30:00Z";

async fn create(server: &mut TestServer, user: &mut Session, body: Value) -> Value {
    user.ok(
        server,
        "POST",
        "/api/v1/tasks",
        Some(body),
        StatusCode::CREATED,
    )
    .await
}

async fn act(server: &mut TestServer, user: &mut Session, task: &Value, action: &str) -> Value {
    let path = format!("/api/v1/tasks/{}/{action}", task["id"]);
    user.ok(server, "POST", &path, None, StatusCode::OK).await
}

async fn get(server: &mut TestServer, user: &mut Session, task: &Value) -> Value {
    let path = format!("/api/v1/tasks/{}", task["id"]);
    user.ok(server, "GET", &path, None, StatusCode::OK).await
}

async fn closed_on(
    server: &mut TestServer,
    user: &mut Session,
    task: &Value,
    day: &str,
) -> (StatusCode, Value) {
    let path = format!("/api/v1/tasks/{}/closed-on", task["id"]);
    user.post(server, &path, json!({ "on": day })).await
}

async fn last_action(server: &TestServer) -> String {
    let events = eventually::events::all(server.client.context().database())
        .await
        .unwrap();
    events.last().unwrap().action.clone()
}

#[cot::test]
async fn a_check_in_goes_on_the_day_the_work_was_done() {
    let mut server = TestServer::new(NOW).await;
    let mut bob = server.user("bob").await;
    let essay = create(
        &mut server,
        &mut bob,
        json!({ "title": "Essay", "effort": 4 }),
    )
    .await;
    let check_ins = format!("/api/v1/tasks/{}/check-ins", essay["id"]);

    // from 23:00 until past midnight, logged after it
    let late = bob
        .ok(
            &mut server,
            "POST",
            &check_ins,
            Some(json!({ "duration": 2, "on": "2026-11-11" })),
            StatusCode::CREATED,
        )
        .await;
    assert_eq!(late["at"], "2026-11-11T00:30:00Z");
    let today = bob
        .ok(
            &mut server,
            "POST",
            &check_ins,
            Some(json!({ "duration": 0.5, "on": "2026-11-12" })),
            StatusCode::CREATED,
        )
        .await;
    assert_eq!(today["at"], NOW);
    let (status, body) = bob
        .post(
            &mut server,
            &check_ins,
            json!({ "duration": 1, "on": "2026-11-13" }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");

    let essay = get(&mut server, &mut bob, &essay).await;
    assert_eq!(essay["time_spent"], 2.5);
    assert_eq!(essay["remaining_effort"], 1.5);
    let days = bob
        .ok(
            &mut server,
            "GET",
            "/api/v1/me/pacing/days?from=2026-11-11&to=2026-11-12",
            None,
            StatusCode::OK,
        )
        .await;
    assert_eq!(days["earliest"], "2026-11-11");
    assert_eq!(days["days"][0]["date"], "2026-11-11");
    assert_eq!(days["days"][0]["logged"], 2.0);
    assert_eq!(days["days"][1]["logged"], 0.5);
}

#[cot::test]
async fn a_closed_task_moves_to_its_day_with_what_closed_together_with_it() {
    let mut server = TestServer::new(NOW).await;
    let mut bob = server.user("bob").await;
    let move_out = create(&mut server, &mut bob, json!({ "title": "Move out" })).await;
    let parent = json!({ "title": "Pack", "parent_id": move_out["id"] });
    let pack = create(&mut server, &mut bob, parent).await;
    let parent = json!({ "title": "Clean", "parent_id": move_out["id"] });
    let clean = create(&mut server, &mut bob, parent).await;

    act(&mut server, &mut bob, &pack, "complete").await;
    server.clock.advance(SignedDuration::from_mins(5));
    act(
        &mut server,
        &mut bob,
        &move_out,
        "complete?with_sub_tasks=true",
    )
    .await;

    let (status, moved) = closed_on(&mut server, &mut bob, &move_out, "2026-11-10").await;
    assert_eq!(status, StatusCode::OK, "{moved}");
    assert_eq!(moved["closed"], "2026-11-10T00:35:00Z");
    assert_eq!(moved["state"], "completed");
    assert_eq!(last_action(&server).await, "task.close_moved");
    let clean_now = get(&mut server, &mut bob, &clean).await;
    assert_eq!(clean_now["closed"], "2026-11-10T00:35:00Z");
    let pack_now = get(&mut server, &mut bob, &pack).await;
    assert_eq!(pack_now["closed"], NOW);

    // a sub-task moves with its parent, not on its own
    let (status, body) = closed_on(&mut server, &mut bob, &clean, "2026-11-09").await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");

    // the same day again changes nothing, and the future isn't a day it was closed
    let (status, _) = closed_on(&mut server, &mut bob, &move_out, "2026-11-10").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(last_action(&server).await, "task.close_moved");
    let (status, body) = closed_on(&mut server, &mut bob, &move_out, "2026-11-13").await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");

    // taking it back still knows what closed together with it
    act(&mut server, &mut bob, &move_out, "reopen").await;
    assert_eq!(get(&mut server, &mut bob, &clean).await["state"], "open");
    assert_eq!(
        get(&mut server, &mut bob, &pack).await["state"],
        "completed"
    );
    let (status, body) = closed_on(&mut server, &mut bob, &move_out, "2026-11-10").await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
}

#[cot::test]
async fn the_next_occurrence_moves_with_the_day_it_was_closed() {
    let mut server = TestServer::new(NOW).await;
    let mut bob = server.user("bob").await;
    let routine = create(
        &mut server,
        &mut bob,
        json!({
            "title": "Water the plants",
            "recurrence": { "schedule": { "type": "after", "count": 7, "unit": "days" } },
        }),
    )
    .await;
    let occurrence = |task: &Value| task["recurrence"]["occurrence"].clone();

    // told on Sunday the 15th that it was done; then it turns out it was done on the 12th
    server.clock.advance(SignedDuration::from_hours(3 * 24));
    let completed = act(&mut server, &mut bob, &routine, "complete").await;
    let first_next = json!({ "id": completed["recurrence"]["next_id"] });
    assert_eq!(
        occurrence(&get(&mut server, &mut bob, &first_next).await),
        "2026-11-22"
    );
    let (status, moved) = closed_on(&mut server, &mut bob, &routine, "2026-11-12").await;
    assert_eq!(status, StatusCode::OK, "{moved}");
    let next = json!({ "id": moved["recurrence"]["next_id"] });
    assert_ne!(next["id"], first_next["id"]);
    assert_eq!(
        occurrence(&get(&mut server, &mut bob, &next).await),
        "2026-11-19"
    );
    let (status, _) = bob
        .get(&mut server, &format!("/api/v1/tasks/{}", first_next["id"]))
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // a day before the occurrence's own brings the next one no closer, so it stays
    let (status, moved) = closed_on(&mut server, &mut bob, &routine, "2026-11-11").await;
    assert_eq!(status, StatusCode::OK, "{moved}");
    assert_eq!(moved["recurrence"]["next_id"], next["id"]);

    // once the next one has been worked on, the day can't move it any more
    let check_ins = format!("/api/v1/tasks/{}/check-ins", next["id"]);
    bob.ok(
        &mut server,
        "POST",
        &check_ins,
        Some(json!({ "duration": 0.25 })),
        StatusCode::CREATED,
    )
    .await;
    let (status, body) = closed_on(&mut server, &mut bob, &routine, "2026-11-14").await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert_eq!(
        get(&mut server, &mut bob, &routine).await["closed"],
        moved["closed"]
    );
}

#[cot::test]
async fn others_tasks_are_not_found() {
    let mut server = TestServer::new(NOW).await;
    let mut bob = server.user("bob").await;
    let mut eve = server.user("eve").await;
    let secret = create(&mut server, &mut bob, json!({ "title": "Secret" })).await;
    act(&mut server, &mut bob, &secret, "complete").await;

    let (status, _) = closed_on(&mut server, &mut eve, &secret, "2026-11-11").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}
