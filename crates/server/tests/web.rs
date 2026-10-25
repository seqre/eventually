//! The Leptos app is served from the binary, reloading on a client-side route returns the app, and
//! `/api` routes still reach their handlers (docs/STACK.md 3.2).

use std::sync::Arc;

use cot::StatusCode;
use cot::response::Response;
use cot::test::Client;
use eventually::EventuallyProject;
use eventually_core::SystemClock;

async fn client() -> Client {
    Client::new(EventuallyProject::new(Arc::new(SystemClock))).await
}

fn header<'a>(response: &'a Response, name: &str) -> &'a str {
    response
        .headers()
        .get(name)
        .unwrap_or_else(|| panic!("missing `{name}` header"))
        .to_str()
        .unwrap()
}

async fn body(response: Response) -> String {
    String::from_utf8(response.into_body().into_bytes().await.unwrap().to_vec()).unwrap()
}

/// The first URL in `html` that starts with `/static/web/` and ends with `suffix`.
///
/// Release builds minify `index.html`, so URLs may be unquoted or in backticks.
fn asset_url<'a>(html: &'a str, suffix: &str) -> &'a str {
    html.match_indices("/static/web/")
        .map(|(start, _)| {
            let rest = &html[start..];
            let end = rest.find(['"', '\'', '`', ' ', '>']).unwrap_or(rest.len());
            &rest[..end]
        })
        .find(|url| url.ends_with(suffix))
        .unwrap_or_else(|| panic!("no `{suffix}` asset in index.html:\n{html}"))
}

#[cot::test]
async fn index_is_served_at_the_root_and_client_routes() {
    let mut client = client().await;

    let response = client.get("/").await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert!(header(&response, "content-type").starts_with("text/html"));
    assert_eq!(header(&response, "cache-control"), "no-cache");
    let index = body(response).await;
    assert!(index.contains("/static/web/"), "{index}");

    for path in ["/next-up", "/categories/12/tasks"] {
        let response = client.get(path).await.unwrap();
        assert_eq!(response.status(), StatusCode::OK, "{path}");
        assert_eq!(body(response).await, index, "{path}");
    }
}

#[cot::test]
async fn app_assets_are_embedded() {
    let mut client = client().await;
    let index = body(client.get("/").await.unwrap()).await;

    for (suffix, content_type) in [
        (".js", "text/javascript"),
        (".wasm", "application/wasm"),
        (".css", "text/css"),
    ] {
        let url = asset_url(&index, suffix);
        let response = client.get(url).await.unwrap();
        assert_eq!(response.status(), StatusCode::OK, "{url}");
        assert_eq!(header(&response, "content-type"), content_type, "{url}");
    }

    let response = client
        .get("/static/web/fonts/encode-sans-latin.woff2")
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(header(&response, "content-type"), "font/woff2");
}

#[cot::test]
async fn api_routes_are_not_taken_by_the_app() {
    let mut client = client().await;
    let index = body(client.get("/").await.unwrap()).await;

    let response = client.get("/api/v1/health").await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(body(response).await, r#"{"status":"ok"}"#);

    for path in [
        "/api/v1/nope",
        "/api/nope",
        "/static/web/nope.js",
        "/static/nope.css",
    ] {
        let response = client.get(path).await.unwrap();
        assert_eq!(response.status(), StatusCode::NOT_FOUND, "{path}");
        assert_ne!(body(response).await, index, "{path}");
    }
}
