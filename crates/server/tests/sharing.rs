//! Sharing categories (S3–S7, O3, P3, P9–P11, T16, F7).
//!
//! The M8a scenario (docs/MILESTONES.md): through the API, two users share "House", reorder it and
//! get the same order, and one claims a task from Up for grabs, which moves it into their Next up.

mod common;

use common::{Session, TestServer};
use cot::StatusCode;
use serde_json::{Value, json};

const NOW: &str = "2026-10-28T09:00:00Z";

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

async fn category(server: &mut TestServer, user: &mut Session, body: Value) -> Value {
    send(
        server,
        user,
        "POST",
        "/api/v1/categories",
        Some(body),
        StatusCode::CREATED,
    )
    .await
}

async fn task(server: &mut TestServer, user: &mut Session, category: &Value, body: Value) -> Value {
    let mut body = body;
    body["category_id"] = category["id"].clone();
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

async fn share(
    server: &mut TestServer,
    owner: &mut Session,
    category: &Value,
    username: &str,
    existing: Option<&str>,
) -> (StatusCode, Value) {
    let mut body = json!({ "username": username });
    if let Some(existing) = existing {
        body["existing_tasks"] = json!(existing);
    }
    owner
        .post(
            server,
            &format!("/api/v1/categories/{}/members", category["id"]),
            body,
        )
        .await
}

/// The titles of a list.
async fn titles(server: &mut TestServer, user: &mut Session, path: &str) -> Vec<String> {
    get(server, user, path)
        .await
        .as_array()
        .unwrap()
        .iter()
        .map(|task| task["title"].as_str().unwrap().to_owned())
        .collect()
}

fn tasks_of(category: &Value) -> String {
    format!("/api/v1/categories/{}/tasks", category["id"])
}

#[cot::test]
#[expect(
    clippy::too_many_lines,
    reason = "the scenario reads best in one piece"
)]
async fn two_users_share_house() {
    let mut server = TestServer::new(NOW).await;
    let mut anna = server.user("anna").await;
    let mut ben = server.user("ben").await;

    let house = category(&mut server, &mut anna, json!({ "name": "House" })).await;
    let sink = task(
        &mut server,
        &mut anna,
        &house,
        json!({ "title": "Fix the sink" }),
    )
    .await;
    let fence = task(
        &mut server,
        &mut anna,
        &house,
        json!({ "title": "Paint the fence" }),
    )
    .await;
    let bills = task(
        &mut server,
        &mut anna,
        &house,
        json!({ "title": "Pay the bills", "effort": 1.0,
                "deadline": { "type": "hard", "date": "2026-11-02" } }),
    )
    .await;
    assert_eq!(sink["assignee_id"], anna_id(&mut server, &mut anna).await);
    send(
        &mut server,
        &mut anna,
        "POST",
        &format!("/api/v1/tasks/{}/place", fence["id"]),
        Some(json!({ "type": "first" })),
        StatusCode::OK,
    )
    .await;
    send(
        &mut server,
        &mut anna,
        "POST",
        &format!("/api/v1/tasks/{}/place", sink["id"]),
        Some(json!({ "type": "after", "task_id": fence["id"] })),
        StatusCode::OK,
    )
    .await;

    // sharing a category with open tasks asks what happens to them
    let (status, problem) = share(&mut server, &mut anna, &house, "ben", None).await;
    assert_eq!(status, StatusCode::CONFLICT, "{problem}");
    assert!(
        problem["detail"].as_str().unwrap().contains("3 open tasks"),
        "{problem}"
    );
    let (status, member) = share(&mut server, &mut anna, &house, "ben", Some("unassigned")).await;
    assert_eq!(status, StatusCode::CREATED, "{member}");
    assert_eq!(member["username"], "ben");
    assert_eq!(member["role"], "editor");

    let seen = get(&mut server, &mut ben, "/api/v1/categories").await;
    let shared = seen
        .as_array()
        .unwrap()
        .iter()
        .find(|category| category["name"] == "House")
        .unwrap();
    assert_eq!(shared["role"], "editor");
    assert_eq!(shared["shared"], true);
    let members = get(
        &mut server,
        &mut ben,
        &format!("/api/v1/categories/{}/members", house["id"]),
    )
    .await;
    let roles: Vec<(&str, &str)> = members
        .as_array()
        .unwrap()
        .iter()
        .map(|member| {
            (
                member["username"].as_str().unwrap(),
                member["role"].as_str().unwrap(),
            )
        })
        .collect();
    assert_eq!(roles, [("anna", "owner"), ("ben", "editor")]);

    // one shared order (O3): ben moves the sink first, and both see it there
    send(
        &mut server,
        &mut ben,
        "POST",
        &format!("/api/v1/tasks/{}/place", sink["id"]),
        Some(json!({ "type": "first" })),
        StatusCode::OK,
    )
    .await;
    let order = ["Pay the bills", "Fix the sink", "Paint the fence"];
    assert_eq!(
        titles(&mut server, &mut anna, &tasks_of(&house)).await,
        order
    );
    assert_eq!(
        titles(&mut server, &mut ben, &tasks_of(&house)).await,
        order
    );

    // nothing is anyone's yet: all of it is up for grabs, and in nobody's Next up
    for user in [&mut anna, &mut ben] {
        assert_eq!(
            titles(&mut server, user, "/api/v1/up-for-grabs").await,
            order
        );
        assert!(
            titles(&mut server, user, "/api/v1/next-up")
                .await
                .is_empty()
        );
    }

    // ben claims the bills: they move into his Next up
    let claimed = send(
        &mut server,
        &mut ben,
        "POST",
        &format!("/api/v1/tasks/{}/claim", bills["id"]),
        None,
        StatusCode::OK,
    )
    .await;
    let ben_id = member["user_id"].clone();
    assert_eq!(claimed["assignee_id"], ben_id);
    assert_eq!(
        titles(&mut server, &mut ben, "/api/v1/next-up").await,
        ["Pay the bills"]
    );
    assert!(
        titles(&mut server, &mut anna, "/api/v1/next-up")
            .await
            .is_empty()
    );
    assert_eq!(
        titles(&mut server, &mut anna, "/api/v1/up-for-grabs").await,
        ["Fix the sink", "Paint the fence"]
    );
    let (status, _) = anna
        .post(
            &mut server,
            &format!("/api/v1/tasks/{}/claim", bills["id"]),
            json!({}),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT);

    // a new task in a shared category starts unassigned, unless a member is picked
    let lamp = task(
        &mut server,
        &mut anna,
        &house,
        json!({ "title": "Change the lamp" }),
    )
    .await;
    assert_eq!(lamp["assignee_id"], Value::Null);
    let gutter = task(
        &mut server,
        &mut anna,
        &house,
        json!({ "title": "Clean the gutter", "assignee_id": ben_id }),
    )
    .await;
    assert_eq!(gutter["assignee_id"], ben_id);
    assert_eq!(
        titles(&mut server, &mut ben, "/api/v1/whenever").await,
        ["Clean the gutter"]
    );

    let actions: Vec<String> = eventually::events::all(server.client.context().database())
        .await
        .unwrap()
        .into_iter()
        .map(|event| event.action)
        .filter(|action| {
            action.starts_with("category.member")
                || action == "task.claimed"
                || action == "task.unassigned"
        })
        .collect();
    assert_eq!(
        actions,
        [
            "task.unassigned",
            "task.unassigned",
            "task.unassigned",
            "category.member_added",
            "task.claimed"
        ]
    );
}

async fn anna_id(server: &mut TestServer, anna: &mut Session) -> Value {
    get(server, anna, "/api/v1/me").await["id"].clone()
}

#[cot::test]
async fn only_the_owner_manages_a_shared_category() {
    let mut server = TestServer::new(NOW).await;
    let mut anna = server.user("anna").await;
    let mut ben = server.user("ben").await;
    let mut carl = server.user("carl").await;
    let house = category(&mut server, &mut anna, json!({ "name": "House" })).await;
    share(&mut server, &mut anna, &house, "ben", None).await;
    let path = format!("/api/v1/categories/{}", house["id"]);

    // editors work with the tasks, but not with the category itself (S5)
    let chore = task(&mut server, &mut ben, &house, json!({ "title": "Vacuum" })).await;
    send(
        &mut server,
        &mut ben,
        "POST",
        &format!("/api/v1/tasks/{}/complete", chore["id"]),
        None,
        StatusCode::OK,
    )
    .await;
    let (status, _) = ben
        .patch(&mut server, &path, json!({ "name": "Ben's" }))
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = ben.delete(&mut server, &path).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = ben
        .post(
            &mut server,
            "/api/v1/categories",
            json!({ "name": "Garage", "parent_id": house["id"] }),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = share(&mut server, &mut ben, &house, "carl", None).await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    // someone it isn't shared with doesn't see it at all
    let (status, _) = carl.get(&mut server, &path).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = carl.get(&mut server, &tasks_of(&house)).await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // a task is assigned only to a member (S6)
    let carl_id = get(&mut server, &mut carl, "/api/v1/me").await["id"].clone();
    let (status, _) = anna
        .patch(
            &mut server,
            &format!("/api/v1/tasks/{}", chore["id"]),
            json!({ "assignee_id": carl_id }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = share(&mut server, &mut anna, &house, "ben", None).await;
    assert_eq!(status, StatusCode::CONFLICT);
}

#[cot::test]
async fn sharing_a_category_shares_its_subtree() {
    let mut server = TestServer::new(NOW).await;
    let mut anna = server.user("anna").await;
    let mut ben = server.user("ben").await;
    let house = category(&mut server, &mut anna, json!({ "name": "House" })).await;
    let kitchen = category(
        &mut server,
        &mut anna,
        json!({ "name": "Kitchen", "parent_id": house["id"] }),
    )
    .await;
    let personal = category(&mut server, &mut anna, json!({ "name": "Personal" })).await;
    let garden = category(
        &mut server,
        &mut anna,
        json!({ "name": "Garden", "parent_id": personal["id"] }),
    )
    .await;
    share(&mut server, &mut anna, &house, "ben", None).await;
    // a sub-category shared on its own, while its parent stays private (S4)
    share(&mut server, &mut anna, &garden, "ben", None).await;

    let seen = get(&mut server, &mut ben, "/api/v1/categories").await;
    let seen: Vec<(String, Value)> = seen
        .as_array()
        .unwrap()
        .iter()
        .map(|category| {
            (
                category["name"].as_str().unwrap().to_owned(),
                category["parent_id"].clone(),
            )
        })
        .collect();
    assert_eq!(
        seen,
        [
            ("Inbox".to_owned(), Value::Null),
            ("House".to_owned(), Value::Null),
            ("Kitchen".to_owned(), house["id"].clone()),
            ("Garden".to_owned(), Value::Null),
        ]
    );
    let in_kitchen = task(
        &mut server,
        &mut ben,
        &kitchen,
        json!({ "title": "Descale" }),
    )
    .await;
    assert_eq!(in_kitchen["assignee_id"], Value::Null);
    let (status, _) = ben.get(&mut server, &tasks_of(&personal)).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let members = get(
        &mut server,
        &mut ben,
        &format!("/api/v1/categories/{}/members", kitchen["id"]),
    )
    .await;
    assert_eq!(members[1]["shared_on"], house["id"]);
}

#[cot::test]
#[expect(
    clippy::too_many_lines,
    reason = "leaving, handing over and moving read best side by side"
)]
async fn leaving_handing_over_and_moving_unassign_tasks() {
    let mut server = TestServer::new(NOW).await;
    let mut anna = server.user("anna").await;
    let mut ben = server.user("ben").await;
    let mut carl = server.user("carl").await;
    let anna_id = anna_id(&mut server, &mut anna).await;
    let house = category(&mut server, &mut anna, json!({ "name": "House" })).await;
    let personal = category(&mut server, &mut anna, json!({ "name": "Personal" })).await;
    let mine = task(&mut server, &mut anna, &house, json!({ "title": "Anna's" })).await;
    share(&mut server, &mut anna, &house, "ben", Some("owner")).await;
    share(&mut server, &mut anna, &house, "carl", None).await;
    let bens = task(&mut server, &mut ben, &house, json!({ "title": "Ben's" })).await;
    send(
        &mut server,
        &mut ben,
        "POST",
        &format!("/api/v1/tasks/{}/claim", bens["id"]),
        None,
        StatusCode::OK,
    )
    .await;
    let carls = task(&mut server, &mut carl, &house, json!({ "title": "Carl's" })).await;
    send(
        &mut server,
        &mut carl,
        "POST",
        &format!("/api/v1/tasks/{}/claim", carls["id"]),
        None,
        StatusCode::OK,
    )
    .await;
    let task_path = |task: &Value| format!("/api/v1/tasks/{}", task["id"]);

    // the existing task stayed Anna's when she shared House
    assert_eq!(
        get(&mut server, &mut anna, &task_path(&mine)).await["assignee_id"],
        anna_id
    );

    // carl leaves: his task is up for grabs, and House is gone for him (S7)
    let carl_id = get(&mut server, &mut carl, "/api/v1/me").await["id"].clone();
    send(
        &mut server,
        &mut carl,
        "DELETE",
        &format!("/api/v1/categories/{}/members/{carl_id}", house["id"]),
        None,
        StatusCode::NO_CONTENT,
    )
    .await;
    assert_eq!(
        get(&mut server, &mut anna, &task_path(&carls)).await["assignee_id"],
        Value::Null
    );
    let (status, _) = carl.get(&mut server, &tasks_of(&house)).await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // moving a task into a private category makes it the owner's (T16)
    let moved = send(
        &mut server,
        &mut anna,
        "PATCH",
        &task_path(&bens),
        Some(json!({ "category_id": personal["id"] })),
        StatusCode::OK,
    )
    .await;
    assert_eq!(moved["assignee_id"], anna_id);
    send(
        &mut server,
        &mut anna,
        "PATCH",
        &task_path(&bens),
        Some(json!({ "category_id": house["id"] })),
        StatusCode::OK,
    )
    .await;

    // anna hands House over to ben and stays an editor; her task stays hers (S5)
    let ben_id = get(&mut server, &mut ben, "/api/v1/me").await["id"].clone();
    let members = send(
        &mut server,
        &mut anna,
        "POST",
        &format!("/api/v1/categories/{}/owner", house["id"]),
        Some(json!({ "user_id": ben_id })),
        StatusCode::OK,
    )
    .await;
    let roles: Vec<(&str, &str)> = members
        .as_array()
        .unwrap()
        .iter()
        .map(|member| {
            (
                member["username"].as_str().unwrap(),
                member["role"].as_str().unwrap(),
            )
        })
        .collect();
    assert_eq!(roles, [("ben", "owner"), ("anna", "editor")]);
    assert_eq!(
        get(&mut server, &mut anna, &task_path(&mine)).await["assignee_id"],
        anna_id
    );
    let (status, _) = anna
        .patch(
            &mut server,
            &format!("/api/v1/categories/{}", house["id"]),
            json!({ "name": "Home" }),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    // ben leaves as the owner: House passes to the longest-standing member, anna, and his tasks
    // become unassigned (S7)
    send(
        &mut server,
        &mut ben,
        "DELETE",
        &format!("/api/v1/categories/{}/members/{ben_id}", house["id"]),
        None,
        StatusCode::NO_CONTENT,
    )
    .await;
    let house_now = get(
        &mut server,
        &mut anna,
        &format!("/api/v1/categories/{}", house["id"]),
    )
    .await;
    assert_eq!(house_now["role"], "owner");
    assert_eq!(house_now["shared"], false);
    // with nobody else in it, House is private again, so everything in it is Anna's
    assert_eq!(
        get(&mut server, &mut anna, &task_path(&bens)).await["assignee_id"],
        anna_id
    );
    let (status, _) = ben.get(&mut server, &tasks_of(&house)).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[cot::test]
async fn shared_deadlines_count_calendar_days_and_warn_everyone() {
    let mut server = TestServer::new(NOW).await;
    let mut anna = server.user("anna").await;
    let mut ben = server.user("ben").await;
    let one_hour = json!({ "week": { "type": "every_day", "hours": 1.0 }, "overrides": [] });
    for user in [&mut anna, &mut ben] {
        send(
            &mut server,
            user,
            "PUT",
            "/api/v1/me/free-time",
            Some(one_hour.clone()),
            StatusCode::OK,
        )
        .await;
    }
    let house = category(&mut server, &mut anna, json!({ "name": "House" })).await;
    share(&mut server, &mut anna, &house, "ben", None).await;
    // 10 h in 5 days with 1 h a day free: over for each member
    let roof = task(
        &mut server,
        &mut anna,
        &house,
        json!({ "title": "Fix the roof", "effort": 10.0,
                "deadline": { "type": "hard", "date": "2026-11-01" } }),
    )
    .await;

    // in a shared category the pressure ignores free time (P3)
    let grabs = get(&mut server, &mut ben, "/api/v1/up-for-grabs").await;
    assert_eq!(grabs[0]["why"]["urgency"]["free"], Value::Null);

    // nobody has it yet, so both are told (F7), but it isn't part of either's load
    for user in [&mut anna, &mut ben] {
        let summary = get(&mut server, user, "/api/v1/me/pacing").await;
        let titles: Vec<&str> = summary["warnings"]
            .as_array()
            .unwrap()
            .iter()
            .map(|warning| warning["title"].as_str().unwrap())
            .collect();
        assert_eq!(titles, ["Fix the roof"]);
        assert_eq!(summary["tightest"], Value::Null);
    }

    send(
        &mut server,
        &mut ben,
        "POST",
        &format!("/api/v1/tasks/{}/claim", roof["id"]),
        None,
        StatusCode::OK,
    )
    .await;
    let summary = get(&mut server, &mut anna, "/api/v1/me/pacing").await;
    assert_eq!(summary["warnings"], json!([]));
    let summary = get(&mut server, &mut ben, "/api/v1/me/pacing").await;
    assert_eq!(summary["tightest"]["status"], "over");
}

#[cot::test]
async fn quick_add_assigns_with_at_name() {
    let mut server = TestServer::new(NOW).await;
    let mut anna = server.user("anna").await;
    let mut ben = server.user("ben").await;
    server.user("carol").await;
    let house = category(&mut server, &mut anna, json!({ "name": "House" })).await;
    let (status, _) = share(&mut server, &mut anna, &house, "ben", None).await;
    assert_eq!(status, StatusCode::CREATED);
    let ben_id = get(&mut server, &mut ben, "/api/v1/me").await["id"].clone();

    let parsed = send(
        &mut server,
        &mut anna,
        "POST",
        "/api/v1/tasks/parse",
        Some(json!({ "text": "mow the lawn @Ben #house" })),
        StatusCode::OK,
    )
    .await;
    assert_eq!(parsed["title"], "mow the lawn");
    assert_eq!(parsed["assignee_id"], ben_id);
    assert_eq!(parsed["category_id"], house["id"]);
    let parsed = send(
        &mut server,
        &mut ben,
        "POST",
        "/api/v1/tasks/parse",
        Some(json!({ "text": "rake @me", "category_id": house["id"] })),
        StatusCode::OK,
    )
    .await;
    assert_eq!(parsed["assignee_id"], ben_id);

    // carol isn't a member, and the Inbox is anna's alone
    for text in ["x @carol #house", "x @ben"] {
        let (status, problem) = anna
            .post(&mut server, "/api/v1/tasks/parse", json!({ "text": text }))
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{text}: {problem}");
    }

    // everyone anna shares with, for showing who tasks are assigned to
    let people = get(&mut server, &mut anna, "/api/v1/people").await;
    let usernames: Vec<&str> = people
        .as_array()
        .unwrap()
        .iter()
        .map(|person| person["username"].as_str().unwrap())
        .collect();
    assert_eq!(usernames, ["anna", "ben"]);
}
