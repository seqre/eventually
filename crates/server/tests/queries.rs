//! The raw SQL queries of `eventually::queries`, against a migrated database.

mod common;

use common::TestServer;
use cot::StatusCode;
use serde_json::json;

const NOW: &str = "2026-10-28T10:00:00Z";

#[cot::test]
async fn time_spent_in_category_sums_check_ins_per_task() {
    let mut server = TestServer::new(NOW).await;
    let mut bob = server.user("bob").await;
    let house = bob
        .ok(
            &mut server,
            "POST",
            "/api/v1/categories",
            Some(json!({ "name": "House" })),
            StatusCode::CREATED,
        )
        .await;
    let mut ids = Vec::new();
    for (title, category, durations) in [
        ("Paint", &house["id"], vec![Some(1.5), None, Some(0.5)]),
        ("Untouched", &house["id"], vec![]),
        ("Only logged", &house["id"], vec![None]),
        ("Elsewhere", &json!(null), vec![Some(3.0)]),
    ] {
        let task = bob
            .ok(
                &mut server,
                "POST",
                "/api/v1/tasks",
                Some(json!({ "title": title, "category_id": category })),
                StatusCode::CREATED,
            )
            .await;
        for duration in durations {
            bob.ok(
                &mut server,
                "POST",
                &format!("/api/v1/tasks/{}/check-ins", task["id"]),
                Some(json!({ "duration": duration })),
                StatusCode::CREATED,
            )
            .await;
        }
        ids.push(task["id"].as_i64().unwrap());
    }

    let spent = eventually::queries::time_spent_in_category(
        server.client.context().database(),
        house["id"].as_i64().unwrap(),
    )
    .await
    .unwrap();

    assert_eq!(spent.len(), 2, "{spent:?}");
    assert_eq!(spent[&ids[0]], 120);
    assert_eq!(spent[&ids[2]], 0);
}
