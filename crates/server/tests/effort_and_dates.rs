//! The M2a scenario (docs/MILESTONES.md): through the API, a 10 h task with a soft deadline "next
//! week" is quick-added, two check-ins of 1 h leave 8 h remaining and 2 h spent, and a task with a
//! future start date stays out of active lists until the faked clock reaches that date.

mod common;

use common::TestServer;
use cot::StatusCode;
use jiff::SignedDuration;
use serde_json::{Value, json};

/// A Wednesday, 11:00 in Warsaw.
const NOW: &str = "2026-10-28T10:00:00Z";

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

    let university = bob
        .ok(
            &mut server,
            "POST",
            "/api/v1/categories",
            Some(json!({ "name": "University" })),
            StatusCode::CREATED,
        )
        .await;
    let course = bob
        .ok(
            &mut server,
            "POST",
            "/api/v1/categories",
            Some(json!({ "name": "Course X", "parent_id": university["id"] })),
            StatusCode::CREATED,
        )
        .await;

    // quick-add: what the line says, then the task created from it
    let parsed = bob
        .ok(
            &mut server,
            "POST",
            "/api/v1/tasks/parse",
            Some(json!({ "text": "read chapter 3 #course-x ~10h next week" })),
            StatusCode::OK,
        )
        .await;
    assert_eq!(
        parsed,
        json!({
            "title": "read chapter 3",
            "description": null,
            "category_id": course["id"],
            "parent_id": null,
            "deadline": { "type": "soft", "window": "week", "start": "2026-11-02" },
            "start_date": null,
            "effort": 10.0,
            "assignee_id": null,
            "recurrence": null,
        })
    );
    let task = bob
        .ok(
            &mut server,
            "POST",
            "/api/v1/tasks",
            Some(parsed),
            StatusCode::CREATED,
        )
        .await;
    assert_eq!(task["due"], "2026-11-08");
    assert_eq!(task["effort"], 10.0);
    assert_eq!(task["remaining_effort"], 10.0);
    assert_eq!(task["time_spent"], 0.0);

    // two check-ins of an hour
    let check_ins = format!("/api/v1/tasks/{}/check-ins", task["id"]);
    for _ in 0..2 {
        let check_in = bob
            .ok(
                &mut server,
                "POST",
                &check_ins,
                Some(json!({ "duration": 1.0 })),
                StatusCode::CREATED,
            )
            .await;
        assert_eq!(check_in["duration"], 1.0);
        assert_eq!(check_in["at"], NOW);
    }
    let task = bob
        .ok(
            &mut server,
            "GET",
            &format!("/api/v1/tasks/{}", task["id"]),
            None,
            StatusCode::OK,
        )
        .await;
    assert_eq!(task["effort"], 10.0);
    assert_eq!(task["remaining_effort"], 8.0);
    assert_eq!(task["time_spent"], 2.0);
    let logged = bob
        .ok(&mut server, "GET", &check_ins, None, StatusCode::OK)
        .await;
    assert_eq!(logged.as_array().unwrap().len(), 2);

    // a task that can't be started before Friday
    let course_tasks = format!("/api/v1/categories/{}/tasks", course["id"]);
    let later = bob
        .ok(
            &mut server,
            "POST",
            "/api/v1/tasks",
            Some(json!({
                "title": "Register for the exam",
                "category_id": course["id"],
                "start_date": "2026-10-30",
            })),
            StatusCode::CREATED,
        )
        .await;
    assert_eq!(later["start_date"], "2026-10-30");

    let open = bob
        .ok(&mut server, "GET", &course_tasks, None, StatusCode::OK)
        .await;
    assert_eq!(titles(&open), ["read chapter 3"]);
    assert_eq!(open[0]["time_spent"], 2.0);
    let upcoming = bob
        .ok(
            &mut server,
            "GET",
            &format!("{course_tasks}?state=upcoming"),
            None,
            StatusCode::OK,
        )
        .await;
    assert_eq!(titles(&upcoming), ["Register for the exam"]);

    // Thursday: still not started
    server.clock.advance(SignedDuration::from_hours(24));
    let open = bob
        .ok(&mut server, "GET", &course_tasks, None, StatusCode::OK)
        .await;
    assert_eq!(titles(&open), ["read chapter 3"]);

    // just after midnight on Friday in Warsaw, while it is still Thursday in UTC
    server.clock.set("2026-10-29T23:30:00Z".parse().unwrap());
    let open = bob
        .ok(&mut server, "GET", &course_tasks, None, StatusCode::OK)
        .await;
    assert_eq!(titles(&open), ["read chapter 3", "Register for the exam"]);
    let upcoming = bob
        .ok(
            &mut server,
            "GET",
            &format!("{course_tasks}?state=upcoming"),
            None,
            StatusCode::OK,
        )
        .await;
    assert!(upcoming.as_array().unwrap().is_empty());

    // every change is in the event stream; check-ins show up as changes of the task
    let events = eventually::events::all(server.client.context().database())
        .await
        .unwrap();
    let actions: Vec<&str> = events[earlier_events..]
        .iter()
        .map(|event| event.action.as_str())
        .collect();
    assert_eq!(
        actions,
        [
            "category.created",
            "category.created",
            "task.created",
            "task.checked_in",
            "task.checked_in",
            "task.created",
        ]
    );
    let second = events
        .iter()
        .filter(|event| event.action == "task.checked_in")
        .nth(1)
        .unwrap();
    let before: Value = serde_json::from_str(second.before.as_deref().unwrap()).unwrap();
    let after: Value = serde_json::from_str(second.after.as_deref().unwrap()).unwrap();
    assert_eq!(
        (&before["remaining_effort"], &before["time_spent"]),
        (&json!(9.0), &json!(1.0))
    );
    assert_eq!(
        (&after["remaining_effort"], &after["time_spent"]),
        (&json!(8.0), &json!(2.0))
    );
}

fn titles(tasks: &Value) -> Vec<&str> {
    tasks
        .as_array()
        .unwrap()
        .iter()
        .map(|task| task["title"].as_str().unwrap())
        .collect()
}
