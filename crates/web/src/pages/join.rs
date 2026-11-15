use eventually_api::{Join, NewPassword};
use jiff::Timestamp;
use leptos::ev::SubmitEvent;
use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos_router::hooks::use_params_map;

use crate::api::{self, ApiError};
use crate::components::{ErrorLine, PageHead, ServerError};
use crate::format;
use crate::i18n::{t, t_string, use_i18n};
use crate::state::date_locale;

/// Why a one-time link from the admin doesn't work (S2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Dead {
    Expired,
    Used,
    /// Withdrawn, replaced, or never made.
    Missing,
}

impl Dead {
    /// What the server's refusal of a link means, or `None` when the refusal is about something
    /// else.
    fn of(error: &ApiError) -> Option<Self> {
        match error.status {
            404 => Some(Self::Missing),
            409 if error
                .detail
                .as_deref()
                .is_some_and(|detail| detail.contains("expired")) =>
            {
                Some(Self::Expired)
            }
            409 => Some(Self::Used),
            _ => None,
        }
    }
}

/// The token in the page's address.
fn token() -> Memo<String> {
    let params = use_params_map();
    Memo::new(move |_| params.read().get("token").unwrap_or_default())
}

/// A day as the person opening the link sees it, in their device's time zone.
fn link_date(timestamp: Timestamp, locale: &str) -> String {
    let zone = format::browser_time_zone();
    format::date(
        format::date_in(timestamp, &zone, 0),
        format::today(&zone, 0),
        locale,
    )
}

/// Goes into the app once the account is ready, starting it afresh as the new user.
fn enter_app() {
    let _ = window().location().set_href("/");
}

/// Setting up an account with an invitation, at `/join/{token}` (S2). Styles:
/// `style/components/login.css`.
#[component]
pub(crate) fn JoinPage() -> impl IntoView {
    let i18n = use_i18n();
    let token = token();
    let check = LocalResource::new(move || {
        let token = token.get();
        async move { api::check_invitation(&token).await }
    });

    let content = move || {
        let locale = date_locale(i18n.get_locale());
        match check.get()? {
            Ok(check) => Some(
                view! { <JoinForm token=token.get() expires=link_date(check.expires, locale) /> }
                    .into_any(),
            ),
            Err(error) => Some(match Dead::of(&error) {
                Some(dead) => view! { <DeadLink dead reset=false /> }.into_any(),
                None => view! {
                    <PageHead title=Signal::stored(String::new())><ServerError /></PageHead>
                }
                .into_any(),
            }),
        }
    };
    view! {
        <main class="login">
            <span class="login-mark">"eventually"</span>
            {content}
        </main>
    }
}

#[component]
fn JoinForm(token: String, expires: String) -> impl IntoView {
    let i18n = use_i18n();
    let username = RwSignal::new(String::new());
    let display_name = RwSignal::new(String::new());
    let password = RwSignal::new(String::new());
    let error = RwSignal::new(None::<ApiError>);
    let zone = format::browser_time_zone();

    let join = {
        let zone = zone.clone();
        move |event: SubmitEvent| {
            event.prevent_default();
            let name = display_name.get_untracked().trim().to_owned();
            let request = Join {
                username: username.get_untracked().trim().to_owned(),
                display_name: (!name.is_empty()).then_some(name),
                password: password.get_untracked(),
                time_zone: Some(zone.clone()),
            };
            let token = token.clone();
            spawn_local(async move {
                match api::join(&token, &request).await {
                    Ok(_) => enter_app(),
                    Err(failure) => error.set(Some(failure)),
                }
            });
        }
    };

    view! {
        <PageHead title=Signal::derive(move || t_string!(i18n, join.title).to_owned())>
            {t!(i18n, join.lede, <b> = <b />, date = expires.clone())}
        </PageHead>
        <form class="form" on:submit=join>
            <div class="form-field">
                <label class="form-label" for="join-username">{t!(i18n, join.username)}</label>
                <input
                    class="form-input"
                    id="join-username"
                    type="text"
                    autocomplete="username"
                    autocapitalize="none"
                    required
                    bind:value=username
                />
                <span class="form-hint">{t!(i18n, join.username_hint)}</span>
            </div>
            <div class="form-field">
                <label class="form-label" for="join-name">{t!(i18n, join.name)}</label>
                <input
                    class="form-input"
                    id="join-name"
                    type="text"
                    autocomplete="name"
                    bind:value=display_name
                />
                <span class="form-hint">{t!(i18n, join.name_hint)}</span>
            </div>
            <div class="form-field">
                <label class="form-label" for="join-password">{t!(i18n, join.password)}</label>
                <input
                    class="form-input"
                    id="join-password"
                    type="password"
                    autocomplete="new-password"
                    required
                    bind:value=password
                />
            </div>
            <p class="form-hint">{t!(i18n, join.zone, <b> = <b />, zone = zone.clone())}</p>
            <ErrorLine error />
            <p class="form-actions">
                <button type="submit" class="action">{t!(i18n, join.submit)}</button>
            </p>
        </form>
    }
}

/// Setting a new password with a link from the admin, at `/reset-password/{token}` (S2).
#[component]
pub(crate) fn ResetPasswordPage() -> impl IntoView {
    let i18n = use_i18n();
    let token = token();
    let check = LocalResource::new(move || {
        let token = token.get();
        async move { api::check_password_reset(&token).await }
    });

    let content = move || {
        let locale = date_locale(i18n.get_locale());
        match check.get()? {
            Ok(check) => Some(
                view! {
                    <ResetForm
                        token=token.get()
                        username=check.username
                        expires=link_date(check.expires, locale)
                    />
                }
                .into_any(),
            ),
            Err(error) => Some(match Dead::of(&error) {
                Some(dead) => view! { <DeadLink dead reset=true /> }.into_any(),
                None => view! {
                    <PageHead title=Signal::stored(String::new())><ServerError /></PageHead>
                }
                .into_any(),
            }),
        }
    };
    view! {
        <main class="login">
            <span class="login-mark">"eventually"</span>
            {content}
        </main>
    }
}

#[component]
fn ResetForm(token: String, username: String, expires: String) -> impl IntoView {
    let i18n = use_i18n();
    let password = RwSignal::new(String::new());
    let error = RwSignal::new(None::<ApiError>);

    let reset = move |event: SubmitEvent| {
        event.prevent_default();
        let request = NewPassword {
            password: password.get_untracked(),
        };
        let token = token.clone();
        spawn_local(async move {
            match api::reset_password(&token, &request).await {
                Ok(_) => enter_app(),
                Err(failure) => error.set(Some(failure)),
            }
        });
    };

    let lede_name = username.clone();
    view! {
        <PageHead title=Signal::derive(move || t_string!(i18n, reset.title).to_owned())>
            {t!(i18n, reset.lede, <b> = <b />, name = lede_name.clone(), date = expires.clone())}
        </PageHead>
        <form class="form" on:submit=reset>
            // the username lets a password manager file the new password under the account
            <input type="text" autocomplete="username" hidden value=username.clone() />
            <div class="form-field">
                <label class="form-label" for="reset-password">{t!(i18n, reset.password)}</label>
                <input
                    class="form-input"
                    id="reset-password"
                    type="password"
                    autocomplete="new-password"
                    required
                    bind:value=password
                />
            </div>
            <ErrorLine error />
            <p class="form-actions">
                <button type="submit" class="action">{t!(i18n, reset.submit)}</button>
            </p>
        </form>
    }
}

/// A link that doesn't work any more, and what to do instead.
#[component]
fn DeadLink(dead: Dead, reset: bool) -> impl IntoView {
    let i18n = use_i18n();
    let title = Signal::derive(move || {
        match (dead, reset) {
            (Dead::Expired, false) => t_string!(i18n, join.expired_title),
            (Dead::Used, false) => t_string!(i18n, join.used_title),
            (Dead::Expired, true) => t_string!(i18n, reset.expired_title),
            (Dead::Used, true) => t_string!(i18n, reset.used_title),
            (Dead::Missing, _) => t_string!(i18n, join.missing_title),
        }
        .to_owned()
    });
    let lede = match (dead, reset) {
        (Dead::Expired, false) => t!(i18n, join.expired_lede).into_any(),
        (Dead::Used, false) => t!(i18n, join.used_lede).into_any(),
        (Dead::Missing, false) => t!(i18n, join.missing_lede).into_any(),
        (Dead::Expired, true) => t!(i18n, reset.expired_lede).into_any(),
        (Dead::Used, true) => t!(i18n, reset.used_lede).into_any(),
        (Dead::Missing, true) => t!(i18n, reset.missing_lede).into_any(),
    };
    view! {
        <PageHead title>{lede}</PageHead>
        <p class="form-actions login-way">
            <a class="action" href="/login">{t!(i18n, join.log_in)}</a>
        </p>
    }
}
