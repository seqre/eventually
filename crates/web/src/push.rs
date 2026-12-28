//! Browser notifications (docs/STACK.md 2.8): the service worker that shows a pushed digest
//! (`sw.js`), the browser's permission to show notifications, and this browser's push
//! subscription. A user's notifications are pushed to each device they turned push on in.

use base64ct::{Base64UrlUnpadded, Encoding};
use eventually_api::{NewPushDevice, PushDevice, PushKeys, guess_device_name};
use js_sys::{Promise, Reflect, Uint8Array};
use leptos::prelude::window;
use leptos::task::spawn_local;
use serde::Deserialize;
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::JsFuture;
use web_sys::{
    Notification, NotificationPermission, PushSubscriptionOptionsInit, ServiceWorkerContainer,
    ServiceWorkerRegistration,
};

use crate::api::{self, ApiError};
use crate::install;

/// Where push stands for the user in this browser.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum PushState {
    /// The browser can't push, or the page isn't served securely.
    Unsupported,
    /// Safari on an iPhone or iPad, which pushes only to the app installed on the Home Screen.
    NeedsInstall,
    /// The browser blocks notifications from the app.
    Blocked,
    /// Push is off: no device gets the digests.
    Off,
    /// The digests are pushed to this browser.
    On,
    /// The digests are pushed to other devices, not this browser.
    Elsewhere,
}

/// Where push stands, with the user's devices and which of them is this browser.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Overview {
    pub(crate) state: PushState,
    /// Oldest first.
    pub(crate) devices: Vec<PushDevice>,
    /// The device that's this browser, if push is on in it.
    pub(crate) here: Option<i64>,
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
        spawn_local(claim_this_page());
    }
}

/// Asks the worker to take this page on when it isn't the page's yet. A worker that activates
/// while the page is still loading, as on a first visit sent on to the login page, misses it, and
/// the page would miss what the worker tells the app until it's loaded again.
async fn claim_this_page() {
    let Some(active) = registration()
        .await
        .and_then(|registration| registration.active())
    else {
        return;
    };
    if workers().is_some_and(|workers| workers.controller().is_none()) {
        let _ = active.post_message(&"claim".into());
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

/// A browser subscription's `toJSON()`.
#[derive(Deserialize)]
struct BrowserSubscription {
    endpoint: String,
    keys: PushKeys,
}

/// A browser subscription as the API takes it, with the keys unpadded, for a device called
/// `name`.
fn as_api(subscription: &web_sys::PushSubscription, name: String) -> Option<NewPushDevice> {
    let json = js_sys::JSON::stringify(&subscription.to_json().ok()?.into()).ok()?;
    let BrowserSubscription { endpoint, mut keys } =
        serde_json::from_str(&json.as_string()?).ok()?;
    for key in [&mut keys.p256dh, &mut keys.auth] {
        *key = key.trim_end_matches('=').to_owned();
    }
    Some(NewPushDevice {
        endpoint,
        keys,
        name,
    })
}

/// What to call this browser's device, `fallback` when the browser can't be told.
fn device_name(fallback: &str) -> String {
    let user_agent = window().navigator().user_agent().unwrap_or_default();
    guess_device_name(&user_agent).unwrap_or_else(|| fallback.to_owned())
}

/// Where push stands: whether the browser allows it, and whether the server pushes to this
/// browser, only to other devices or nowhere.
pub(crate) async fn state() -> Result<PushState, ApiError> {
    overview().await.map(|overview| overview.state)
}

/// Where push stands, with the user's devices, which can be renamed and removed from any browser.
pub(crate) async fn overview() -> Result<Overview, ApiError> {
    let devices = api::push_devices().await?;
    let here = match local_subscription().await {
        Some(here) => {
            let here = here.endpoint();
            devices
                .iter()
                .find(|device| device.endpoint == here)
                .map(|device| device.id)
        }
        None => None,
    };
    let state = if !supported() {
        if install::apple_mobile() && !install::standalone() {
            PushState::NeedsInstall
        } else {
            PushState::Unsupported
        }
    } else if Notification::permission() == NotificationPermission::Denied {
        PushState::Blocked
    } else if here.is_some() {
        PushState::On
    } else if devices.is_empty() {
        PushState::Off
    } else {
        PushState::Elsewhere
    };
    Ok(Overview {
        state,
        devices,
        here,
    })
}

async fn wait(promise: Result<Promise, JsValue>) -> Result<JsValue, PushFailure> {
    JsFuture::from(promise.map_err(|_| PushFailure::Browser)?)
        .await
        .map_err(|_| PushFailure::Browser)
}

/// Asks for permission to show notifications if the browser hasn't been asked yet, subscribes
/// this browser to push and has the server push the digests here too, to a device named after the
/// browser, or `fallback` when it can't be told.
pub(crate) async fn turn_on(fallback: &str) -> Result<(), PushFailure> {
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
    let device = as_api(&subscription, device_name(fallback)).ok_or(PushFailure::Browser)?;
    api::register_push_device(&device)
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

/// Stops pushing the digests to this browser, and unsubscribes it.
pub(crate) async fn turn_off() -> Result<(), ApiError> {
    if let Some(id) = overview().await?.here {
        api::delete_push_device(id).await?;
    }
    if let Some(here) = local_subscription().await
        && let Ok(promise) = here.unsubscribe()
    {
        // the server pushes here no more, which is what counts
        let _ = JsFuture::from(promise).await;
    }
    Ok(())
}
