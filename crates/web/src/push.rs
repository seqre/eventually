//! Browser notifications (docs/STACK.md 2.8): the service worker that shows a pushed digest
//! (`sw.js`), the browser's permission to show notifications, and this browser's push
//! subscription. A user's digests are pushed to one browser at a time: the one they last turned
//! push on in.

use base64ct::{Base64UrlUnpadded, Encoding};
use eventually_api::PushSubscription;
use js_sys::{Promise, Reflect, Uint8Array};
use leptos::prelude::window;
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::JsFuture;
use web_sys::{
    Notification, NotificationPermission, PushSubscriptionOptionsInit, ServiceWorkerContainer,
    ServiceWorkerRegistration,
};

use crate::api::{self, ApiError};

/// Where push stands for the user in this browser.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum PushState {
    /// The browser can't push, or the page isn't served securely.
    Unsupported,
    /// The browser blocks notifications from the app.
    Blocked,
    /// Push is off: no browser gets the digests.
    Off,
    /// The digests are pushed to this browser.
    On,
    /// The digests are pushed to another browser.
    Elsewhere,
}

/// Why push couldn't be turned on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum PushFailure {
    /// The browser blocks notifications, or the user just said no.
    Blocked,
    /// The browser or its push service refused to subscribe.
    Browser,
    /// The server refused.
    Api(ApiError),
}

/// Whether this browser can get pushed digests.
pub(crate) fn supported() -> bool {
    let window = window();
    window.is_secure_context()
        && Reflect::has(&window.navigator(), &"serviceWorker".into()).unwrap_or(false)
        && Reflect::has(&window, &"PushManager".into()).unwrap_or(false)
        && Reflect::has(&window, &"Notification".into()).unwrap_or(false)
}

fn workers() -> Option<ServiceWorkerContainer> {
    supported().then(|| window().navigator().service_worker())
}

/// Registers the service worker, which shows pushed digests, once the app starts.
pub(crate) fn register() {
    if let Some(workers) = workers() {
        // a worker that can't be registered only means no notifications
        let _ = workers.register("/sw.js");
    }
}

/// The service worker container, for listening to the worker's messages.
pub(crate) fn container() -> Option<ServiceWorkerContainer> {
    workers()
}

async fn registration() -> Option<ServiceWorkerRegistration> {
    let ready = workers()?.ready().ok()?;
    JsFuture::from(ready).await.ok()?.dyn_into().ok()
}

/// This browser's push subscription, if it has one.
async fn local_subscription() -> Option<web_sys::PushSubscription> {
    let promise = registration()
        .await?
        .push_manager()
        .ok()?
        .get_subscription()
        .ok()?;
    JsFuture::from(promise).await.ok()?.dyn_into().ok()
}

/// A browser subscription as the API takes it: its `toJSON()`, with the keys unpadded.
fn as_api(subscription: &web_sys::PushSubscription) -> Option<PushSubscription> {
    let json = js_sys::JSON::stringify(&subscription.to_json().ok()?.into()).ok()?;
    let mut subscription: PushSubscription = serde_json::from_str(&json.as_string()?).ok()?;
    for key in [&mut subscription.keys.p256dh, &mut subscription.keys.auth] {
        *key = key.trim_end_matches('=').to_owned();
    }
    Some(subscription)
}

/// Where push stands: whether the browser allows it, and whether the server pushes to this
/// browser, another one or none.
pub(crate) async fn state() -> Result<PushState, ApiError> {
    if !supported() {
        return Ok(PushState::Unsupported);
    }
    if Notification::permission() == NotificationPermission::Denied {
        return Ok(PushState::Blocked);
    }
    let Some(server) = api::push_subscription().await? else {
        return Ok(PushState::Off);
    };
    let here = local_subscription().await;
    Ok(match here {
        Some(here) if here.endpoint() == server.endpoint => PushState::On,
        _ => PushState::Elsewhere,
    })
}

async fn wait(promise: Result<Promise, JsValue>) -> Result<JsValue, PushFailure> {
    JsFuture::from(promise.map_err(|_| PushFailure::Browser)?)
        .await
        .map_err(|_| PushFailure::Browser)
}

/// Asks for permission to show notifications if the browser hasn't been asked yet, subscribes
/// this browser to push and has the server push the digests here, instead of anywhere else.
pub(crate) async fn turn_on() -> Result<(), PushFailure> {
    if !supported() {
        return Err(PushFailure::Browser);
    }
    if Notification::permission() != NotificationPermission::Granted {
        let answer = wait(Notification::request_permission()).await?;
        if answer.as_string().as_deref() != Some("granted") {
            return Err(PushFailure::Blocked);
        }
    }
    let key = api::push_key().await.map_err(PushFailure::Api)?;
    let key = Base64UrlUnpadded::decode_vec(&key.public_key).map_err(|_| PushFailure::Browser)?;
    let manager = registration()
        .await
        .ok_or(PushFailure::Browser)?
        .push_manager()
        .map_err(|_| PushFailure::Browser)?;

    // a subscription made with another server key can't be used; start over
    if let Some(old) = local_subscription().await
        && !same_key(&old, &key)
    {
        wait(old.unsubscribe()).await?;
    }
    let options = PushSubscriptionOptionsInit::new();
    options.set_user_visible_only(true);
    options.set_application_server_key_opt_u8_array(Some(&Uint8Array::from(key.as_slice())));
    let subscription: web_sys::PushSubscription = wait(manager.subscribe_with_options(&options))
        .await?
        .dyn_into()
        .map_err(|_| PushFailure::Browser)?;
    let subscription = as_api(&subscription).ok_or(PushFailure::Browser)?;
    api::set_push_subscription(&subscription)
        .await
        .map_err(PushFailure::Api)?;
    Ok(())
}

/// Whether `subscription` was made with the server key `key`.
fn same_key(subscription: &web_sys::PushSubscription, key: &[u8]) -> bool {
    subscription
        .options()
        .application_server_key()
        .ok()
        .flatten()
        .is_some_and(|old| Uint8Array::new(&old).to_vec() == key)
}

/// Stops pushing the digests, and unsubscribes this browser.
pub(crate) async fn turn_off() -> Result<(), ApiError> {
    api::delete_push_subscription().await?;
    if let Some(here) = local_subscription().await
        && let Ok(promise) = here.unsubscribe()
    {
        // the server pushes nowhere any more, which is what counts
        let _ = JsFuture::from(promise).await;
    }
    Ok(())
}
