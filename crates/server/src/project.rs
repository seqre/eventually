use std::sync::Arc;

use cot::auth::AuthBackend;
use cot::auth::db::DatabaseUserApp;
use cot::cli::CliMetadata;
use cot::config::ProjectConfig;
use cot::error::handler::{DynErrorPageHandler, RequestError};
use cot::middleware::{AuthMiddleware, SessionMiddleware};
use cot::openapi::swagger_ui::SwaggerUi;
use cot::project::{
    AppState, AuthBackendContext, MiddlewareContext, RegisterAppsContext, RegisterStateContext,
    RootHandler, RootHandlerBuilder, TaskBackendContext,
};
use cot::response::{IntoResponse, Response};
use cot::session::db::SessionApp;
use cot::static_files::StaticFilesMiddleware;
use cot::tasks::TaskBackend;
use cot::tasks::db::{DatabaseTaskBackend, TaskQueueApp};
use cot::{AppBuilder, Project};
use eventually_api::Problem;
use eventually_core::Clock;
use tower_http::compression::CompressionLayer;
use tower_http::compression::predicate::{DefaultPredicate, NotForContentType, Predicate};

use crate::accounts::{self, AutoLogin};
use crate::api::ApiApp;
use crate::app::EventuallyApp;
use crate::backup::BackupApp;
use crate::config::{self, AdminAccount};
use crate::notifications::NotificationsApp;
use crate::web::WebApp;
use crate::webhooks::WebhooksApp;

/// The eventually Cot project.
#[derive(Debug)]
pub struct EventuallyProject {
    clock: Arc<dyn Clock>,
    database_url: Option<String>,
    admin: Option<AdminAccount>,
    auto_login: Option<String>,
}

impl EventuallyProject {
    /// Creates the project with the clock all date logic and background jobs read from.
    #[must_use]
    pub fn new(clock: Arc<dyn Clock>) -> Self {
        Self {
            clock,
            database_url: None,
            admin: None,
            auto_login: None,
        }
    }

    /// Uses the database at `url` instead of the one from the config.
    #[must_use]
    pub fn with_database_url(mut self, url: impl Into<String>) -> Self {
        self.database_url = Some(url.into());
        self
    }

    /// Creates `admin` as the admin account on startup, unless there is an admin already (S2).
    #[must_use]
    pub fn with_admin(mut self, admin: Option<AdminAccount>) -> Self {
        self.admin = admin;
        self
    }

    /// Logs browsers in as the user with this username without the login screen (S9). The user
    /// must exist when the server starts.
    #[must_use]
    pub fn with_auto_login(mut self, username: Option<String>) -> Self {
        self.auto_login = username;
        self
    }
}

impl Project for EventuallyProject {
    fn cli_metadata(&self) -> CliMetadata {
        cot::cli::metadata!()
    }

    fn config(&self, config_name: &str) -> cot::Result<ProjectConfig> {
        let mut config = config::load(config_name)?;
        if let Some(url) = &self.database_url {
            config.database.url = Some(url.as_str().into());
        }
        Ok(config)
    }

    fn register_apps(&self, apps: &mut AppBuilder, _context: &RegisterAppsContext) {
        apps.register(DatabaseUserApp::new());
        apps.register(SessionApp::new());
        apps.register(TaskQueueApp::new());
        apps.register(BackupApp);
        apps.register(EventuallyApp {
            admin: self.admin.clone(),
            auto_login: self.auto_login.clone(),
        });
        apps.register(NotificationsApp {
            clock: Arc::clone(&self.clock),
            contact: config::push_contact(),
        });
        apps.register(WebhooksApp);
        apps.register_with_views(ApiApp, "/api");
        apps.register_with_views(SwaggerUi::with_api_at("/api/openapi.json"), "/api/docs");
        apps.register_with_views(WebApp, "");
    }

    fn auth_backend(&self, context: &AuthBackendContext) -> Arc<dyn AuthBackend> {
        Arc::new(accounts::ActiveUsers::new(context.database().clone()))
    }

    fn register_state(&self, state: &mut AppState, _context: &RegisterStateContext) {
        state.insert(Arc::clone(&self.clock));
        state.insert(AutoLogin(self.auto_login.clone()));
    }

    fn task_backend(&self, context: &TaskBackendContext) -> Arc<dyn TaskBackend> {
        // queued jobs are queued in the transaction of the change that causes them (2.4)
        Arc::new(DatabaseTaskBackend::new(context.database().clone()))
    }

    fn clock(&self) -> Arc<dyn cot::tasks::Clock> {
        Arc::new(CotClock(Arc::clone(&self.clock)))
    }

    fn middlewares(&self, handler: RootHandlerBuilder, context: &MiddlewareContext) -> RootHandler {
        handler
            .middleware(StaticFilesMiddleware::from_context(context))
            .middleware(AuthMiddleware::new())
            .middleware(SessionMiddleware::from_context(context))
            // registered last, so it wraps the rest: the app's own files are compressed too, and
            // a phone's first visit doesn't fetch the wasm at its full size
            .middleware(compression())
            .build()
    }

    fn error_handler(&self) -> DynErrorPageHandler {
        DynErrorPageHandler::new(problem_details)
    }
}

/// Compresses responses with Brotli or gzip, whichever the browser takes, except what's already
/// compressed: images (by the default rules) and fonts, which WOFF2 compresses itself.
fn compression() -> CompressionLayer<impl Predicate> {
    CompressionLayer::new()
        .compress_when(DefaultPredicate::new().and(NotForContentType::const_new("font/")))
}

/// Gives Cot, which checks when background jobs are due, the same clock as the rest of eventually.
struct CotClock(Arc<dyn Clock>);

impl cot::tasks::Clock for CotClock {
    fn now(&self) -> jiff::Timestamp {
        self.0.now()
    }
}

/// Answers errors as problem details (RFC 9457, docs/STACK.md 2.7). Server errors don't say what
/// went wrong; that goes to the log.
async fn problem_details(error: RequestError) -> cot::Result<Response> {
    let status = error.status_code();
    let problem = Problem {
        kind: "about:blank".to_owned(),
        title: status.canonical_reason().unwrap_or("Error").to_owned(),
        status: status.as_u16(),
        detail: (!status.is_server_error()).then(|| error.to_string()),
    };
    let body = serde_json::to_string(&problem).map_err(cot::Error::internal)?;

    let mut response = body.with_status(status).into_response()?;
    response.headers_mut().insert(
        cot::http::header::CONTENT_TYPE,
        cot::http::HeaderValue::from_static("application/problem+json"),
    );
    Ok(response)
}
