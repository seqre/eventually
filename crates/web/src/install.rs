//! Installing the app (A4): whether it runs installed, and the browser's offer to install it. A
//! browser that can install it says so once per page load with `beforeinstallprompt`, which is
//! kept until the user asks for it; Safari on an iPhone never does, and is installed by hand.

use std::cell::RefCell;

use js_sys::{Function, Promise, Reflect};
use leptos::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;
use wasm_bindgen_futures::JsFuture;

/// How the app can be installed here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Install {
    /// It's running installed.
    Installed,
    /// The browser installed it a moment ago, from this page.
    JustInstalled,
    /// The browser offers to install it.
    Offered,
    /// Safari on an iPhone or iPad: installed by hand, from the Share menu.
    ByHand,
    /// Maybe from the browser's menu; some browsers can't install apps at all.
    FromMenu,
}

thread_local! {
    /// The browser's `beforeinstallprompt`, kept to show when the user asks.
    static OFFER: RefCell<Option<web_sys::Event>> = const { RefCell::new(None) };
    /// Changes whenever the offer comes or goes.
    static CHANGED: ArcRwSignal<u32> = ArcRwSignal::new(0);
    static JUST_INSTALLED: RefCell<bool> = const { RefCell::new(false) };
}

fn changed() {
    CHANGED.with(|changed| changed.update(|n| *n += 1));
}

/// Keeps the browser's offer to install the app, which comes as the app starts.
pub(crate) fn listen() {
    let offered = Closure::<dyn Fn(web_sys::Event)>::new(|event: web_sys::Event| {
        // the browser's own banner waits for the user to ask
        event.prevent_default();
        OFFER.with(|offer| *offer.borrow_mut() = Some(event));
        changed();
    });
    let installed = Closure::<dyn Fn(web_sys::Event)>::new(|_| {
        OFFER.with(|offer| *offer.borrow_mut() = None);
        JUST_INSTALLED.with(|just| *just.borrow_mut() = true);
        changed();
    });
    let window = window();
    let _ = window
        .add_event_listener_with_callback("beforeinstallprompt", offered.as_ref().unchecked_ref());
    let _ =
        window.add_event_listener_with_callback("appinstalled", installed.as_ref().unchecked_ref());
    offered.forget();
    installed.forget();
}

/// Whether the app runs installed, in a window of its own.
pub(crate) fn standalone() -> bool {
    let window = window();
    let display = window
        .match_media("(display-mode: standalone)")
        .ok()
        .flatten()
        .is_some_and(|query| query.matches());
    // Safari on an iPhone says so its own way
    display
        || Reflect::get(&window.navigator(), &"standalone".into())
            .ok()
            .and_then(|standalone| standalone.as_bool())
            .unwrap_or(false)
}

/// Whether this is an iPhone or an iPad, where apps are installed from Safari's Share menu.
pub(crate) fn apple_mobile() -> bool {
    let navigator = window().navigator();
    let agent = navigator.user_agent().unwrap_or_default();
    // an iPad asks for desktop pages, and says it's a Mac with a touch screen
    ["iPhone", "iPad", "iPod"]
        .iter()
        .any(|device| agent.contains(device))
        || (agent.contains("Macintosh") && navigator.max_touch_points() > 1)
}

/// Whether this looks like a phone: a touch screen and a narrow window.
pub(crate) fn phone() -> bool {
    window()
        .match_media("(pointer: coarse) and (max-width: 760px)")
        .ok()
        .flatten()
        .is_some_and(|query| query.matches())
}

/// How the app can be installed here, tracked so a view follows the browser's offer.
pub(crate) fn state() -> Install {
    CHANGED.with(|changed| changed.track());
    if JUST_INSTALLED.with(|just| *just.borrow()) {
        Install::JustInstalled
    } else if standalone() {
        Install::Installed
    } else if OFFER.with(|offer| offer.borrow().is_some()) {
        Install::Offered
    } else if apple_mobile() {
        Install::ByHand
    } else {
        Install::FromMenu
    }
}

/// Shows the browser's offer to install the app; `true` once the user accepts. The offer can only
/// be shown once, so it's gone either way.
pub(crate) async fn prompt() -> bool {
    let Some(offer) = OFFER.with(|offer| offer.borrow_mut().take()) else {
        return false;
    };
    changed();
    let call = |name: &str| -> Option<Promise> {
        let method: Function = Reflect::get(&offer, &name.into()).ok()?.dyn_into().ok()?;
        method.call0(&offer).ok()?.dyn_into().ok()
    };
    let Some(shown) = call("prompt") else {
        return false;
    };
    let Ok(choice) = JsFuture::from(shown).await else {
        return false;
    };
    // `prompt()` answers with the choice in newer browsers; `userChoice` has it in all of them
    let choice = match Reflect::get(&offer, &"userChoice".into()) {
        Ok(promise) if promise.is_instance_of::<Promise>() => {
            JsFuture::from(Promise::from(promise))
                .await
                .unwrap_or(choice)
        }
        _ => choice,
    };
    Reflect::get(&choice, &"outcome".into())
        .ok()
        .and_then(|outcome| outcome.as_string())
        .is_some_and(|outcome| outcome == "accepted")
}
