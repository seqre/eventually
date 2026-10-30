//! The M1a scenario (docs/MILESTONES.md): through the API alone, the admin creates a user, who
//! creates "University → Course X", adds tasks with and without deadlines, completes one, rejects
//! one and lists both as closed, and every one of those changes is in the event stream. The same
//! calls also work with an API token instead of a login session, and the nightly backup is
//! written once the faked clock passes its time.

mod common;

use common::{Session, TestServer};
use cot::StatusCode;
use jiff::SignedDuration;
use serde_json::{Value, json};

const NOW: &str = "2026-10-25T12:00:00Z";

/// Runs the scenario as `user` and checks the event stream.
#[expect(
    clippy::too_many_lines,
    reason = "the scenario reads best in one piece"
)]
async fn scenario(server: &mut TestServer, user: &mut Session) {
    let earlier_events = eventually::events::all(server.client.context().database())
        .await
        .unwrap()
        .len();
    let me = user
        .ok(server, "GET", "/api/v1/me", None, StatusCode::OK)
        .await;
    let user_id = me["id"].as_i64().unwrap();
    assert_eq!(me["time_zone"], "Europe/Warsaw");

    let university = user
        .ok(
            server,
            "POST",
            "/api/v1/categories",
            Some(json!({ "name": "University" })),
            StatusCode::CREATED,
        )
        .await;
    let course = user
        .ok(
            server,
            "POST",
            "/api/v1/categories",
            Some(json!({ "name": "Course X", "parent_id": university["id"] })),
            StatusCode::CREATED,
        )
        .await;
    assert_eq!(course["parent_id"], university["id"]);

    let course_tasks = format!("/api/v1/categories/{}/tasks", course["id"]);
    let mut tasks = Vec::new();
    for (title, deadline) in [
        ("Read chapter 3", Some("2026-11-02")),
        ("Hand in exercise sheet", Some("2026-10-30")),
        ("Ask about the exam date", None),
    ] {
        let deadline = deadline.map(|date| json!({ "type": "hard", "date": date }));
        let task = user
            .ok(
                server,
                "POST",
                "/api/v1/tasks",
                Some(json!({ "title": title, "category_id": course["id"], "deadline": deadline })),
                StatusCode::CREATED,
            )
            .await;
        assert_eq!(task["state"], "open");
        assert_eq!(task["deadline"], deadline.unwrap_or(Value::Null));
        tasks.push(task);
    }

    let completed = user
        .ok(
            server,
            "POST",
            &format!("/api/v1/tasks/{}/complete", tasks[1]["id"]),
            None,
            StatusCode::OK,
        )
        .await;
    assert_eq!(completed["state"], "completed");
    assert_eq!(completed["closed"], "2026-10-25T12:00:00Z");
    let rejected = user
        .ok(
            server,
            "POST",
            &format!("/api/v1/tasks/{}/reject", tasks[2]["id"]),
            None,
            StatusCode::OK,
        )
        .await;
    assert_eq!(rejected["state"], "rejected");

    // closed tasks are left out of the list, but can still be listed (K4)
    let open = user
        .ok(server, "GET", &course_tasks, None, StatusCode::OK)
        .await;
    assert_eq!(titles(&open), ["Read chapter 3"]);
    let closed = user
        .ok(
            server,
            "GET",
            &format!("{course_tasks}?state=closed"),
            None,
            StatusCode::OK,
        )
        .await;
    assert_eq!(
        titles(&closed),
        ["Hand in exercise sheet", "Ask about the exam date"]
    );

    // every change is in the event stream, made by the user
    let events = eventually::events::all(server.client.context().database())
        .await
        .unwrap();
    let mine: Vec<&str> = events[earlier_events..]
        .iter()
        .map(|event| {
            assert_eq!(event.actor, Some(user_id), "{event:?}");
            event.action.as_str()
        })
        .collect();
    assert_eq!(
        mine,
        [
            "category.created",
            "category.created",
            "task.created",
            "task.created",
            "task.created",
            "task.completed",
            "task.rejected",
        ]
    );
    let completion = events
        .iter()
        .find(|event| event.action == "task.completed")
        .unwrap();
    assert_eq!(completion.entity, "task");
    assert_eq!(completion.entity_id, tasks[1]["id"].as_i64().unwrap());
    let before: Value = serde_json::from_str(completion.before.as_deref().unwrap()).unwrap();
    let after: Value = serde_json::from_str(completion.after.as_deref().unwrap()).unwrap();
    assert_eq!(before["state"], "open");
    assert_eq!(after["state"], "completed");

    // the admin created the account, together with its Inbox
    let account: Vec<&str> = events
        .iter()
        .filter(|event| event.entity_id == user_id && event.entity == "user")
        .map(|event| event.action.as_str())
        .collect();
    assert_eq!(account, ["user.created"]);
}

fn titles(tasks: &Value) -> Vec<&str> {
    tasks
        .as_array()
        .unwrap()
        .iter()
        .map(|task| task["title"].as_str().unwrap())
        .collect()
}

#[cot::test]
async fn scenario_with_a_login_session() {
    let mut server = TestServer::new(NOW).await;
    let mut user = server.user("bob").await;

    scenario(&mut server, &mut user).await;
}

#[cot::test]
async fn scenario_with_an_api_token() {
    let mut server = TestServer::new(NOW).await;
    let mut session = server.user("bob").await;
    let created = session
        .ok(
            &mut server,
            "POST",
            "/api/v1/tokens",
            Some(json!({ "name": "script" })),
            StatusCode::CREATED,
        )
        .await;

    let mut token = Session::with_token(created["secret"].as_str().unwrap());
    scenario(&mut server, &mut token).await;
}

#[cot::test]
async fn nightly_backup_is_written_once_the_clock_passes_its_time() {
    let dir = tempfile::tempdir().unwrap();
    let mut server = TestServer::in_dir(NOW, dir.path()).await;
    let backups = dir.path().join("backups");
    let names = || {
        let mut names: Vec<String> = std::fs::read_dir(&backups)
            .map(|entries| {
                entries
                    .map(|entry| entry.unwrap().file_name().into_string().unwrap())
                    .collect()
            })
            .unwrap_or_default();
        names.sort();
        names
    };

    assert_eq!(server.client.run_due_tasks().await.unwrap(), 0);
    assert!(names().is_empty());

    // the backup runs at 03:00 in the server's time zone, so a day later it has run once, and
    // the notifications' sweep with it
    server.clock.advance(SignedDuration::from_hours(24));
    assert_eq!(server.client.run_due_tasks().await.unwrap(), 2);
    let first = names();
    assert_eq!(first.len(), 1);
    assert!(first[0].starts_with("nightly-2026"), "{first:?}");

    // the backup is a database with the admin account in it
    let backup = cot::db::Database::new(format!("sqlite://{}", backups.join(&first[0]).display()))
        .await
        .unwrap();
    let admin = cot::auth::db::DatabaseUser::get_by_username(&backup, common::ADMIN)
        .await
        .unwrap();
    assert!(admin.is_some());

    // only the newest week is kept
    for _ in 0..8 {
        server.clock.advance(SignedDuration::from_hours(24));
        server.client.run_due_tasks().await.unwrap();
    }
    assert_eq!(names().len(), 7);
    assert!(!names().contains(&first[0]));
}
