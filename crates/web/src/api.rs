//! Calls to the eventually API.

use eventually_api::{HelloQuery, HelloResponse};
use gloo_net::http::Request;
use wasm_bindgen::JsValue;

/// Fetches the greeting and today's date in the browser's time zone.
pub(crate) async fn hello() -> Result<HelloResponse, String> {
    let query = HelloQuery {
        tz: browser_time_zone(),
    };
    let response = Request::get("/api/v1/hello")
        .query([("tz", query.tz.as_str())])
        .send()
        .await
        .map_err(|error| error.to_string())?;
    if !response.ok() {
        return Err(format!("the server answered {}", response.status()));
    }
    response.json().await.map_err(|error| error.to_string())
}

/// The IANA time zone the browser is set to, such as `Europe/Warsaw`.
fn browser_time_zone() -> String {
    let options = js_sys::Intl::DateTimeFormat::new(&js_sys::Array::new(), &js_sys::Object::new())
        .resolved_options();
    js_sys::Reflect::get(&options, &JsValue::from_str("timeZone"))
        .ok()
        .and_then(|tz| tz.as_string())
        .unwrap_or_else(|| "UTC".to_owned())
}
