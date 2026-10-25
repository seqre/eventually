//! The OpenAPI spec is generated from the handlers and matches its snapshot (A2), so every change
//! to the API shows up in review.

use std::sync::Arc;

use cot::StatusCode;
use cot::test::Client;
use eventually::EventuallyProject;
use eventually_core::SystemClock;

#[cot::test]
async fn openapi_spec_matches_snapshot() {
    let mut client = Client::new(EventuallyProject::new(Arc::new(SystemClock))).await;

    let response = client.get("/api/openapi.json").await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = response.into_body().into_bytes().await.unwrap();
    let spec: serde_json::Value = serde_json::from_slice(&body).unwrap();

    insta::assert_json_snapshot!("openapi", spec);
}
