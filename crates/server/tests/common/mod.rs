//! Helpers for API tests: a client that keeps its cookies or sends an API token, like a browser or
//! a script would.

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
        Self::in_dir_with_auto_login(now, dir, None).await
    }

    /// A server like [`Self::in_dir`] that logs browsers in as `auto_login` (S9).
    pub(crate) async fn in_dir_with_auto_login(
        now: &str,
        dir: &std::path::Path,
        auto_login: Option<&str>,
    ) -> Self {
        let clock = FakeClock::new(now.parse().unwrap());
        let url = format!(
            "sqlite://{}?mode=rwc",
            dir.join("eventually.sqlite3").display()
        );
        let project = project(&clock)
            .with_database_url(url)
            .with_auto_login(auto_login.map(str::to_owned));
        Self::with_project(clock.clone(), project).await
    }

    /// A server with an in-memory database that logs browsers in as `auto_login` (S9).
    pub(crate) async fn with_auto_login(now: &str, auto_login: &str) -> Self {
        let clock = FakeClock::new(now.parse().unwrap());
        let project = project(&clock).with_auto_login(Some(auto_login.to_owned()));
        Self::with_project(clock.clone(), project).await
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

/// What a client sends to authenticate: its cookies, such as the session's, or an API token.
#[derive(Debug, Clone, Default)]
pub(crate) struct Session {
    /// The cookies the server set, by name.
    cookies: Vec<(String, String)>,
    token: Option<String>,
    /// More headers to send with every request.
    headers: Vec<(String, String)>,
}

impl Session {
    /// Authenticates with the API token alone.
    pub(crate) fn with_token(token: &str) -> Self {
        Self {
            token: Some(token.to_owned()),
            ..Self::default()
        }
    }

    /// Sends this header with every request, as a browser sends `Origin`.
    pub(crate) fn with_header(mut self, name: &str, value: &str) -> Self {
        self.headers.push((name.to_owned(), value.to_owned()));
        self
    }

    /// The value of the cookie the server set with this name.
    pub(crate) fn cookie(&self, name: &str) -> Option<&str> {
        self.cookies
            .iter()
            .find(|(cookie, _)| cookie == name)
            .map(|(_, value)| value.as_str())
    }

    /// Keeps a cookie from a `Set-Cookie` header, or forgets it when the header clears it.
    fn keep_cookie(&mut self, set_cookie: &str) {
        let mut parts = set_cookie.split(';');
        let Some((name, value)) = parts.next().and_then(|pair| pair.trim().split_once('=')) else {
            return;
        };
        self.cookies.retain(|(cookie, _)| cookie != name);
        let cleared = parts.any(|part| part.trim().eq_ignore_ascii_case("max-age=0"));
        if !cleared {
            self.cookies.push((name.to_owned(), value.to_owned()));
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
        if !self.cookies.is_empty() {
            let cookies: Vec<_> = self
                .cookies
                .iter()
                .map(|(name, value)| format!("{name}={value}"))
                .collect();
            request = request.header("cookie", cookies.join("; "));
        }
        for (name, value) in &self.headers {
            request = request.header(name, value);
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
        for set_cookie in response.headers().get_all("set-cookie") {
            self.keep_cookie(set_cookie.to_str().unwrap());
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
