//! "Today" is computed in a given time zone from a fake clock that handlers get through Cot's app
//! state (S8).

use std::sync::Arc;

use cot::StatusCode;
use cot::test::Client;
use eventually::EventuallyProject;
use eventually_api::HelloResponse;
use eventually_core::FakeClock;
use jiff::SignedDuration;
use jiff::civil::date;

async fn get_hello(client: &mut Client, tz: &str) -> HelloResponse {
    let response = client.get(&format!("/api/v1/hello?tz={tz}")).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = response.into_body().into_bytes().await.unwrap();
    serde_json::from_slice(&body).unwrap()
}

#[cot::test]
async fn today_follows_the_clock_and_the_time_zone() {
    // 22:30 UTC on Saturday: already Sunday in Warsaw (UTC+2), still Saturday in New York (UTC-4)
    let clock = FakeClock::new("2026-10-24T22:30:00Z".parse().unwrap());
    let mut client = Client::new(EventuallyProject::new(Arc::new(clock.clone()))).await;

    assert_eq!(
        get_hello(&mut client, "Europe/Warsaw").await.today,
        date(2026, 10, 25)
    );
    assert_eq!(
        get_hello(&mut client, "America/New_York").await.today,
        date(2026, 10, 24)
    );

    clock.advance(SignedDuration::from_hours(6));
    assert_eq!(
        get_hello(&mut client, "America/New_York").await.today,
        date(2026, 10, 25)
    );
}

#[cot::test]
async fn unknown_time_zone_is_a_bad_request() {
    let clock = FakeClock::new("2026-10-24T22:30:00Z".parse().unwrap());
    let mut client = Client::new(EventuallyProject::new(Arc::new(clock))).await;

    let response = client
        .get("/api/v1/hello?tz=Mars/Olympus_Mons")
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
}
