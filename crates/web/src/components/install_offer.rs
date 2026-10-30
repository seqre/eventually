//! Installing the app (A4): the section in Settings, and the nudge on a phone's Next up until it's
//! installed or turned down. The installed app offers notifications there instead, once. Styles:
//! `style/components/install.css`.

use leptos::prelude::*;
use leptos::task::spawn_local;

use crate::components::PushOffer;
use crate::components::push_offer::{dismiss, dismissed};
use crate::i18n::{t, use_i18n};
use crate::install::{self, Install};

/// The browser storage key that remembers the nudge was turned down.
const NUDGE_KEY: &str = "eventually.install-nudge";

/// Asks the browser to install the app.
fn install_now() {
    spawn_local(async {
        // the browser says when it's done, with `appinstalled`
        install::prompt().await;
    });
}

/// "The app" in Settings: the way to install it here, or that it's installed.
#[component]
pub(crate) fn InstallSection() -> impl IntoView {
    let i18n = use_i18n();
    let line = move || match install::state() {
        Install::Installed => {
            view! { <p>{t!(i18n, install.installed, <b> = <b />)}</p> }.into_any()
        }
        Install::JustInstalled => view! {
            <p role="status">{t!(i18n, install.just_installed, <b> = <b />)}</p>
        }
        .into_any(),
        Install::Offered => view! {
            <p>{t!(i18n, install.offered)}</p>
            <p class="form-actions">
                <button type="button" class="action" on:click=move |_| install_now()>
                    {t!(i18n, install.install)}
                </button>
            </p>
        }
        .into_any(),
        Install::ByHand => view! {
            <p>{t!(i18n, install.by_hand)}</p>
            <ol class="install-steps">
                <li>{t!(i18n, install.step_share, <b> = <b />)}</li>
                <li>{t!(i18n, install.step_add, <b> = <b />)}</li>
                <li>{t!(i18n, install.step_open)}</li>
            </ol>
        }
        .into_any(),
        Install::FromMenu => view! { <p>{t!(i18n, install.from_menu, <b> = <b />)}</p> }.into_any(),
    };
    view! {
        <section class="form-section" id="install" aria-labelledby="install-heading">
            <h2 class="form-section-heading" id="install-heading">{t!(i18n, install.heading)}</h2>
            <div class="install-line">{line}</div>
        </section>
    }
}

/// On a phone's Next up: the nudge to install the app, until it's installed or turned down; in
/// the installed app, the offer to get notifications on this device instead.
#[component]
pub(crate) fn InstallNudge() -> impl IntoView {
    let i18n = use_i18n();
    if install::standalone() {
        return view! { <PushOffer in_app=true /> }.into_any();
    }
    let hidden = RwSignal::new(!install::phone() || dismissed(NUDGE_KEY));
    let not_now = move |_| {
        dismiss(NUDGE_KEY);
        hidden.set(true);
    };
    let not_now_button = move || {
        view! {
            <button type="button" class="action is-quiet" on:click=not_now>
                {t!(i18n, notifications.not_now)}
            </button>
        }
    };
    let line = move || {
        if hidden.get() {
            return None;
        }
        let line = match install::state() {
            Install::Installed => return None,
            Install::JustInstalled => view! {
                <p role="status">{t!(i18n, install.just_installed, <b> = <b />)}</p>
            }
            .into_any(),
            Install::Offered => view! {
                <p>{t!(i18n, install.nudge, <b> = <b />)}</p>
                <p class="form-actions">
                    <button type="button" class="action" on:click=move |_| install_now()>
                        {t!(i18n, install.nudge_install)}
                    </button>
                    {not_now_button()}
                </p>
            }
            .into_any(),
            Install::ByHand => view! {
                <p>{t!(i18n, install.nudge_by_hand, <b> = <b />)}</p>
                <p class="form-actions">
                    <a class="action" href="/settings#install">{t!(i18n, install.nudge_how)}</a>
                    {not_now_button()}
                </p>
            }
            .into_any(),
            Install::FromMenu => view! {
                <p>{t!(i18n, install.nudge_menu, <b> = <b />)}</p>
                <p class="form-actions">{not_now_button()}</p>
            }
            .into_any(),
        };
        Some(view! { <div class="install-offer">{line}</div> })
    };
    line.into_any()
}
