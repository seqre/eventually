//! The offer to get the digests as notifications on this device too (N2), in the feed and once
//! in the installed app.

use leptos::prelude::*;
use leptos::task::spawn_local;

use crate::api::ApiError;
use crate::components::{ErrorLine, Icon, IconName};
use crate::i18n::{t, t_string, use_i18n};
use crate::push::{self, PushFailure, PushState};

/// The browser storage keys that remember the offer was turned down: in the feed, and in the
/// installed app, which offers it once more on its first launch.
const FEED_KEY: &str = "eventually.push-offer";
const APP_KEY: &str = "eventually.app-push-offer";

pub(crate) fn dismissed(key: &str) -> bool {
    window()
        .local_storage()
        .ok()
        .flatten()
        .and_then(|storage| storage.get_item(key).ok().flatten())
        .is_some()
}

/// Remembers in this browser that an offer was turned down; without storage it comes back next
/// time, which is all that happens.
pub(crate) fn dismiss(key: &str) {
    if let Ok(Some(storage)) = window().local_storage() {
        let _ = storage.set_item(key, "dismissed");
    }
}

/// Where the offer to turn on browser notifications stands.
#[derive(Debug, Clone, PartialEq)]
enum Offer {
    Hidden,
    Asking,
    On,
    Blocked,
    Failed,
    Refused(ApiError),
}

/// The one offer to get the digests as notifications on this device too: while they don't come
/// here and the offer hasn't been turned down, in the feed or, `in_app`, once in the installed
/// app. Settings has the way to change it later. Styles: `style/components/notifications.css`.
#[component]
pub(crate) fn PushOffer(in_app: bool) -> impl IntoView {
    let i18n = use_i18n();
    let key = if in_app { APP_KEY } else { FEED_KEY };
    let offer = RwSignal::new(Offer::Hidden);
    if !dismissed(key) {
        spawn_local(async move {
            if matches!(
                push::state().await,
                Ok(PushState::Off | PushState::Elsewhere)
            ) {
                offer.set(Offer::Asking);
            }
        });
    }
    let turn_on = move |_| {
        let fallback = t_string!(i18n, push.fallback_name);
        spawn_local(async move {
            offer.set(match push::turn_on(fallback).await {
                Ok(()) => Offer::On,
                Err(PushFailure::Blocked) => Offer::Blocked,
                Err(PushFailure::Browser) => Offer::Failed,
                Err(PushFailure::Api(error)) => Offer::Refused(error),
            });
        });
    };
    let not_now = move |_| {
        dismiss(key);
        offer.set(Offer::Hidden);
    };

    move || {
        let line = match offer.get() {
            Offer::Hidden => return None,
            Offer::Asking => view! {
                <p>
                    {if in_app {
                        t!(i18n, install.push_offer).into_any()
                    } else {
                        t!(i18n, notifications.offer).into_any()
                    }}
                </p>
                <p class="form-actions">
                    <button type="button" class="action" on:click=turn_on>
                        <Icon name=IconName::Bell />
                        {t!(i18n, push.turn_on)}
                    </button>
                    <button type="button" class="action is-quiet" on:click=not_now>
                        {t!(i18n, notifications.not_now)}
                    </button>
                </p>
            }
            .into_any(),
            Offer::On => view! {
                <p role="status">{t!(i18n, notifications.offer_on, <b> = <b />, <a> = <a href="/settings#notifications" />)}</p>
            }
            .into_any(),
            Offer::Blocked => view! { <p role="status">{t!(i18n, push.blocked_now, <b> = <b />)}</p> }.into_any(),
            Offer::Failed => view! { <p role="status">{t!(i18n, push.failed, <b> = <b />)}</p> }.into_any(),
            Offer::Refused(error) => view! { <ErrorLine error=Signal::stored(Some(error)) /> }.into_any(),
        };
        Some(view! { <div class="push-offer">{line}</div> })
    }
}
