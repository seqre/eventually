use std::sync::Arc;

use cot::cli::CliMetadata;
use cot::config::ProjectConfig;
use cot::openapi::swagger_ui::SwaggerUi;
use cot::project::{
    AppState, MiddlewareContext, RegisterAppsContext, RegisterStateContext, RootHandler,
    RootHandlerBuilder,
};
use cot::static_files::StaticFilesMiddleware;
use cot::{AppBuilder, Project};
use eventually_core::Clock;

use crate::api::ApiApp;
use crate::config;
use crate::web::WebApp;

/// The eventually Cot project.
#[derive(Debug)]
pub struct EventuallyProject {
    clock: Arc<dyn Clock>,
}

impl EventuallyProject {
    /// Creates the project with the clock all date logic reads from.
    #[must_use]
    pub fn new(clock: Arc<dyn Clock>) -> Self {
        Self { clock }
    }
}

impl Project for EventuallyProject {
    fn cli_metadata(&self) -> CliMetadata {
        cot::cli::metadata!()
    }

    fn config(&self, config_name: &str) -> cot::Result<ProjectConfig> {
        config::load(config_name)
    }

    fn register_apps(&self, apps: &mut AppBuilder, _context: &RegisterAppsContext) {
        apps.register_with_views(ApiApp, "/api");
        apps.register_with_views(SwaggerUi::with_api_at("/api/openapi.json"), "/api/docs");
        apps.register_with_views(WebApp, "");
    }

    fn register_state(&self, state: &mut AppState, _context: &RegisterStateContext) {
        state.insert(Arc::clone(&self.clock));
    }

    fn middlewares(&self, handler: RootHandlerBuilder, context: &MiddlewareContext) -> RootHandler {
        handler
            .middleware(StaticFilesMiddleware::from_context(context))
            .build()
    }
}
