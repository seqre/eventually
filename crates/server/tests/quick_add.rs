//! Quick-add through the API: `#category` tags, effort and dates, counted in the user's time zone
//! (A5).

mod common;

use common::{Session, TestServer};
use cot::StatusCode;
use serde_json::{Value, json};

/// A Wednesday in UTC, and already Thursday in Warsaw, where the test users live.
const NOW: &str = "2026-10-28T23:30:00Z";

async fn category(
    server: &mut TestServer,
    user: &mut Session,
    name: &str,
    parent: Option<&Value>,
) -> Value {
    user.ok(
        server,
        "POST",
        "/api/v1/categories",
        Some(json!({ "name": name, "parent_id": parent.map(|parent| &parent["id"]) })),
        StatusCode::CREATED,
    )
    .await
}

async fn parse(server: &mut TestServer, user: &mut Session, body: Value) -> (StatusCode, Value) {
    user.post(server, "/api/v1/tasks/parse", body).await
}

#[cot::test]
async fn relative_dates_follow_the_users_time_zone() {
    let mut server = TestServer::new(NOW).await;
    let mut bob = server.user("bob").await;

    let (status, parsed) = parse(
        &mut server,
        &mut bob,
        json!({ "text": "call mum tomorrow from today" }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{parsed}");
    assert_eq!(parsed["title"], "call mum");
    assert_eq!(
        parsed["deadline"],
        json!({ "type": "soft", "window": "day", "start": "2026-10-30" })
    );
    assert_eq!(parsed["start_date"], "2026-10-29");
    assert_eq!(parsed["category_id"], Value::Null);
    assert_eq!(parsed["effort"], Value::Null);
}

#[cot::test]
async fn tags_find_categories_by_name_and_path() {
    let mut server = TestServer::new(NOW).await;
    let mut bob = server.user("bob").await;
    let university = category(&mut server, &mut bob, "University", None).await;
    let uni_notes = category(&mut server, &mut bob, "Notes", Some(&university)).await;
    let house = category(&mut server, &mut bob, "House", None).await;
    let house_notes = category(&mut server, &mut bob, "Notes", Some(&house)).await;
    let course = category(&mut server, &mut bob, "Course X", Some(&university)).await;

    for (text, expected) in [
        ("read #course-x", &course),
        ("read #University/Course-X", &course),
        ("read #university/notes", &uni_notes),
        ("read #house/notes", &house_notes),
        ("read #HOUSE", &house),
    ] {
        let (status, parsed) = parse(&mut server, &mut bob, json!({ "text": text })).await;
        assert_eq!(status, StatusCode::OK, "{text}: {parsed}");
        assert_eq!(parsed["category_id"], expected["id"], "{text}");
    }

    let (status, problem) = parse(&mut server, &mut bob, json!({ "text": "read #notes" })).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let detail = problem["detail"].as_str().unwrap();
    assert!(detail.contains("University → Notes"), "{detail}");
    assert!(detail.contains("House → Notes"), "{detail}");

    let (status, problem) = parse(&mut server, &mut bob, json!({ "text": "read #garden" })).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(problem["detail"], "there's no category #garden");

    let (status, _) = parse(
        &mut server,
        &mut bob,
        json!({ "text": "read #house/course-x" }),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[cot::test]
async fn without_a_tag_the_given_category_is_used() {
    let mut server = TestServer::new(NOW).await;
    let mut bob = server.user("bob").await;
    let mut eve = server.user("eve").await;
    let house = category(&mut server, &mut bob, "House", None).await;
    let garden = category(&mut server, &mut bob, "Garden", None).await;

    let (_, parsed) = parse(
        &mut server,
        &mut bob,
        json!({ "text": "mow", "category_id": garden["id"] }),
    )
    .await;
    assert_eq!(parsed["category_id"], garden["id"]);

    // a tag wins over the given category
    let (_, parsed) = parse(
        &mut server,
        &mut bob,
        json!({ "text": "mow #house", "category_id": garden["id"] }),
    )
    .await;
    assert_eq!(parsed["category_id"], house["id"]);

    // other users' categories can't be found, by tag or by ID
    let (status, _) = parse(&mut server, &mut eve, json!({ "text": "mow #house" })).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = parse(
        &mut server,
        &mut eve,
        json!({ "text": "mow", "category_id": house["id"] }),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[cot::test]
async fn lines_that_cant_be_a_task_are_rejected() {
    let mut server = TestServer::new(NOW).await;
    let mut bob = server.user("bob").await;

    for text in [
        "#inbox ~1h",
        "x ~1h ~2h",
        "x ~soon",
        "x due 2026-11-01 from 2026-11-02",
    ] {
        let (status, problem) = parse(&mut server, &mut bob, json!({ "text": text })).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{text}: {problem}");
        assert!(problem["detail"].is_string(), "{text}: {problem}");
    }
}

#[cot::test]
async fn parsing_creates_nothing() {
    let mut server = TestServer::new(NOW).await;
    let mut bob = server.user("bob").await;
    let earlier = eventually::events::all(server.client.context().database())
        .await
        .unwrap()
        .len();

    let (status, _) = parse(&mut server, &mut bob, json!({ "text": "x #inbox" })).await;
    assert_eq!(status, StatusCode::OK);

    let events = eventually::events::all(server.client.context().database())
        .await
        .unwrap();
    assert_eq!(events.len(), earlier);
}
