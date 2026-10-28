//! What the admin does with accounts (S2): invitations, password resets, deactivating, making
//! admins and deleting accounts.

mod common;

use common::{Session, TestServer};
use cot::StatusCode;
use jiff::SignedDuration;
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

async fn invite(server: &mut TestServer, admin: &mut Session, note: &str) -> Value {
    send(
        server,
        admin,
        "POST",
        "/api/v1/invitations",
        Some(json!({ "note": note })),
        StatusCode::CREATED,
    )
    .await
}

#[cot::test]
async fn an_invitation_sets_up_an_account_once() {
    let mut server = TestServer::new(NOW).await;
    let mut admin = server.admin().await;
    let created = invite(&mut server, &mut admin, "Carol").await;
    assert_eq!(created["invitation"]["state"], "pending");
    assert_eq!(created["invitation"]["expires"], "2026-11-04T09:00:00Z");
    let token = created["token"].as_str().unwrap().to_owned();

    let mut carol = Session::default();
    let check = send(
        &mut server,
        &mut carol,
        "GET",
        &format!("/api/v1/join/{token}"),
        None,
        StatusCode::OK,
    )
    .await;
    assert_eq!(check["expires"], "2026-11-04T09:00:00Z");
    let user = send(
        &mut server,
        &mut carol,
        "POST",
        &format!("/api/v1/join/{token}"),
        Some(
            json!({ "username": "carol", "display_name": "Carol", "password": "secret",
                     "time_zone": "Europe/Warsaw" }),
        ),
        StatusCode::CREATED,
    )
    .await;
    assert_eq!(user["display_name"], "Carol");
    // joining logs in
    let me = send(
        &mut server,
        &mut carol,
        "GET",
        "/api/v1/me",
        None,
        StatusCode::OK,
    )
    .await;
    assert_eq!(me["username"], "carol");
    let categories = send(
        &mut server,
        &mut carol,
        "GET",
        "/api/v1/categories",
        None,
        StatusCode::OK,
    )
    .await;
    assert_eq!(categories[0]["name"], "Inbox");

    let (status, _) = Session::default()
        .post(
            &mut server,
            &format!("/api/v1/join/{token}"),
            json!({ "username": "carol2", "password": "secret" }),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    let invitations = send(
        &mut server,
        &mut admin,
        "GET",
        "/api/v1/invitations",
        None,
        StatusCode::OK,
    )
    .await;
    assert_eq!(invitations[0]["state"], "used");
    assert_eq!(invitations[0]["user_id"], user["id"]);
    assert_eq!(invitations[0]["note"], "Carol");
}

#[cot::test]
async fn invitations_expire_and_can_be_taken_back() {
    let mut server = TestServer::new(NOW).await;
    let mut admin = server.admin().await;
    let late = invite(&mut server, &mut admin, "late").await;
    let revoked = invite(&mut server, &mut admin, "revoked").await;
    send(
        &mut server,
        &mut admin,
        "DELETE",
        &format!("/api/v1/invitations/{}", revoked["invitation"]["id"]),
        None,
        StatusCode::NO_CONTENT,
    )
    .await;
    let (status, _) = Session::default()
        .get(
            &mut server,
            &format!("/api/v1/join/{}", revoked["token"].as_str().unwrap()),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    server.clock.advance(SignedDuration::from_hours(24 * 8));
    let (status, problem) = Session::default()
        .get(
            &mut server,
            &format!("/api/v1/join/{}", late["token"].as_str().unwrap()),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT, "{problem}");
    assert!(
        problem["detail"].as_str().unwrap().contains("expired"),
        "{problem}"
    );

    // only an admin invites
    let mut bob = server.user("bob").await;
    let (status, _) = bob
        .post(&mut server, "/api/v1/invitations", json!({}))
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
}

#[cot::test]
async fn a_password_reset_logs_out_everywhere() {
    let mut server = TestServer::new(NOW).await;
    let mut admin = server.admin().await;
    let mut bob = server.user("bob").await;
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
    let reset = send(
        &mut server,
        &mut admin,
        "POST",
        &format!("/api/v1/users/{bob_id}/password-reset"),
        None,
        StatusCode::CREATED,
    )
    .await;
    let token = reset["token"].as_str().unwrap().to_owned();
    let mut fresh = Session::default();
    let check = send(
        &mut server,
        &mut fresh,
        "GET",
        &format!("/api/v1/password-reset/{token}"),
        None,
        StatusCode::OK,
    )
    .await;
    assert_eq!(check["username"], "bob");
    send(
        &mut server,
        &mut fresh,
        "POST",
        &format!("/api/v1/password-reset/{token}"),
        Some(json!({ "password": "new password" })),
        StatusCode::OK,
    )
    .await;
    send(
        &mut server,
        &mut fresh,
        "GET",
        "/api/v1/me",
        None,
        StatusCode::OK,
    )
    .await;

    // the old session ends with the old password
    let (status, _) = bob.get(&mut server, "/api/v1/me").await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _) = Session::default()
        .post(
            &mut server,
            "/api/v1/session",
            json!({ "username": "bob", "password": "password" }),
        )
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    server.login("bob", "new password").await;
}

#[cot::test]
async fn a_deactivated_account_cant_log_in_until_reactivated() {
    let mut server = TestServer::new(NOW).await;
    let mut admin = server.admin().await;
    let mut bob = server.user("bob").await;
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
    let token = send(
        &mut server,
        &mut bob,
        "POST",
        "/api/v1/tokens",
        Some(json!({ "name": "script" })),
        StatusCode::CREATED,
    )
    .await["secret"]
        .as_str()
        .unwrap()
        .to_owned();
    let path = format!("/api/v1/users/{bob_id}");
    let account = send(
        &mut server,
        &mut admin,
        "PATCH",
        &path,
        Some(json!({ "active": false })),
        StatusCode::OK,
    )
    .await;
    assert_eq!(account["active"], false);

    let (status, _) = bob.get(&mut server, "/api/v1/me").await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _) = Session::with_token(&token)
        .get(&mut server, "/api/v1/me")
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _) = Session::default()
        .post(
            &mut server,
            "/api/v1/session",
            json!({ "username": "bob", "password": "password" }),
        )
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    send(
        &mut server,
        &mut admin,
        "PATCH",
        &path,
        Some(json!({ "active": true })),
        StatusCode::OK,
    )
    .await;
    let (status, _) = Session::with_token(&token)
        .get(&mut server, "/api/v1/me")
        .await;
    assert_eq!(status, StatusCode::OK);
}

#[cot::test]
async fn there_is_always_an_active_admin() {
    let mut server = TestServer::new(NOW).await;
    let mut admin = server.admin().await;
    let mut bob = server.user("bob").await;
    let accounts = send(
        &mut server,
        &mut admin,
        "GET",
        "/api/v1/users",
        None,
        StatusCode::OK,
    )
    .await;
    let admin_id = accounts[0]["id"].clone();
    let bob_id = accounts[1]["id"].clone();
    assert_eq!(accounts[1]["username"], "bob");
    assert_eq!(accounts[1]["is_admin"], false);

    let (status, _) = admin
        .patch(
            &mut server,
            &format!("/api/v1/users/{admin_id}"),
            json!({ "is_admin": false }),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    let (status, _) = admin
        .patch(
            &mut server,
            &format!("/api/v1/users/{admin_id}"),
            json!({ "active": false }),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT);

    // with bob an admin too, the first admin can step down
    send(
        &mut server,
        &mut admin,
        "PATCH",
        &format!("/api/v1/users/{bob_id}"),
        Some(json!({ "is_admin": true })),
        StatusCode::OK,
    )
    .await;
    send(
        &mut server,
        &mut admin,
        "PATCH",
        &format!("/api/v1/users/{admin_id}"),
        Some(json!({ "is_admin": false })),
        StatusCode::OK,
    )
    .await;
    let (status, _) = admin.get(&mut server, "/api/v1/users").await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    send(
        &mut server,
        &mut bob,
        "GET",
        "/api/v1/users",
        None,
        StatusCode::OK,
    )
    .await;
}

#[cot::test]
async fn deleting_an_account_passes_on_what_it_shared() {
    let mut server = TestServer::new(NOW).await;
    let mut admin = server.admin().await;
    let mut anna = server.user("anna").await;
    let mut ben = server.user("ben").await;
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
    let house = send(
        &mut server,
        &mut anna,
        "POST",
        "/api/v1/categories",
        Some(json!({ "name": "House" })),
        StatusCode::CREATED,
    )
    .await;
    send(
        &mut server,
        &mut anna,
        "POST",
        "/api/v1/tasks",
        Some(json!({ "title": "Private errand" })),
        StatusCode::CREATED,
    )
    .await;
    let chore = send(
        &mut server,
        &mut anna,
        "POST",
        "/api/v1/tasks",
        Some(json!({ "title": "Mow", "category_id": house["id"] })),
        StatusCode::CREATED,
    )
    .await;
    send(
        &mut server,
        &mut anna,
        "POST",
        &format!("/api/v1/categories/{}/members", house["id"]),
        Some(json!({ "username": "ben", "existing_tasks": "owner" })),
        StatusCode::CREATED,
    )
    .await;

    send(
        &mut server,
        &mut admin,
        "DELETE",
        &format!("/api/v1/users/{anna_id}"),
        None,
        StatusCode::NO_CONTENT,
    )
    .await;
    let (status, _) = anna.get(&mut server, "/api/v1/me").await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let house_now = send(
        &mut server,
        &mut ben,
        "GET",
        &format!("/api/v1/categories/{}", house["id"]),
        None,
        StatusCode::OK,
    )
    .await;
    assert_eq!(house_now["role"], "owner");
    // House is ben's alone now, so its task is his
    let chore_now = send(
        &mut server,
        &mut ben,
        "GET",
        &format!("/api/v1/tasks/{}", chore["id"]),
        None,
        StatusCode::OK,
    )
    .await;
    assert_eq!(chore_now["assignee_id"], house_now["owner_id"]);
    let accounts = send(
        &mut server,
        &mut admin,
        "GET",
        "/api/v1/users",
        None,
        StatusCode::OK,
    )
    .await;
    let usernames: Vec<&str> = accounts
        .as_array()
        .unwrap()
        .iter()
        .map(|account| account["username"].as_str().unwrap())
        .collect();
    assert_eq!(usernames, ["admin", "ben"]);
}
