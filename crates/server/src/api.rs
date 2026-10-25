//! The public API under `/api` (A2). Request and response types come from `eventually-api`.

use std::sync::Arc;

use cot::json::Json;
use cot::request::extractors::{State, UrlQuery};
use cot::request::{Request, RequestExt};
use cot::response::{IntoResponse, Response};
use cot::router::method::openapi::api_get;
use cot::router::{Route, Router};
use cot::{App, StatusCode};
use eventually_api::{HealthResponse, HelloQuery, HelloResponse};
use eventually_core::{Clock, today};
use jiff::tz::TimeZone;

pub(crate) struct ApiApp;

impl App for ApiApp {
    fn name(&self) -> &'static str {
        "eventually_api"
    }

    fn router(&self) -> Router {
        Router::with_urls([
            Route::with_api_handler("/v1/health", api_get(health)),
            Route::with_api_handler("/v1/hello", api_get(hello)),
            Route::with_handler("/openapi.json", openapi),
        ])
    }
}

async fn health() -> Json<HealthResponse> {
    Json(HealthResponse {
        status: "ok".to_owned(),
    })
}

async fn hello(
    State(clock): State<Arc<dyn Clock>>,
    UrlQuery(query): UrlQuery<HelloQuery>,
) -> cot::Result<Json<HelloResponse>> {
    let tz = TimeZone::get(&query.tz).map_err(|_| UnknownTimeZone(query.tz.clone()))?;

    Ok(Json(HelloResponse {
        message: "Hello from eventually".to_owned(),
        today: today(clock.as_ref(), &tz),
    }))
}

/// The OpenAPI spec of every API route, generated from the handlers.
async fn openapi(request: Request) -> cot::Result<Response> {
    let mut spec = request.router().as_api();
    "eventually".clone_into(&mut spec.info.title);
    env!("CARGO_PKG_VERSION").clone_into(&mut spec.info.version);
    Json(spec).into_response()
}

#[derive(Debug, thiserror::Error)]
#[error("unknown time zone `{0}`")]
struct UnknownTimeZone(String);

impl From<UnknownTimeZone> for cot::Error {
    fn from(error: UnknownTimeZone) -> Self {
        cot::Error::with_status(error, StatusCode::BAD_REQUEST)
    }
}
