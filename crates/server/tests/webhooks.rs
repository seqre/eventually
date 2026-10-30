//! Webhooks (A3).
//!
//! The M12a scenario (docs/MILESTONES.md), its webhook part: through the API, a webhook receives
//! an event when a task is created.

mod common;

use std::sync::{Arc, Mutex};

use base64ct::{Base64, Encoding};
use common::{Session, TestServer};
use cot::StatusCode;
use hmac::{Hmac, Mac};
use jiff::SignedDuration;
use serde_json::{Value, json};
use sha2::Sha256;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

const NOW: &str = "2026-10-30T09:00:00Z";

/// A request the receiver got: its request line and headers, and its body.
#[derive(Debug, Clone)]
struct Received {
    head: String,
    body: String,
}

impl Received {
    fn header(&self, name: &str) -> &str {
        self.head
            .lines()
            .find_map(|line| {
                let (header, value) = line.split_once(": ")?;
                header.eq_ignore_ascii_case(name).then_some(value)
            })
            .unwrap_or_else(|| panic!("no {name} header in {}", self.head))
            .trim()
    }

    fn json(&self) -> Value {
        serde_json::from_str(&self.body).unwrap()
    }

    /// Whether `secret` signed it, as Standard Webhooks check it.
    fn signed_with(&self, secret: &str) -> bool {
        let key = Base64::decode_vec(secret.strip_prefix("whsec_").unwrap()).unwrap();
        let mut mac = Hmac::<Sha256>::new_from_slice(&key).unwrap();
        let signed = format!(
            "{}.{}.{}",
            self.header("webhook-id"),
            self.header("webhook-timestamp"),
            self.body
        );
        mac.update(signed.as_bytes());
        let expected = format!("v1,{}", Base64::encode_string(&mac.finalize().into_bytes()));
        self.header("webhook-signature") == expected
    }
}

/// A service a webhook sends to, which answers every request with `status` and remembers them.
struct Receiver {
    url: String,
    received: Arc<Mutex<Vec<Received>>>,
    status: Arc<Mutex<u16>>,
}

impl Receiver {
    async fn start() -> Self {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/hook", listener.local_addr().unwrap());
        let received = Arc::new(Mutex::new(Vec::new()));
        let status = Arc::new(Mutex::new(200));
        let (seen, answer) = (Arc::clone(&received), Arc::clone(&status));
        tokio::spawn(async move {
            loop {
                let (mut stream, _) = listener.accept().await.unwrap();
                let mut request = Vec::new();
                let mut buffer = [0; 4096];
                // the headers, then as much body as they announce
                let (end, length) = loop {
                    let read = stream.read(&mut buffer).await.unwrap();
                    request.extend_from_slice(&buffer[..read]);
                    let text = String::from_utf8_lossy(&request).to_lowercase();
                    if let Some(end) = text.find("\r\n\r\n") {
                        let length: usize = text
                            .lines()
                            .find_map(|line| line.strip_prefix("content-length: "))
                            .map_or(0, |length| length.trim().parse().unwrap());
                        break (end + 4, end + 4 + length);
                    }
                };
                while request.len() < length {
                    let read = stream.read(&mut buffer).await.unwrap();
                    request.extend_from_slice(&buffer[..read]);
                }
                seen.lock().unwrap().push(Received {
                    head: String::from_utf8_lossy(&request[..end]).into_owned(),
                    body: String::from_utf8_lossy(&request[end..length]).into_owned(),
                });
                let status = *answer.lock().unwrap();
                let response = format!(
                    "HTTP/1.1 {status} Status\r\ncontent-length: 0\r\nconnection: close\r\n\r\n"
                );
                stream.write_all(response.as_bytes()).await.unwrap();
            }
        });
        Self {
            url,
            received,
            status,
        }
    }

    fn answer(&self, status: u16) {
        *self.status.lock().unwrap() = status;
    }

    fn received(&self) -> Vec<Received> {
        self.received.lock().unwrap().clone()
    }

    /// The `type`s of what it got, in order.
    fn types(&self) -> Vec<String> {
        self.received()
            .iter()
            .map(|received| received.json()["type"].as_str().unwrap().to_owned())
            .collect()
    }
}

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

async fn create(server: &mut TestServer, user: &mut Session, path: &str, body: Value) -> Value {
    send(server, user, "POST", path, Some(body), StatusCode::CREATED).await
}

async fn category(server: &mut TestServer, user: &mut Session, name: &str) -> i64 {
    create(server, user, "/api/v1/categories", json!({ "name": name })).await["id"]
        .as_i64()
        .unwrap()
}

async fn task(server: &mut TestServer, user: &mut Session, category: i64, title: &str) -> i64 {
    create(
        server,
        user,
        "/api/v1/tasks",
        json!({ "title": title, "category_id": category }),
    )
    .await["id"]
        .as_i64()
        .unwrap()
}

async fn webhook(
    server: &mut TestServer,
    user: &mut Session,
    service: &Receiver,
    scope: Value,
    actions: Value,
) -> Value {
    create(
        server,
        user,
        "/api/v1/webhooks",
        json!({ "name": "Home Assistant", "url": service.url, "scope": scope, "actions": actions }),
    )
    .await
}

/// Runs what is due until nothing is: the follower, then the deliveries it queued.
async fn run(server: &mut TestServer) {
    for _ in 0..10 {
        if server.client.run_due_tasks().await.unwrap() == 0 {
            return;
        }
    }
    panic!("the jobs keep coming");
}

#[cot::test]
async fn a_webhook_receives_an_event_when_a_task_is_created() {
    let mut server = TestServer::new(NOW).await;
    let service = Receiver::start().await;
    let mut anna = server.user("anna").await;
    let created = webhook(
        &mut server,
        &mut anna,
        &service,
        json!({ "kind": "user" }),
        json!(["task.created"]),
    )
    .await;
    let secret = created["secret"].as_str().unwrap().to_owned();
    assert!(secret.starts_with("whsec_"));
    let webhook_id = created["webhook"]["id"].as_i64().unwrap();
    assert_eq!(
        created["webhook"]["scope"],
        json!({ "kind": "user", "category_id": null })
    );
    assert_eq!(created["webhook"]["actions"], json!(["task.created"]));

    let inbox = send(
        &mut server,
        &mut anna,
        "GET",
        "/api/v1/categories",
        None,
        StatusCode::OK,
    )
    .await[0]["id"]
        .as_i64()
        .unwrap();
    let id = task(&mut server, &mut anna, inbox, "Water the plants").await;
    send(
        &mut server,
        &mut anna,
        "POST",
        &format!("/api/v1/tasks/{id}/complete"),
        None,
        StatusCode::OK,
    )
    .await;
    run(&mut server).await;

    let received = service.received();
    assert_eq!(received.len(), 1, "{received:?}");
    let delivery = &received[0];
    assert!(delivery.head.starts_with("POST /hook "));
    assert_eq!(delivery.header("content-type"), "application/json");
    assert!(delivery.signed_with(&secret));
    let body = delivery.json();
    assert_eq!(body["type"], "task.created");
    assert_eq!(body["webhook_id"], webhook_id);
    assert_eq!(body["timestamp"], "2026-10-30T09:00:00Z");
    let data = &body["data"];
    assert_eq!(data["entry"]["action"], "task.created");
    assert_eq!(data["entry"]["title"], "Water the plants");
    assert_eq!(data["entry"]["actor"]["username"], "anna");
    assert_eq!(data["before"], Value::Null);
    assert_eq!(data["after"]["title"], "Water the plants");
    assert_eq!(data["after"]["category_id"], inbox);

    // the delivery and how it went
    let deliveries = send(
        &mut server,
        &mut anna,
        "GET",
        &format!("/api/v1/webhooks/{webhook_id}/deliveries"),
        None,
        StatusCode::OK,
    )
    .await;
    assert_eq!(deliveries[0]["state"], "delivered");
    assert_eq!(deliveries[0]["status_code"], 200);
    assert_eq!(deliveries[0]["attempts"], 1);
    assert_eq!(deliveries[0]["action"], "task.created");
    assert_eq!(
        delivery.header("webhook-id"),
        deliveries[0]["id"].to_string()
    );
    let listed = send(
        &mut server,
        &mut anna,
        "GET",
        "/api/v1/webhooks",
        None,
        StatusCode::OK,
    )
    .await;
    assert_eq!(listed[0]["last_delivery"]["state"], "delivered");
    assert!(listed[0].get("secret").is_none());
}

#[cot::test]
async fn a_failed_delivery_is_tried_again_for_about_two_days() {
    let mut server = TestServer::new(NOW).await;
    let service = Receiver::start().await;
    let mut anna = server.user("anna").await;
    let created = webhook(
        &mut server,
        &mut anna,
        &service,
        json!({ "kind": "user" }),
        json!(["task.*"]),
    )
    .await;
    let deliveries = format!("/api/v1/webhooks/{}/deliveries", created["webhook"]["id"]);
    let errands = category(&mut server, &mut anna, "Errands").await;

    service.answer(500);
    task(&mut server, &mut anna, errands, "Post the parcel").await;
    run(&mut server).await;
    let listed = send(
        &mut server,
        &mut anna,
        "GET",
        &deliveries,
        None,
        StatusCode::OK,
    )
    .await;
    assert_eq!(listed[0]["state"], "retrying");
    assert_eq!(listed[0]["status_code"], 500);
    assert_eq!(
        listed[0]["error"],
        "the receiver answered 500 Internal Server Error"
    );

    // 30 seconds later it's tried again, and works
    service.answer(204);
    server.clock.advance(SignedDuration::from_secs(30));
    run(&mut server).await;
    let listed = send(
        &mut server,
        &mut anna,
        "GET",
        &deliveries,
        None,
        StatusCode::OK,
    )
    .await;
    assert_eq!(listed[0]["state"], "delivered");
    assert_eq!(listed[0]["attempts"], 2);
    assert_eq!(listed[0]["error"], Value::Null);
    let received = service.received();
    assert_eq!(received.len(), 2);
    // the same delivery, signed for each try
    assert_eq!(received[0].body, received[1].body);
    assert_eq!(
        received[0].header("webhook-id"),
        received[1].header("webhook-id")
    );

    // one that never works is given up on after 8 tries, about 45 hours later
    service.answer(503);
    task(&mut server, &mut anna, errands, "Return the library books").await;
    run(&mut server).await;
    for _ in 0..7 {
        server.clock.advance(SignedDuration::from_hours(36));
        run(&mut server).await;
    }
    let listed = send(
        &mut server,
        &mut anna,
        "GET",
        &deliveries,
        None,
        StatusCode::OK,
    )
    .await;
    assert_eq!(listed[0]["state"], "failed");
    assert_eq!(listed[0]["attempts"], 8);
    assert_eq!(service.received().len(), 10);
    server.clock.advance(SignedDuration::from_hours(100));
    run(&mut server).await;
    assert_eq!(service.received().len(), 10);
}

#[cot::test]
async fn a_category_webhook_gets_the_category_as_its_owner_reads_it() {
    let mut server = TestServer::new(NOW).await;
    let service = Receiver::start().await;
    let mut anna = server.user("anna").await;
    let mut bob = server.user("bob").await;
    let home = category(&mut server, &mut anna, "Home").await;
    let private = category(&mut server, &mut anna, "Anna's").await;
    create(
        &mut server,
        &mut anna,
        &format!("/api/v1/categories/{home}/members"),
        json!({ "username": "bob" }),
    )
    .await;
    let bobs = category(&mut server, &mut bob, "Bob's").await;
    let present = task(&mut server, &mut bob, bobs, "Buy a present").await;

    // only the owner sets one up
    let body = json!({ "name": "Feed", "url": service.url, "scope": { "kind": "category", "category_id": home } });
    let (status, _) = bob.post(&mut server, "/api/v1/webhooks", body).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    webhook(
        &mut server,
        &mut anna,
        &service,
        json!({ "kind": "category", "category_id": home }),
        json!([]),
    )
    .await;

    task(&mut server, &mut bob, home, "Fix the tap").await;
    task(&mut server, &mut anna, private, "Call the bank").await;
    send(
        &mut server,
        &mut bob,
        "PATCH",
        &format!("/api/v1/tasks/{present}"),
        Some(json!({ "category_id": home })),
        StatusCode::OK,
    )
    .await;
    run(&mut server).await;

    assert_eq!(service.types(), ["task.created", "task.moved"]);
    let moved = service.received()[1].json();
    // where it came from is Bob's, which Anna can't see
    assert_eq!(moved["data"]["before"]["category_id"], Value::Null);
    assert_eq!(moved["data"]["after"]["category_id"], home);
    assert_eq!(moved["data"]["entry"]["actor"]["username"], "bob");

    // Bob doesn't see it in his list, Anna does
    let listed = send(
        &mut server,
        &mut bob,
        "GET",
        "/api/v1/webhooks",
        None,
        StatusCode::OK,
    )
    .await;
    assert_eq!(listed, json!([]));
    let listed = send(
        &mut server,
        &mut anna,
        "GET",
        "/api/v1/webhooks",
        None,
        StatusCode::OK,
    )
    .await;
    assert_eq!(
        listed[0]["scope"],
        json!({ "kind": "category", "category_id": home })
    );
}

#[cot::test]
async fn a_users_webhook_gets_what_they_can_read() {
    let mut server = TestServer::new(NOW).await;
    let service = Receiver::start().await;
    let mut anna = server.user("anna").await;
    let mut bob = server.user("bob").await;
    let home = category(&mut server, &mut anna, "Home").await;
    let private = category(&mut server, &mut anna, "Anna's").await;
    create(
        &mut server,
        &mut anna,
        &format!("/api/v1/categories/{home}/members"),
        json!({ "username": "bob" }),
    )
    .await;
    webhook(
        &mut server,
        &mut bob,
        &service,
        json!({ "kind": "user" }),
        json!([]),
    )
    .await;

    task(&mut server, &mut anna, home, "Fix the tap").await;
    task(&mut server, &mut anna, private, "Call the bank").await;
    send(
        &mut server,
        &mut bob,
        "PUT",
        "/api/v1/me/free-time",
        Some(json!({ "week": { "type": "every_day", "hours": 2 } })),
        StatusCode::OK,
    )
    .await;
    send(
        &mut server,
        &mut anna,
        "PUT",
        "/api/v1/me/free-time",
        Some(json!({ "week": { "type": "every_day", "hours": 3 } })),
        StatusCode::OK,
    )
    .await;
    run(&mut server).await;
    // its own creation is a change to Bob's settings too
    assert_eq!(
        service.types(),
        ["webhook.created", "task.created", "free_time.updated"]
    );
    assert_eq!(
        service.received()[1].json()["data"]["entry"]["title"],
        "Fix the tap"
    );

    // once Bob leaves, Home's changes no longer reach him
    let bob_id = send(
        &mut server,
        &mut bob,
        "GET",
        "/api/v1/me",
        None,
        StatusCode::OK,
    )
    .await["id"]
        .clone();
    send(
        &mut server,
        &mut bob,
        "DELETE",
        &format!("/api/v1/categories/{home}/members/{bob_id}"),
        None,
        StatusCode::NO_CONTENT,
    )
    .await;
    task(&mut server, &mut anna, home, "Oil the hinges").await;
    run(&mut server).await;
    assert_eq!(service.types().len(), 3);
}

#[cot::test]
async fn a_server_webhook_is_for_admins_and_gets_everything() {
    let mut server = TestServer::new(NOW).await;
    let service = Receiver::start().await;
    let mut anna = server.user("anna").await;
    let mut bob = server.user("bob").await;
    let mut admin = server.admin().await;
    let anna_id = send(
        &mut server,
        &mut anna,
        "GET",
        "/api/v1/me",
        None,
        StatusCode::OK,
    )
    .await["id"]
        .clone();

    let body = json!({ "name": "Mirror", "url": service.url, "scope": { "kind": "server" } });
    let (status, _) = anna.post(&mut server, "/api/v1/webhooks", body).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    webhook(
        &mut server,
        &mut admin,
        &service,
        json!({ "kind": "server", "user_id": anna_id }),
        json!(["task.*"]),
    )
    .await;

    let annas = category(&mut server, &mut anna, "Anna's").await;
    let bobs = category(&mut server, &mut bob, "Bob's").await;
    task(&mut server, &mut anna, annas, "Call the bank").await;
    task(&mut server, &mut bob, bobs, "Buy a present").await;
    run(&mut server).await;
    // Anna's private task, and nothing of Bob's
    assert_eq!(service.types(), ["task.created"]);
    assert_eq!(
        service.received()[0].json()["data"]["after"]["title"],
        "Call the bank"
    );
    assert_eq!(
        service.received()[0].json()["data"]["after"]["category_id"],
        annas
    );
}

#[cot::test]
async fn a_webhook_can_be_tested_paused_resigned_and_removed() {
    let mut server = TestServer::new(NOW).await;
    let service = Receiver::start().await;
    let mut anna = server.user("anna").await;
    let created = webhook(
        &mut server,
        &mut anna,
        &service,
        json!({ "kind": "user" }),
        json!(["task.*"]),
    )
    .await;
    let path = format!("/api/v1/webhooks/{}", created["webhook"]["id"]);
    let first_secret = created["secret"].as_str().unwrap().to_owned();
    let errands = category(&mut server, &mut anna, "Errands").await;

    let test = create(&mut server, &mut anna, &format!("{path}/test"), json!({})).await;
    assert_eq!(test["action"], "webhook.test");
    assert_eq!(test["state"], "pending");
    run(&mut server).await;
    assert_eq!(service.types(), ["webhook.test"]);
    assert_eq!(service.received()[0].json()["data"], Value::Null);
    assert!(service.received()[0].signed_with(&first_secret));

    // a new secret signs what follows
    let secret = send(
        &mut server,
        &mut anna,
        "POST",
        &format!("{path}/secret"),
        None,
        StatusCode::OK,
    )
    .await["secret"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_ne!(secret, first_secret);
    task(&mut server, &mut anna, errands, "Post the parcel").await;
    run(&mut server).await;
    assert!(service.received()[1].signed_with(&secret));
    assert!(!service.received()[1].signed_with(&first_secret));

    // while paused, changes aren't sent, then or later
    let paused = send(
        &mut server,
        &mut anna,
        "PATCH",
        &path,
        Some(json!({ "active": false, "name": "HA" })),
        StatusCode::OK,
    )
    .await;
    assert_eq!(paused["active"], false);
    assert_eq!(paused["name"], "HA");
    task(&mut server, &mut anna, errands, "Buy stamps").await;
    run(&mut server).await;
    send(
        &mut server,
        &mut anna,
        "PATCH",
        &path,
        Some(json!({ "active": true })),
        StatusCode::OK,
    )
    .await;
    run(&mut server).await;
    assert_eq!(service.received().len(), 2);

    // it's in the history of Anna's settings, without its URL
    let mine = send(
        &mut server,
        &mut anna,
        "GET",
        "/api/v1/me/history",
        None,
        StatusCode::OK,
    )
    .await;
    let entry = &mine["entries"][0];
    assert_eq!(entry["action"], "webhook.updated");
    assert!(
        entry["changes"]
            .as_array()
            .unwrap()
            .iter()
            .all(|change| change["field"] != "url")
    );

    // nobody else sees it
    let mut bob = server.user("bob").await;
    let (status, _) = bob.get(&mut server, &path).await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    send(
        &mut server,
        &mut anna,
        "DELETE",
        &path,
        None,
        StatusCode::NO_CONTENT,
    )
    .await;
    let (status, _) = anna.get(&mut server, &path).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[cot::test]
async fn a_webhook_needs_a_url_and_actions_it_can_take() {
    let mut server = TestServer::new(NOW).await;
    let mut anna = server.user("anna").await;
    for (body, message) in [
        (
            json!({ "name": "x", "url": "ftp://example.com", "scope": { "kind": "user" } }),
            "a webhook's URL starts with http:// or https:// and has a host",
        ),
        (
            json!({ "name": " ", "url": "https://example.com", "scope": { "kind": "user" } }),
            "a webhook's name has 1 to 64 characters",
        ),
        (
            json!({ "name": "x", "url": "https://example.com", "scope": { "kind": "user" }, "actions": ["task"] }),
            "`task` isn't an action such as `task.completed` or `task.*`",
        ),
    ] {
        let (status, problem) = anna.post(&mut server, "/api/v1/webhooks", body).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{problem}");
        assert_eq!(problem["detail"], message);
    }
}
