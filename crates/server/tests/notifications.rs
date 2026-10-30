//! Reminders and notifications (N1–N5).
//!
//! The M10a scenario (docs/MILESTONES.md): with a faked clock, a user with quiet hours from 22:00
//! gets one morning digest that includes a pacing warning and a task assigned to them the evening
//! before, a muted shared category produces nothing, and a missed "sometime this week" deadline
//! moves to the next week. The digest is in the notification feed and is pushed to their browser.

mod common;

use std::sync::{Arc, Mutex};

use common::{Session, TestServer};
use cot::StatusCode;
use jiff::{SignedDuration, Timestamp};
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

// a Sunday, 12:00 in Warsaw
const NOW: &str = "2026-11-08T11:00:00Z";

/// A browser's push subscription keys, from web-push-native's documentation.
const P256DH: &str =
    "BLn9b-VR0ca83knDNZ32dCHGyjJp-1riX9ZTN40MqV8K_LpQmLqxC_DoHvqvFXO_nGdAB4W9dogZb_sM-uV4JbY";
const AUTH: &str = "_ordMnz7uTCmrpBTeUV4Bw";

async fn send(
    server: &mut TestServer,
    user: &mut Session,
    method: &str,
    path: &str,
    body: Value,
) -> Value {
    user.ok(server, method, path, Some(body), StatusCode::OK)
        .await
}

async fn get(server: &mut TestServer, user: &mut Session, path: &str) -> Value {
    user.ok(server, "GET", path, None, StatusCode::OK).await
}

async fn create(server: &mut TestServer, user: &mut Session, path: &str, body: Value) -> Value {
    user.ok(server, "POST", path, Some(body), StatusCode::CREATED)
        .await
}

/// Moves the clock to `at` and runs what is due then.
async fn at(server: &mut TestServer, at: &str) {
    server.clock.set(at.parse::<Timestamp>().unwrap());
    server.client.run_due_tasks().await.unwrap();
}

async fn feed(server: &mut TestServer, user: &mut Session) -> Value {
    get(server, user, "/api/v1/me/notifications").await
}

/// The notices of a digest, as `type title`.
fn notices(digest: &Value) -> Vec<String> {
    digest["notices"]
        .as_array()
        .unwrap()
        .iter()
        .map(|notice| {
            let kind = notice["type"].as_str().unwrap();
            let title = notice["task"]["title"].as_str().unwrap_or("all tasks");
            format!("{kind} {title}")
        })
        .collect()
}

/// A push service that answers every push with `status`, and remembers the pushes.
struct PushService {
    endpoint: String,
    pushes: Arc<Mutex<Vec<String>>>,
    status: Arc<Mutex<u16>>,
}

impl PushService {
    async fn start(status: u16) -> Self {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let endpoint = format!("http://{}/push/ann", listener.local_addr().unwrap());
        let pushes = Arc::new(Mutex::new(Vec::new()));
        let status = Arc::new(Mutex::new(status));
        let (seen, answer) = (Arc::clone(&pushes), Arc::clone(&status));
        tokio::spawn(async move {
            loop {
                let (mut stream, _) = listener.accept().await.unwrap();
                let mut request = Vec::new();
                let mut buffer = [0; 4096];
                // the headers, then as much body as they announce
                let length = loop {
                    let read = stream.read(&mut buffer).await.unwrap();
                    request.extend_from_slice(&buffer[..read]);
                    let text = String::from_utf8_lossy(&request).to_lowercase();
                    if let Some(end) = text.find("\r\n\r\n") {
                        let length: usize = text
                            .lines()
                            .find_map(|line| line.strip_prefix("content-length: "))
                            .map_or(0, |length| length.trim().parse().unwrap());
                        break end + 4 + length;
                    }
                };
                while request.len() < length {
                    let read = stream.read(&mut buffer).await.unwrap();
                    request.extend_from_slice(&buffer[..read]);
                }
                let head = String::from_utf8_lossy(&request[..length]).to_lowercase();
                seen.lock().unwrap().push(head);
                let status = *answer.lock().unwrap();
                let response = format!(
                    "HTTP/1.1 {status} Status\r\ncontent-length: 0\r\nconnection: close\r\n\r\n"
                );
                stream.write_all(response.as_bytes()).await.unwrap();
            }
        });
        Self {
            endpoint,
            pushes,
            status,
        }
    }

    fn pushes(&self) -> usize {
        self.pushes.lock().unwrap().len()
    }
}

#[cot::test]
#[expect(
    clippy::too_many_lines,
    reason = "the scenario reads best in one piece"
)]
async fn scenario() {
    let mut server = TestServer::new(NOW).await;
    let mut ann = server.user("ann").await;
    let mut ben = server.user("ben").await;
    let ann_id = get(&mut server, &mut ann, "/api/v1/me").await["id"].clone();

    // quiet hours from 22:00 by default, and an evening digest that falls in them
    let settings = get(&mut server, &mut ann, "/api/v1/me/notifications/settings").await;
    assert_eq!(
        settings,
        json!({
            "morning_digest": "08:00:00",
            "evening_digest": "18:00:00",
            "quiet_hours": { "from": "22:00:00", "to": "07:00:00" },
            "reminders": {
                "due_soon_days": 1,
                "due_soon": "daily",
                "overdue": "every_digest",
                "tight": "every_three_days",
                "over": "daily",
                "stalled": "weekly",
            },
        })
    );
    let mut late = settings.clone();
    late["evening_digest"] = json!("23:00");
    send(
        &mut server,
        &mut ann,
        "PUT",
        "/api/v1/me/notifications/settings",
        late,
    )
    .await;

    // her browser gets the digests
    let push = PushService::start(201).await;
    let subscription =
        json!({ "endpoint": push.endpoint, "keys": { "p256dh": P256DH, "auth": AUTH } });
    send(
        &mut server,
        &mut ann,
        "PUT",
        "/api/v1/me/push-subscription",
        subscription.clone(),
    )
    .await;

    // a task that needs more than her free time, and one due "sometime this week"
    let one_hour = json!({ "week": { "type": "every_day", "hours": 1.0 }, "overrides": [] });
    send(
        &mut server,
        &mut ann,
        "PUT",
        "/api/v1/me/free-time",
        one_hour,
    )
    .await;
    create(
        &mut server,
        &mut ann,
        "/api/v1/tasks",
        json!({ "title": "Thesis", "effort": 10,
                "deadline": { "type": "hard", "date": "2026-11-11" } }),
    )
    .await;
    let bank = create(
        &mut server,
        &mut ann,
        "/api/v1/tasks",
        json!({ "title": "Call the bank",
                "deadline": { "type": "soft", "window": "week", "start": "2026-11-02" } }),
    )
    .await;

    // Ben shares House and Club with her; she mutes Club
    let house = create(
        &mut server,
        &mut ben,
        "/api/v1/categories",
        json!({ "name": "House" }),
    )
    .await;
    let club = create(
        &mut server,
        &mut ben,
        "/api/v1/categories",
        json!({ "name": "Club" }),
    )
    .await;
    for category in [&house, &club] {
        create(
            &mut server,
            &mut ben,
            &format!("/api/v1/categories/{}/members", category["id"]),
            json!({ "username": "ann" }),
        )
        .await;
    }
    let muted = send(
        &mut server,
        &mut ann,
        "PUT",
        &format!("/api/v1/categories/{}/notifications", club["id"]),
        json!({ "muted": true, "new_task": true, "assigned": true, "completed": true,
                "up_for_grabs": true }),
    )
    .await;
    assert_eq!(muted["inherited"], false);
    let sink = create(
        &mut server,
        &mut ben,
        "/api/v1/tasks",
        json!({ "title": "Fix the sink", "category_id": house["id"] }),
    )
    .await;
    // in the muted category: assigned to her, due tomorrow and over her free time
    create(
        &mut server,
        &mut ben,
        "/api/v1/tasks",
        json!({ "title": "Plan the trip", "category_id": club["id"], "assignee_id": ann_id,
                "effort": 20, "deadline": { "type": "hard", "date": "2026-11-09" } }),
    )
    .await;
    at(&mut server, "2026-11-08T17:00:00Z").await;

    // in the evening, Ben gives her the sink
    server
        .clock
        .set("2026-11-08T20:30:00Z".parse::<Timestamp>().unwrap());
    send(
        &mut server,
        &mut ben,
        "PATCH",
        &format!("/api/v1/tasks/{}", sink["id"]),
        json!({ "assignee_id": ann_id }),
    )
    .await;
    server.client.run_due_tasks().await.unwrap();

    // 23:00 is in her quiet hours: nothing goes out
    at(&mut server, "2026-11-08T22:00:00Z").await;
    at(&mut server, "2026-11-09T06:30:00Z").await;
    assert_eq!(feed(&mut server, &mut ann).await["digests"], json!([]));
    assert_eq!(push.pushes(), 0);

    // Monday 08:00: one morning digest
    at(&mut server, "2026-11-09T07:00:00Z").await;
    let monday = feed(&mut server, &mut ann).await;
    assert_eq!(monday["unread"], 1);
    let digests = monday["digests"].as_array().unwrap();
    assert_eq!(digests.len(), 1);
    let digest = &digests[0];
    assert_eq!(digest["slot"], "morning");
    assert_eq!(digest["sent"], "2026-11-09T07:00:00Z");
    assert_eq!(
        notices(digest),
        [
            "pacing all tasks",
            "pacing Thesis",
            "deadline_moved Call the bank",
            "assigned Fix the sink",
        ]
    );
    let notices_of = &digest["notices"];
    assert_eq!(notices_of[0]["warning"]["type"], "overall");
    assert_eq!(notices_of[0]["warning"]["status"], "over");
    assert_eq!(notices_of[1]["warning"]["pacing"]["status"], "over");
    // the missed week moved to the next one
    assert_eq!(notices_of[2]["was_due"], "2026-11-08");
    assert_eq!(
        notices_of[2]["deadline"],
        json!({ "type": "soft", "window": "week", "start": "2026-11-09" })
    );
    let bank = get(
        &mut server,
        &mut ann,
        &format!("/api/v1/tasks/{}", bank["id"]),
    )
    .await;
    assert_eq!(bank["due"], "2026-11-15");
    assert_eq!(notices_of[3]["by"]["username"], "ben");
    assert_eq!(notices_of[3]["task"]["category"], "House");

    // the push goes out right after, through the job queued with the digest
    server.client.run_due_tasks().await.unwrap();
    assert_eq!(push.pushes(), 1);
    let pushed = push.pushes.lock().unwrap()[0].clone();
    assert!(pushed.starts_with("post /push/ann "), "{pushed}");
    assert!(pushed.contains("content-encoding: aes128gcm"), "{pushed}");
    assert!(pushed.contains("authorization: vapid t="), "{pushed}");
    let key = get(&mut server, &mut ann, "/api/v1/push/key").await;
    assert!(
        pushed.contains(&format!(
            "k={}",
            key["public_key"].as_str().unwrap().to_lowercase()
        )),
        "{pushed}"
    );

    // once a day, the pacing warnings come back; the moved deadline and the sink don't, and on
    // the day before its deadline, the thesis is due soon
    at(&mut server, "2026-11-09T17:00:00Z").await;
    assert_eq!(
        feed(&mut server, &mut ann).await["digests"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    at(&mut server, "2026-11-10T07:00:00Z").await;
    let tuesday = feed(&mut server, &mut ann).await;
    assert_eq!(tuesday["unread"], 2);
    assert_eq!(
        notices(&tuesday["digests"][0]),
        ["due_soon Thesis", "pacing all tasks", "pacing Thesis"]
    );
    assert_eq!(tuesday["digests"][0]["notices"][0]["due"], "2026-11-11");

    // reading them
    let first = tuesday["digests"][1]["id"].clone();
    let read = send(
        &mut server,
        &mut ann,
        "POST",
        "/api/v1/me/notifications/read",
        json!({ "up_to": first }),
    )
    .await;
    assert_eq!(read, json!({ "unread": 1 }));
    let read = send(
        &mut server,
        &mut ann,
        "POST",
        "/api/v1/me/notifications/read",
        json!({ "up_to": null }),
    )
    .await;
    assert_eq!(read, json!({ "unread": 0 }));
    assert_eq!(
        feed(&mut server, &mut ann).await["digests"][0]["read"],
        true
    );

    // past its hard deadline, the thesis is overdue, without a pacing nudge besides
    at(&mut server, "2026-11-12T07:00:00Z").await;
    let thursday = notices(&feed(&mut server, &mut ann).await["digests"][0]);
    assert_eq!(thursday[0], "overdue Thesis");
    assert!(
        !thursday.contains(&"pacing Thesis".to_owned()),
        "{thursday:?}"
    );

    // Ben's digests have nothing of hers: he hears of nothing while she only works
    assert_eq!(feed(&mut server, &mut ben).await["digests"], json!([]));
}

#[cot::test]
async fn members_choose_what_notifies_them() {
    let mut server = TestServer::new(NOW).await;
    let mut ann = server.user("ann").await;
    let mut ben = server.user("ben").await;
    let house = create(
        &mut server,
        &mut ann,
        "/api/v1/categories",
        json!({ "name": "House" }),
    )
    .await;
    let kitchen = create(
        &mut server,
        &mut ann,
        "/api/v1/categories",
        json!({ "name": "Kitchen", "parent_id": house["id"] }),
    )
    .await;
    let path = |category: &Value| format!("/api/v1/categories/{}/notifications", category["id"]);

    // a private category has no choices
    let (status, _) = ann.get(&mut server, &path(&house)).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    create(
        &mut server,
        &mut ann,
        &format!("/api/v1/categories/{}/members", house["id"]),
        json!({ "username": "ben" }),
    )
    .await;
    let defaults = json!({ "muted": false, "new_task": false, "assigned": true,
                           "completed": false, "up_for_grabs": true });
    assert_eq!(
        get(&mut server, &mut ben, &path(&kitchen)).await,
        json!({ "category_id": kitchen["id"], "choices": defaults, "inherited": true })
    );

    // choices on House apply to Kitchen too, until Kitchen gets its own
    let mut all = defaults.clone();
    all["new_task"] = json!(true);
    all["completed"] = json!(true);
    send(&mut server, &mut ben, "PUT", &path(&house), all.clone()).await;
    assert_eq!(
        get(&mut server, &mut ben, &path(&kitchen)).await["choices"],
        all
    );

    let dishes = create(
        &mut server,
        &mut ann,
        "/api/v1/tasks",
        json!({ "title": "Dishes", "category_id": kitchen["id"] }),
    )
    .await;
    send(
        &mut server,
        &mut ann,
        "POST",
        &format!("/api/v1/tasks/{}/complete", dishes["id"]),
        json!({}),
    )
    .await;
    // her own changes don't notify her
    at(&mut server, "2026-11-08T17:00:00Z").await;
    assert_eq!(
        notices(&feed(&mut server, &mut ben).await["digests"][0]),
        ["new_task Dishes", "completed Dishes"]
    );
    assert_eq!(feed(&mut server, &mut ann).await["digests"], json!([]));

    // Kitchen's own choices, and back to House's
    let mut quiet = defaults.clone();
    quiet["muted"] = json!(true);
    let own = send(&mut server, &mut ben, "PUT", &path(&kitchen), quiet.clone()).await;
    assert_eq!(own["inherited"], false);
    create(
        &mut server,
        &mut ann,
        "/api/v1/tasks",
        json!({ "title": "Oven", "category_id": kitchen["id"] }),
    )
    .await;
    at(&mut server, "2026-11-09T07:00:00Z").await;
    assert_eq!(
        feed(&mut server, &mut ben).await["digests"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    let reset = ben
        .ok(&mut server, "DELETE", &path(&kitchen), None, StatusCode::OK)
        .await;
    assert_eq!(reset["choices"], all);
    assert_eq!(reset["inherited"], true);
}

#[cot::test]
async fn settings_are_checked() {
    let mut server = TestServer::new(NOW).await;
    let mut ann = server.user("ann").await;
    let path = "/api/v1/me/notifications/settings";
    let settings = get(&mut server, &mut ann, path).await;

    let mut off = settings.clone();
    off["evening_digest"] = Value::Null;
    off["quiet_hours"] = Value::Null;
    off["reminders"]["stalled"] = json!("never");
    off["reminders"]["due_soon_days"] = json!(3);
    assert_eq!(
        send(&mut server, &mut ann, "PUT", path, off.clone()).await,
        off
    );
    assert_eq!(get(&mut server, &mut ann, path).await, off);

    for (field, value) in [
        ("morning_digest", json!("08:00:30")),
        ("morning_digest", json!("19:00")),
        ("quiet_hours", json!({ "from": "22:00", "to": "22:00" })),
    ] {
        let mut wrong = settings.clone();
        wrong[field] = value;
        let (status, body) = ann.request(&mut server, "PUT", path, Some(wrong)).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{field}: {body}");
    }
    let mut far = settings.clone();
    far["reminders"]["due_soon_days"] = json!(31);
    let (status, _) = ann.request(&mut server, "PUT", path, Some(far)).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[cot::test]
async fn pushes_are_retried_and_stop_when_the_subscription_is_gone() {
    let mut server = TestServer::new(NOW).await;
    let mut ann = server.user("ann").await;
    let path = "/api/v1/me/push-subscription";

    let (status, _) = ann.get(&mut server, path).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    for subscription in [
        json!({ "endpoint": "http://push.example.com/ann", "keys": { "p256dh": P256DH, "auth": AUTH } }),
        json!({ "endpoint": "https://push.example.com/ann", "keys": { "p256dh": "nope", "auth": AUTH } }),
        json!({ "endpoint": "https://push.example.com/ann", "keys": { "p256dh": P256DH, "auth": "AAAA" } }),
    ] {
        let (status, body) = ann
            .request(&mut server, "PUT", path, Some(subscription))
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    }

    // the push service fails at first
    let push = PushService::start(500).await;
    let subscription =
        json!({ "endpoint": push.endpoint, "keys": { "p256dh": P256DH, "auth": AUTH } });
    send(&mut server, &mut ann, "PUT", path, subscription.clone()).await;
    assert_eq!(get(&mut server, &mut ann, path).await, subscription);
    create(
        &mut server,
        &mut ann,
        "/api/v1/tasks",
        json!({ "title": "Pay the rent", "deadline": { "type": "hard", "date": "2026-11-09" } }),
    )
    .await;
    at(&mut server, "2026-11-08T17:00:00Z").await;
    server.client.run_due_tasks().await.unwrap();
    assert_eq!(push.pushes(), 1);

    // and is tried again 30 seconds later
    *push.status.lock().unwrap() = 201;
    server.clock.advance(SignedDuration::from_secs(29));
    server.client.run_due_tasks().await.unwrap();
    assert_eq!(push.pushes(), 1);
    server.clock.advance(SignedDuration::from_secs(1));
    server.client.run_due_tasks().await.unwrap();
    assert_eq!(push.pushes(), 2);

    // a subscription the push service no longer knows is removed
    *push.status.lock().unwrap() = 410;
    at(&mut server, "2026-11-09T07:00:00Z").await;
    server.client.run_due_tasks().await.unwrap();
    assert_eq!(push.pushes(), 3);
    let (status, _) = ann.get(&mut server, path).await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // and subscribing again, then unsubscribing
    send(&mut server, &mut ann, "PUT", path, subscription).await;
    ann.ok(&mut server, "DELETE", path, None, StatusCode::NO_CONTENT)
        .await;
    let (status, _) = ann.get(&mut server, path).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}
