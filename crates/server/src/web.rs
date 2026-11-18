//! Serves the web app built by Trunk into `static/web` (docs/STACK.md 3.2).

use std::sync::LazyLock;

use cot::html::Html;
use cot::http::header;
use cot::request::Request;
use cot::response::{IntoResponse, Response};
use cot::router::{Route, Router};
use cot::static_files::StaticFile;
use cot::{App, StatusCode, static_files};

const INDEX_HTML: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/static/web/index.html"
));

/// A weak entity tag of the page, which carries its styles: a browser that has this one is
/// answered `304 Not Modified` instead of being sent it again. Weak, since the response is
/// compressed on the way out.
static INDEX_ETAG: LazyLock<String> = LazyLock::new(|| {
    let hash = blake3::hash(INDEX_HTML.as_bytes()).to_hex();
    format!("W/\"{}\"", &hash[..32])
});

/// The service worker, which shows pushed digests. Served at the root, since a worker only
/// controls the pages under its own path.
const SERVICE_WORKER: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/static/web/sw.js"));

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
            Route::with_handler("/sw.js", service_worker),
            // Client-side routes: reloading any of them returns the app.
            Route::with_handler("/{*path}", index),
        ])
    }

    fn static_files(&self) -> Vec<StaticFile> {
        static_files!("web")
    }
}

async fn index(request: Request) -> cot::Result<Response> {
    if has_index(&request) {
        return ()
            .with_status(StatusCode::NOT_MODIFIED)
            .with_header(header::CACHE_CONTROL, "no-cache")
            .with_header(header::ETAG, INDEX_ETAG.as_str())
            .into_response();
    }
    Html::new(INDEX_HTML)
        .with_header(header::CACHE_CONTROL, "no-cache")
        .with_header(header::ETAG, INDEX_ETAG.as_str())
        .into_response()
}

/// Whether the browser already has this page: its `If-None-Match` names the page's entity tag,
/// compared weakly as RFC 9110 has it, or is `*`.
fn has_index(request: &Request) -> bool {
    let opaque = |tag: &str| tag.trim().trim_start_matches("W/").to_owned();
    let ours = opaque(&INDEX_ETAG);
    request
        .headers()
        .get_all(header::IF_NONE_MATCH)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(','))
        .any(|tag| tag.trim() == "*" || opaque(tag) == ours)
}

async fn service_worker() -> cot::Result<Response> {
    SERVICE_WORKER
        .with_content_type("text/javascript; charset=utf-8")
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
