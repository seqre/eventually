//! Helpers for API tests: a client that keeps its session cookie or sends an API token, like a
//! browser or a script would.

#![allow(dead_code, reason = "each test binary uses a different part")]

use std::sync::Arc;

use cot::test::Client;
use cot::{Body, StatusCode};
use eventually::EventuallyProject;
use eventually::config::AdminAccount;
use eventually_core::FakeClock;
use serde_json::{Value, json};

pub(crate) const ADMIN: &str = "admin";
pub(crate) const ADMIN_PASSWORD: &str = "admin password";

fn project(clock: &FakeClock) -> EventuallyProject {
    EventuallyProject::new(Arc::new(clock.clone())).with_admin(Some(AdminAccount {
        username: ADMIN.to_owned(),
        password: ADMIN_PASSWORD.to_owned(),
    }))
}

/// A test server with an admin account, and a fake clock at `now`.
pub(crate) struct TestServer {
    pub(crate) client: Client,
    pub(crate) clock: FakeClock,
}

impl TestServer {
    /// A server with an in-memory database.
    pub(crate) async fn new(now: &str) -> Self {
        let clock = FakeClock::new(now.parse().unwrap());
        Self::with_project(clock.clone(), project(&clock)).await
    }

    /// A server with the database in a file in `dir`, so it can be started again on the same
    /// database, and backups are written next to it.
    pub(crate) async fn in_dir(now: &str, dir: &std::path::Path) -> Self {
        let clock = FakeClock::new(now.parse().unwrap());
        let url = format!(
            "sqlite://{}?mode=rwc",
            dir.join("eventually.sqlite3").display()
        );
        Self::with_project(clock.clone(), project(&clock).with_database_url(url)).await
    }

    async fn with_project(clock: FakeClock, project: EventuallyProject) -> Self {
        Self {
            client: Client::new(project).await,
            clock,
        }
    }

    /// Logs in and returns the session.
    pub(crate) async fn login(&mut self, username: &str, password: &str) -> Session {
        let mut session = Session::default();
        let (status, body) = session
            .post(
                self,
                "/api/v1/session",
                json!({ "username": username, "password": password }),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{body}");
        session
    }

    pub(crate) async fn admin(&mut self) -> Session {
        self.login(ADMIN, ADMIN_PASSWORD).await
    }

    /// Has the admin create a user, logs in as them and returns the session.
    pub(crate) async fn user(&mut self, username: &str) -> Session {
        let mut admin = self.admin().await;
        let (status, body) = admin
            .post(
                self,
                "/api/v1/users",
                json!({ "username": username, "password": "password", "time_zone": "Europe/Warsaw" }),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
        self.login(username, "password").await
    }
}

/// What a client sends to authenticate: the session cookie, or an API token.
#[derive(Debug, Clone, Default)]
pub(crate) struct Session {
    cookie: Option<String>,
    token: Option<String>,
}

impl Session {
    /// Authenticates with the API token alone.
    pub(crate) fn with_token(token: &str) -> Self {
        Self {
            cookie: None,
            token: Some(token.to_owned()),
        }
    }

    pub(crate) async fn request(
        &mut self,
        server: &mut TestServer,
        method: &str,
        path: &str,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        let body = body.map(|body| ("application/json", body.to_string()));
        self.send(server, method, path, body).await
    }

    /// Sends a request with a body of the given content type.
    pub(crate) async fn send(
        &mut self,
        server: &mut TestServer,
        method: &str,
        path: &str,
        body: Option<(&str, String)>,
    ) -> (StatusCode, Value) {
        let mut request = cot::http::Request::builder().method(method).uri(path);
        if let Some(cookie) = &self.cookie {
            request = request.header("cookie", cookie);
        }
        if let Some(token) = &self.token {
            request = request.header("authorization", format!("Bearer {token}"));
        }
        let request = match body {
            Some((content_type, body)) => request
                .header("content-type", content_type)
                .body(Body::fixed(body)),
            None => request.body(Body::empty()),
        }
        .unwrap();

        let response = server.client.request(request).await.unwrap();
        let status = response.status();
        if let Some(set_cookie) = response.headers().get("set-cookie") {
            let cookie = set_cookie.to_str().unwrap().split(';').next().unwrap();
            self.cookie = Some(cookie.to_owned());
        }
        let bytes = response.into_body().into_bytes().await.unwrap();
        let body = if bytes.is_empty() {
            Value::Null
        } else {
            serde_json::from_slice(&bytes)
                .unwrap_or_else(|_| Value::String(String::from_utf8_lossy(&bytes).into_owned()))
        };
        (status, body)
    }

    pub(crate) async fn get(&mut self, server: &mut TestServer, path: &str) -> (StatusCode, Value) {
        self.request(server, "GET", path, None).await
    }

    pub(crate) async fn post(
        &mut self,
        server: &mut TestServer,
        path: &str,
        body: Value,
    ) -> (StatusCode, Value) {
        self.request(server, "POST", path, Some(body)).await
    }

    pub(crate) async fn patch(
        &mut self,
        server: &mut TestServer,
        path: &str,
        body: Value,
    ) -> (StatusCode, Value) {
        self.request(server, "PATCH", path, Some(body)).await
    }

    pub(crate) async fn delete(
        &mut self,
        server: &mut TestServer,
        path: &str,
    ) -> (StatusCode, Value) {
        self.request(server, "DELETE", path, None).await
    }

    /// Sends a request that should succeed with `expected` and returns the body.
    pub(crate) async fn ok(
        &mut self,
        server: &mut TestServer,
        method: &str,
        path: &str,
        body: Option<Value>,
        expected: StatusCode,
    ) -> Value {
        let (status, body) = self.request(server, method, path, body).await;
        assert_eq!(status, expected, "{method} {path}: {body}");
        body
    }
}
