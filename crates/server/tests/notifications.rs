//! Reminders and notifications (N1–N5).
//!
//! The M10a scenario (docs/MILESTONES.md): with a faked clock, a user with quiet hours from 22:00
//! gets one morning digest that includes a pacing warning and a task assigned to them the evening
//! before, a muted shared category produces nothing, and a missed "sometime this week" deadline
//! moves to the next week. The digest is in the notification feed and is pushed to their browser.
//!
//! The M11a scenario: a test notification reaches every registered device of a user.

mod common;

use std::sync::{Arc, Mutex};

use base64ct::{Base64UrlUnpadded, Encoding};
use common::{Session, TestServer};
use cot::StatusCode;
use jiff::{SignedDuration, Timestamp};
use p256::SecretKey;
use p256::elliptic_curve::sec1::ToEncodedPoint;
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

/// A push the push service got: its request line and headers, in lower case, and its body.
#[derive(Debug, Clone)]
struct Pushed {
    head: String,
    body: Vec<u8>,
}

/// A push service that answers every push with `status`, and remembers the pushes.
struct PushService {
    endpoint: String,
    pushes: Arc<Mutex<Vec<Pushed>>>,
    status: Arc<Mutex<u16>>,
}

impl PushService {
    /// Starts a push service for one browser, whose pushes go to `/push/{name}`.
    async fn start(status: u16, name: &str) -> Self {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let endpoint = format!("http://{}/push/{name}", listener.local_addr().unwrap());
        let pushes = Arc::new(Mutex::new(Vec::new()));
        let status = Arc::new(Mutex::new(status));
        let (seen, answer) = (Arc::clone(&pushes), Arc::clone(&status));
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
                seen.lock().unwrap().push(Pushed {
                    head: String::from_utf8_lossy(&request[..end]).to_lowercase(),
                    body: request[end..length].to_vec(),
                });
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

    fn pushed(&self, index: usize) -> Pushed {
        self.pushes.lock().unwrap()[index].clone()
    }
}

/// A browser's own keys for push, made from `seed`, to decrypt what is pushed to it.
struct BrowserKeys {
    secret: SecretKey,
    auth: [u8; 16],
}

impl BrowserKeys {
    fn new(seed: u8) -> Self {
        Self {
            secret: SecretKey::from_slice(&[seed; 32]).unwrap(),
            auth: [seed; 16],
        }
    }

    /// The device as `POST /api/v1/me/push-devices` takes it.
    fn device(&self, push: &PushService, name: &str) -> Value {
        let public = self.secret.public_key().to_encoded_point(false);
        json!({
            "endpoint": push.endpoint,
            "keys": {
                "p256dh": Base64UrlUnpadded::encode_string(public.as_bytes()),
                "auth": Base64UrlUnpadded::encode_string(&self.auth),
            },
            "name": name,
        })
    }

    /// What was pushed, decrypted as the browser does it.
    fn decrypt(&self, pushed: &Pushed) -> Value {
        let auth = web_push_native::Auth::clone_from_slice(&self.auth);
        let message = web_push_native::decrypt(pushed.body.clone(), &self.secret, &auth).unwrap();
        serde_json::from_slice(&message).unwrap()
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
    let push = PushService::start(201, "ann").await;
    let browser = BrowserKeys::new(1);
    send(
        &mut server,
        &mut ann,
        "POST",
        "/api/v1/me/push-devices",
        browser.device(&push, "Firefox · Linux"),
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
    let pushed = push.pushed(0);
    let message = browser.decrypt(&pushed);
    assert_eq!(message["type"], "digest");
    assert_eq!(message["slot"], "morning");
    let pushed = pushed.head;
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
    let path = "/api/v1/me/push-devices";

    let device = |endpoint: &str, p256dh: &str, auth: &str, name: &str| json!({ "endpoint": endpoint, "keys": { "p256dh": p256dh, "auth": auth }, "name": name });
    let long = "x".repeat(65);
    for invalid in [
        device("http://push.example.com/ann", P256DH, AUTH, "Phone"),
        device("https://push.example.com/ann", "nope", AUTH, "Phone"),
        device("https://push.example.com/ann", P256DH, "AAAA", "Phone"),
        device("https://push.example.com/ann", P256DH, AUTH, "  "),
        device("https://push.example.com/ann", P256DH, AUTH, &long),
    ] {
        let (status, body) = ann.request(&mut server, "POST", path, Some(invalid)).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    }

    // the push service fails at first
    let push = PushService::start(500, "ann").await;
    let registered = send(
        &mut server,
        &mut ann,
        "POST",
        path,
        device(&push.endpoint, P256DH, AUTH, "Phone"),
    )
    .await;
    assert_eq!(get(&mut server, &mut ann, path).await, json!([registered]));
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

    // a device whose subscription the push service no longer knows is removed
    *push.status.lock().unwrap() = 410;
    at(&mut server, "2026-11-09T07:00:00Z").await;
    server.client.run_due_tasks().await.unwrap();
    assert_eq!(push.pushes(), 3);
    assert_eq!(get(&mut server, &mut ann, path).await, json!([]));
}

#[cot::test]
#[expect(
    clippy::too_many_lines,
    reason = "the scenario reads best in one piece"
)]
async fn a_test_notification_reaches_every_device() {
    let mut server = TestServer::new(NOW).await;
    let mut ann = server.user("ann").await;
    let mut ben = server.user("ben").await;
    let path = "/api/v1/me/push-devices";
    assert_eq!(get(&mut server, &mut ann, path).await, json!([]));

    // Ann turns push on in her phone and her laptop
    let (phone, phone_keys) = (PushService::start(201, "phone").await, BrowserKeys::new(1));
    let (laptop, laptop_keys) = (PushService::start(201, "laptop").await, BrowserKeys::new(2));
    let on_phone = send(
        &mut server,
        &mut ann,
        "POST",
        path,
        phone_keys.device(&phone, " Firefox · Android "),
    )
    .await;
    assert_eq!(on_phone["name"], "Firefox · Android");
    assert_eq!(on_phone["endpoint"], json!(phone.endpoint));
    assert_eq!(on_phone["created"], NOW);
    let on_laptop = send(
        &mut server,
        &mut ann,
        "POST",
        path,
        laptop_keys.device(&laptop, "Chrome · Linux"),
    )
    .await;

    // turning it on again in the phone keeps the device and its name
    let again = send(
        &mut server,
        &mut ann,
        "POST",
        path,
        phone_keys.device(&phone, "Something else"),
    )
    .await;
    assert_eq!(again, on_phone);

    // she names her phone; Ben can't
    let phone_path = format!("{path}/{}", on_phone["id"]);
    let (status, _) = ben
        .request(
            &mut server,
            "PATCH",
            &phone_path,
            Some(json!({ "name": "Ben's" })),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = ann
        .request(
            &mut server,
            "PATCH",
            &phone_path,
            Some(json!({ "name": "" })),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let renamed = send(
        &mut server,
        &mut ann,
        "PATCH",
        &phone_path,
        json!({ "name": "Ann's phone" }),
    )
    .await;
    assert_eq!(renamed["name"], "Ann's phone");
    let devices = get(&mut server, &mut ann, path).await;
    assert_eq!(devices, json!([renamed, on_laptop]));

    // a test notification goes to both, each encrypted for its own browser, in her quiet hours too
    at(&mut server, "2026-11-08T22:30:00Z").await;
    let test = send(
        &mut server,
        &mut ann,
        "POST",
        &format!("{path}/test"),
        json!({}),
    )
    .await;
    assert_eq!(test, json!({ "devices": 2 }));
    server.client.run_due_tasks().await.unwrap();
    assert_eq!((phone.pushes(), laptop.pushes()), (1, 1));
    assert!(phone.pushed(0).head.starts_with("post /push/phone "));
    assert!(laptop.pushed(0).head.starts_with("post /push/laptop "));
    assert_eq!(
        phone_keys.decrypt(&phone.pushed(0)),
        json!({ "type": "test", "device": "Ann's phone" })
    );
    assert_eq!(
        laptop_keys.decrypt(&laptop.pushed(0)),
        json!({ "type": "test", "device": "Chrome · Linux" })
    );

    // Ben turns push on in the laptop's browser: it's his device now
    send(
        &mut server,
        &mut ben,
        "POST",
        path,
        laptop_keys.device(&laptop, "Chrome · Linux"),
    )
    .await;
    assert_eq!(get(&mut server, &mut ann, path).await, json!([renamed]));
    let test = send(
        &mut server,
        &mut ann,
        "POST",
        &format!("{path}/test"),
        json!({}),
    )
    .await;
    assert_eq!(test, json!({ "devices": 1 }));
    server.client.run_due_tasks().await.unwrap();
    assert_eq!((phone.pushes(), laptop.pushes()), (2, 1));

    // she turns it off in her phone
    ann.ok(
        &mut server,
        "DELETE",
        &phone_path,
        None,
        StatusCode::NO_CONTENT,
    )
    .await;
    assert_eq!(get(&mut server, &mut ann, path).await, json!([]));
    let (status, _) = ann.request(&mut server, "DELETE", &phone_path, None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let test = send(
        &mut server,
        &mut ann,
        "POST",
        &format!("{path}/test"),
        json!({}),
    )
    .await;
    assert_eq!(test, json!({ "devices": 0 }));
}
