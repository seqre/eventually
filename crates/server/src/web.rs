//! Serves the web app built by Trunk into `static/web` (docs/STACK.md 3.2).

use cot::html::Html;
use cot::response::{IntoResponse, Response};
use cot::router::{Route, Router};
use cot::static_files::StaticFile;
use cot::{App, StatusCode, static_files};

const INDEX_HTML: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/static/web/index.html"
));

pub(crate) struct WebApp;

impl App for WebApp {
    fn name(&self) -> &'static str {
        "eventually_web"
    }

    fn router(&self) -> Router {
        Router::with_urls([
            // Files that exist are answered by the static files middleware before routing; anything
            // else under /static/ is a missing file, not a page of the app.
            Route::with_handler("/static/{*path}", missing_static_file),
            Route::with_handler("/", index),
            // Client-side routes: reloading any of them returns the app.
            Route::with_handler("/{*path}", index),
        ])
    }

    fn static_files(&self) -> Vec<StaticFile> {
        static_files!("web")
    }
}

async fn index() -> cot::Result<Response> {
    Html::new(INDEX_HTML)
        .with_header(cot::http::header::CACHE_CONTROL, "no-cache")
        .into_response()
}

async fn missing_static_file() -> cot::Result<Response> {
    Err(cot::Error::with_status(
        MissingStaticFile,
        StatusCode::NOT_FOUND,
    ))
}

#[derive(Debug, thiserror::Error)]
#[error("static file not found")]
struct MissingStaticFile;
