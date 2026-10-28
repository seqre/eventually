//! Accounts, logging in, the time zone setting and API tokens (S1, S2, S8, A2).

mod common;

use common::{ADMIN, ADMIN_PASSWORD, Session, TestServer};
use cot::StatusCode;
use serde_json::json;

const NOW: &str = "2026-10-25T12:00:00Z";

#[cot::test]
async fn the_first_admin_is_created_on_install() {
    let mut server = TestServer::new(NOW).await;
    let mut admin = server.admin().await;

    let me = admin
        .ok(&mut server, "GET", "/api/v1/me", None, StatusCode::OK)
        .await;
    assert_eq!(me["username"], ADMIN);
    assert_eq!(me["is_admin"], true);
    assert_eq!(me["time_zone"], "UTC");
}

#[cot::test]
async fn wrong_password_is_rejected() {
    let mut server = TestServer::new(NOW).await;
    let mut session = Session::default();

    let (status, problem) = session
        .post(
            &mut server,
            "/api/v1/session",
            json!({ "username": ADMIN, "password": "wrong" }),
        )
        .await;

    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(problem["status"], 401);
    assert_eq!(problem["detail"], "wrong username or password");
}

#[cot::test]
async fn requests_without_login_are_rejected() {
    let mut server = TestServer::new(NOW).await;
    let mut session = Session::default();

    for path in ["/api/v1/me", "/api/v1/categories", "/api/v1/tokens"] {
        let (status, problem) = session.get(&mut server, path).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{path}");
        assert_eq!(problem["title"], "Unauthorized");
    }
}

#[cot::test]
async fn logging_out_ends_the_session() {
    let mut server = TestServer::new(NOW).await;
    let mut admin = server.admin().await;

    admin
        .ok(
            &mut server,
            "DELETE",
            "/api/v1/session",
            None,
            StatusCode::NO_CONTENT,
        )
        .await;

    let (status, _) = admin.get(&mut server, "/api/v1/me").await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[cot::test]
async fn only_the_admin_creates_accounts() {
    let mut server = TestServer::new(NOW).await;
    let mut bob = server.user("bob").await;

    let (status, problem) = bob
        .post(
            &mut server,
            "/api/v1/users",
            json!({ "username": "eve", "password": "password" }),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(problem["detail"], "only the admin can do this");

    // usernames are unique
    let mut admin = server.admin().await;
    let (status, _) = admin
        .post(
            &mut server,
            "/api/v1/users",
            json!({ "username": "bob", "password": "password" }),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
}

#[cot::test]
async fn new_users_get_an_inbox() {
    let mut server = TestServer::new(NOW).await;
    let mut bob = server.user("bob").await;

    let categories = bob
        .ok(
            &mut server,
            "GET",
            "/api/v1/categories",
            None,
            StatusCode::OK,
        )
        .await;
    assert_eq!(
        categories,
        json!([{
            "id": categories[0]["id"],
            "name": "Inbox",
            "parent_id": null,
            "is_inbox": true,
            "owner_id": categories[0]["owner_id"],
            "shared": false,
            "role": "owner",
        }])
    );
}

#[cot::test]
async fn time_zone_setting() {
    let mut server = TestServer::new(NOW).await;
    let mut bob = server.user("bob").await;

    let me = bob
        .ok(
            &mut server,
            "PATCH",
            "/api/v1/me",
            Some(json!({ "time_zone": "America/New_York" })),
            StatusCode::OK,
        )
        .await;
    assert_eq!(me["time_zone"], "America/New_York");

    let (status, problem) = bob
        .patch(
            &mut server,
            "/api/v1/me",
            json!({ "time_zone": "Mars/Olympus_Mons" }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(problem["detail"], "unknown time zone `Mars/Olympus_Mons`");

    let events = eventually::events::all(server.client.context().database())
        .await
        .unwrap();
    let update = events.last().unwrap();
    assert_eq!(update.action, "user.updated");
    assert!(
        update
            .after
            .as_deref()
            .unwrap()
            .contains("America/New_York")
    );
}

#[cot::test]
async fn api_tokens_can_be_listed_and_deleted() {
    let mut server = TestServer::new(NOW).await;
    let mut bob = server.user("bob").await;

    let created = bob
        .ok(
            &mut server,
            "POST",
            "/api/v1/tokens",
            Some(json!({ "name": "phone" })),
            StatusCode::CREATED,
        )
        .await;
    let secret = created["secret"].as_str().unwrap();
    assert_eq!(created["token"]["name"], "phone");

    // the token works on its own, without the session
    let mut phone = Session::with_token(secret);
    let me = phone
        .ok(&mut server, "GET", "/api/v1/me", None, StatusCode::OK)
        .await;
    assert_eq!(me["username"], "bob");

    // the list doesn't include the secret
    let tokens = bob
        .ok(&mut server, "GET", "/api/v1/tokens", None, StatusCode::OK)
        .await;
    assert_eq!(tokens, json!([created["token"]]));

    let id = created["token"]["id"].as_i64().unwrap();
    bob.ok(
        &mut server,
        "DELETE",
        &format!("/api/v1/tokens/{id}"),
        None,
        StatusCode::NO_CONTENT,
    )
    .await;
    let (status, _) = phone.get(&mut server, "/api/v1/me").await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    // a token that isn't valid doesn't fall back to anything
    let mut forged = Session::with_token("not a token");
    let (status, _) = forged.get(&mut server, "/api/v1/me").await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[cot::test]
async fn users_cant_delete_each_others_tokens() {
    let mut server = TestServer::new(NOW).await;
    let mut bob = server.user("bob").await;
    let created = bob
        .ok(
            &mut server,
            "POST",
            "/api/v1/tokens",
            Some(json!({ "name": "phone" })),
            StatusCode::CREATED,
        )
        .await;

    let mut admin = server.login(ADMIN, ADMIN_PASSWORD).await;
    let (status, _) = admin
        .delete(
            &mut server,
            &format!("/api/v1/tokens/{}", created["token"]["id"]),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}
