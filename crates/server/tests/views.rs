//! What the table and Gantt views need (V1–V3, T8).
//!
//! The M7a scenario (docs/MILESTONES.md): one request per view returns everything needed to draw
//! it. "University" holds a thesis with two chapters, one of which starts next month, and a task
//! without a deadline that starts next week; with `upcoming`, the category's list, its subtree,
//! Next up and Whenever bring those in too, each with its start or creation date and both its
//! real and its effective deadline.

mod common;

use common::{Session, TestServer};
use cot::StatusCode;
use serde_json::{Value, json};

// a Wednesday, 11:00 in Warsaw
const NOW: &str = "2026-10-28T10:00:00Z";

async fn create(server: &mut TestServer, user: &mut Session, path: &str, body: Value) -> Value {
    user.ok(server, "POST", path, Some(body), StatusCode::CREATED)
        .await
}

async fn get(server: &mut TestServer, user: &mut Session, path: &str) -> Vec<Value> {
    let list = user.ok(server, "GET", path, None, StatusCode::OK).await;
    list.as_array().unwrap().clone()
}

/// The titles of a list, in order, each with the title of its parent if it comes in the list.
fn titles(tasks: &[Value]) -> Vec<String> {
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

fn find<'a>(tasks: &'a [Value], title: &str) -> &'a Value {
    tasks
        .iter()
        .find(|task| task["title"] == title)
        .unwrap_or_else(|| panic!("{title} isn't in the list"))
}

#[cot::test]
#[expect(
    clippy::too_many_lines,
    reason = "the scenario reads best in one piece"
)]
async fn scenario() {
    let mut server = TestServer::new(NOW).await;
    let mut bob = server.user("bob").await;
    bob.ok(
        &mut server,
        "PUT",
        "/api/v1/me/free-time",
        Some(json!({ "week": { "type": "every_day", "hours": 4.0 }, "overrides": [] })),
        StatusCode::OK,
    )
    .await;
    bob.ok(
        &mut server,
        "PUT",
        "/api/v1/me/margin",
        Some(
            json!({ "ranges": [{ "from": 10.0, "percent": 20 }], "soft_deadlines": false,
                     "categories": [] }),
        ),
        StatusCode::OK,
    )
    .await;

    let university = create(
        &mut server,
        &mut bob,
        "/api/v1/categories",
        json!({ "name": "University" }),
    )
    .await;
    let course = create(
        &mut server,
        &mut bob,
        "/api/v1/categories",
        json!({ "name": "Course X", "parent_id": university["id"] }),
    )
    .await;
    let thesis = create(
        &mut server,
        &mut bob,
        "/api/v1/tasks",
        json!({ "title": "Thesis", "effort": 20, "category_id": university["id"],
                "deadline": { "type": "hard", "date": "2026-12-15" } }),
    )
    .await;
    create(
        &mut server,
        &mut bob,
        "/api/v1/tasks",
        json!({ "title": "Chapter 1", "effort": 6, "parent_id": thesis["id"],
                "deadline": { "type": "hard", "date": "2026-11-20" } }),
    )
    .await;
    create(
        &mut server,
        &mut bob,
        "/api/v1/tasks",
        json!({ "title": "Chapter 2", "effort": 4, "parent_id": thesis["id"],
                "start_date": "2026-11-23",
                "deadline": { "type": "hard", "date": "2026-12-10" } }),
    )
    .await;
    create(
        &mut server,
        &mut bob,
        "/api/v1/tasks",
        json!({ "title": "Register for the exam", "category_id": university["id"] }),
    )
    .await;
    create(
        &mut server,
        &mut bob,
        "/api/v1/tasks",
        json!({ "title": "Read for the seminar", "effort": 3, "category_id": course["id"],
                "start_date": "2026-11-04" }),
    )
    .await;

    // the list leaves out what hasn't started yet (T8)
    let tasks = format!("/api/v1/categories/{}/tasks", university["id"]);
    let list = get(&mut server, &mut bob, &tasks).await;
    assert_eq!(
        titles(&list),
        ["Thesis", "Thesis > Chapter 1", "Register for the exam"]
    );

    // the table and Gantt chart bring it in, in its place (V1, V3)
    let category = get(&mut server, &mut bob, &format!("{tasks}?upcoming=true")).await;
    assert_eq!(
        titles(&category),
        [
            "Thesis",
            "Thesis > Chapter 1",
            "Thesis > Chapter 2",
            "Register for the exam"
        ]
    );
    // a bar from the start date, or from the creation date without one, to both deadlines
    let thesis = find(&category, "Thesis");
    assert_eq!(thesis["start_date"], Value::Null);
    assert!(
        thesis["created"]
            .as_str()
            .unwrap()
            .starts_with("2026-10-28")
    );
    assert_eq!(thesis["due"], "2026-12-15");
    // 20% of the 20 h left is one day of 4 h (M2)
    assert_eq!(thesis["effective_due"], "2026-12-14");
    let chapter_2 = find(&category, "Chapter 2");
    assert_eq!(chapter_2["start_date"], "2026-11-23");
    assert_eq!(chapter_2["due"], "2026-12-10");
    assert_eq!(chapter_2["effective_due"], "2026-12-10");
    assert_eq!(chapter_2["parent_id"], thesis["id"]);

    // the subtree, and a closed task alongside the upcoming ones
    let subtree = get(
        &mut server,
        &mut bob,
        &format!("{tasks}?subtree=true&upcoming=true"),
    )
    .await;
    assert_eq!(
        titles(&subtree),
        [
            "Thesis",
            "Thesis > Chapter 1",
            "Thesis > Chapter 2",
            "Register for the exam",
            "Read for the seminar"
        ]
    );
    let register = find(&subtree, "Register for the exam");
    bob.ok(
        &mut server,
        "POST",
        &format!("/api/v1/tasks/{}/complete", register["id"]),
        None,
        StatusCode::OK,
    )
    .await;
    let closed = get(
        &mut server,
        &mut bob,
        &format!("{tasks}?subtree=true&state=closed&upcoming=true"),
    )
    .await;
    assert_eq!(
        titles(&closed),
        ["Chapter 2", "Read for the seminar", "Register for the exam"]
    );

    // Next up and Whenever, across categories or for one subtree (V2)
    let next_up = get(&mut server, &mut bob, "/api/v1/next-up").await;
    assert_eq!(titles(&next_up), ["Thesis", "Thesis > Chapter 1"]);
    let next_up = get(&mut server, &mut bob, "/api/v1/next-up?upcoming=true").await;
    assert_eq!(
        titles(&next_up),
        ["Thesis", "Thesis > Chapter 1", "Thesis > Chapter 2"]
    );
    assert_eq!(find(&next_up, "Thesis")["effective_due"], "2026-12-14");
    let whenever = get(&mut server, &mut bob, "/api/v1/whenever").await;
    assert!(whenever.is_empty());
    let whenever = get(
        &mut server,
        &mut bob,
        &format!(
            "/api/v1/whenever?upcoming=true&category_id={}",
            university["id"]
        ),
    )
    .await;
    assert_eq!(titles(&whenever), ["Read for the seminar"]);
    assert_eq!(
        find(&whenever, "Read for the seminar")["start_date"],
        "2026-11-04"
    );
}
