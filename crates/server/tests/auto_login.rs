//! Logging browsers in as one user without the login screen (S9).

mod common;

use cot::StatusCode;
use serde_json::{Value, json};

use common::{ADMIN, ADMIN_PASSWORD, Session, TestServer};

const NOW: &str = "2026-12-04T10:00:00Z";
const LOGGED_OUT: &str = "eventually_logged_out";

async fn auto_login(server: &mut TestServer, browser: &mut Session) -> (StatusCode, Value) {
    browser
        .request(server, "POST", "/api/v1/session/auto", None)
        .await
}

#[cot::test]
async fn automatic_login_is_off_unless_set() {
    let mut server = TestServer::new(NOW).await;
    let mut browser = Session::default();

    let (status, _) = browser.get(&mut server, "/api/v1/session/auto").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = auto_login(&mut server, &mut browser).await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // logging out leaves no cookie behind either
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
    assert_eq!(admin.cookie(LOGGED_OUT), None);
}

#[cot::test]
async fn a_browser_logs_in_as_the_user_with_their_permissions() {
    let mut server = TestServer::with_auto_login(NOW, ADMIN).await;
    let mut browser = Session::default();

    let check = browser
        .ok(
            &mut server,
            "GET",
            "/api/v1/session/auto",
            None,
            StatusCode::OK,
        )
        .await;
    assert_eq!(check, json!({ "display_name": ADMIN, "logged_out": false }));

    // without logging in, nothing else is open
    let (status, _) = browser.get(&mut server, "/api/v1/me").await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    let (status, user) = auto_login(&mut server, &mut browser).await;
    assert_eq!(status, StatusCode::OK, "{user}");
    assert_eq!(user["username"], ADMIN);
    let me = browser
        .ok(&mut server, "GET", "/api/v1/me", None, StatusCode::OK)
        .await;
    assert_eq!(me["is_admin"], true);
    browser
        .ok(&mut server, "GET", "/api/v1/users", None, StatusCode::OK)
        .await;
}

#[cot::test]
async fn a_browser_logged_in_already_stays_who_it_is() {
    let mut server = TestServer::with_auto_login(NOW, ADMIN).await;
    let mut bob = server.user("bob").await;

    let (status, user) = auto_login(&mut server, &mut bob).await;
    assert_eq!(status, StatusCode::OK, "{user}");
    assert_eq!(user["username"], "bob");
}

#[cot::test]
async fn after_logging_out_the_browser_asks_before_logging_in_again() {
    let mut server = TestServer::with_auto_login(NOW, ADMIN).await;
    let mut browser = Session::default();
    auto_login(&mut server, &mut browser).await;

    browser
        .ok(
            &mut server,
            "DELETE",
            "/api/v1/session",
            None,
            StatusCode::NO_CONTENT,
        )
        .await;
    assert_eq!(browser.cookie(LOGGED_OUT), Some("1"));
    let (status, _) = browser.get(&mut server, "/api/v1/me").await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let check = browser
        .ok(
            &mut server,
            "GET",
            "/api/v1/session/auto",
            None,
            StatusCode::OK,
        )
        .await;
    assert_eq!(check["logged_out"], true);

    // someone else can log in with their password, and logging out keeps the login screen
    let mut bob = server.user("bob").await;
    bob.ok(
        &mut server,
        "DELETE",
        "/api/v1/session",
        None,
        StatusCode::NO_CONTENT,
    )
    .await;
    let (status, _) = browser
        .post(
            &mut server,
            "/api/v1/session",
            json!({ "username": "bob", "password": "password" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let me = browser
        .ok(&mut server, "GET", "/api/v1/me", None, StatusCode::OK)
        .await;
    assert_eq!(me["username"], "bob");
    browser
        .ok(
            &mut server,
            "DELETE",
            "/api/v1/session",
            None,
            StatusCode::NO_CONTENT,
        )
        .await;
    assert_eq!(browser.cookie(LOGGED_OUT), Some("1"));

    // choosing to go on as the user logs in again and forgets the logout
    let (status, user) = auto_login(&mut server, &mut browser).await;
    assert_eq!(status, StatusCode::OK, "{user}");
    assert_eq!(user["username"], ADMIN);
    assert_eq!(browser.cookie(LOGGED_OUT), None);
    let check = browser
        .ok(
            &mut server,
            "GET",
            "/api/v1/session/auto",
            None,
            StatusCode::OK,
        )
        .await;
    assert_eq!(check["logged_out"], false);
}

#[cot::test]
async fn a_user_who_isnt_an_admin_can_be_the_one() {
    let dir = tempfile::tempdir().unwrap();
    {
        let mut server = TestServer::in_dir(NOW, dir.path()).await;
        let mut admin = server.admin().await;
        admin
            .ok(
                &mut server,
                "POST",
                "/api/v1/users",
                Some(json!({ "username": "ann", "password": "password", "display_name": "Ann" })),
                StatusCode::CREATED,
            )
            .await;
    }
    let mut server = TestServer::in_dir_with_auto_login(NOW, dir.path(), Some("ann")).await;
    let mut browser = Session::default();

    let check = browser
        .ok(
            &mut server,
            "GET",
            "/api/v1/session/auto",
            None,
            StatusCode::OK,
        )
        .await;
    assert_eq!(check["display_name"], "Ann");
    let (status, user) = auto_login(&mut server, &mut browser).await;
    assert_eq!(status, StatusCode::OK, "{user}");
    assert_eq!(user["is_admin"], false);
    let (status, _) = browser.get(&mut server, "/api/v1/users").await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    // the admin logs out of Ann and in as themselves
    browser
        .ok(
            &mut server,
            "DELETE",
            "/api/v1/session",
            None,
            StatusCode::NO_CONTENT,
        )
        .await;
    let (status, _) = browser
        .post(
            &mut server,
            "/api/v1/session",
            json!({ "username": ADMIN, "password": ADMIN_PASSWORD }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    browser
        .ok(&mut server, "GET", "/api/v1/users", None, StatusCode::OK)
        .await;
}

#[cot::test]
async fn a_deactivated_user_isnt_logged_in() {
    let dir = tempfile::tempdir().unwrap();
    let ann_id = {
        let mut server = TestServer::in_dir(NOW, dir.path()).await;
        let mut admin = server.admin().await;
        let ann = admin
            .ok(
                &mut server,
                "POST",
                "/api/v1/users",
                Some(json!({ "username": "ann", "password": "password" })),
                StatusCode::CREATED,
            )
            .await;
        ann["id"].as_i64().unwrap()
    };
    let mut server = TestServer::in_dir_with_auto_login(NOW, dir.path(), Some("ann")).await;
    let mut browser = Session::default();
    auto_login(&mut server, &mut browser).await;

    let mut admin = server.admin().await;
    admin
        .ok(
            &mut server,
            "PATCH",
            &format!("/api/v1/users/{ann_id}"),
            Some(json!({ "active": false })),
            StatusCode::OK,
        )
        .await;

    let (status, _) = browser.get(&mut server, "/api/v1/me").await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _) = browser.get(&mut server, "/api/v1/session/auto").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = auto_login(&mut server, &mut browser).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[cot::test]
async fn another_sites_page_cant_log_a_visitor_in() {
    let mut server = TestServer::with_auto_login(NOW, ADMIN).await;

    for (header, value) in [
        ("sec-fetch-site", "cross-site"),
        ("sec-fetch-site", "same-site"),
        ("origin", "https://evil.example"),
        ("origin", "null"),
    ] {
        let mut browser = Session::default()
            .with_header("host", "tasks.example.com")
            .with_header(header, value);
        let (status, body) = auto_login(&mut server, &mut browser).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{header}: {value}: {body}");
    }

    for (header, value) in [
        ("sec-fetch-site", "same-origin"),
        ("origin", "https://tasks.example.com"),
    ] {
        let mut browser = Session::default()
            .with_header("host", "tasks.example.com")
            .with_header(header, value);
        let (status, body) = auto_login(&mut server, &mut browser).await;
        assert_eq!(status, StatusCode::OK, "{header}: {value}: {body}");
    }
}

#[cot::test]
#[should_panic(expected = "EVENTUALLY_AUTO_LOGIN_USER")]
async fn an_unknown_user_stops_the_server_starting() {
    TestServer::with_auto_login(NOW, "nobody").await;
}
