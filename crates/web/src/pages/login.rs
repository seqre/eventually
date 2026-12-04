use eventually_api::LoginRequest;
use leptos::ev::SubmitEvent;
use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos_router::NavigateOptions;
use leptos_router::hooks::{use_navigate, use_query_map};

use crate::api::{self, ApiError};
use crate::components::{ErrorLine, PageHead};
use crate::i18n::{t, t_string, use_i18n};

/// What the login page shows.
#[derive(Clone, PartialEq)]
enum Showing {
    /// Nothing yet, while it asks whether the server logs browsers in on their own (S9).
    Checking,
    /// The form, with a way back to the user the server logs browsers in as, by their name, once
    /// someone logged out in this browser.
    Form { continue_as: Option<String> },
}

/// Logging in, at `/login?next={path}`. When the server logs browsers in as one user (S9), it
/// does that and goes on to `next` without showing anything, unless someone logged out in this
/// browser. Styles: `style/components/login.css`.
#[component]
pub(crate) fn LoginPage() -> impl IntoView {
    let i18n = use_i18n();
    let query = use_query_map();
    let navigate = use_navigate();

    let username = RwSignal::new(String::new());
    let password = RwSignal::new(String::new());
    let error = RwSignal::new(None::<ApiError>);
    let wrong = RwSignal::new(false);
    let showing = RwSignal::new(Showing::Checking);

    // only a path on this server, so the link can't send anyone elsewhere
    let next = move || {
        query
            .read_untracked()
            .get("next")
            .filter(|next| next.starts_with('/') && !next.starts_with("//"))
            .unwrap_or_else(|| "/".to_owned())
    };
    // the login page isn't a place to come back to
    let go_on = Callback::new(move |()| {
        navigate(
            &next(),
            NavigateOptions {
                replace: true,
                ..NavigateOptions::default()
            },
        );
    });

    log_in_automatically(showing, go_on);

    let log_in = move |event: SubmitEvent| {
        event.prevent_default();
        let request = LoginRequest {
            username: username.get_untracked().trim().to_owned(),
            password: password.get_untracked(),
        };
        spawn_local(async move {
            match api::log_in(&request).await {
                Ok(_) => go_on.run(()),
                Err(failure) if failure.status == 401 => {
                    error.set(None);
                    wrong.set(true);
                }
                Err(failure) => {
                    wrong.set(false);
                    error.set(Some(failure));
                }
            }
        });
    };

    let name = move || match showing.get() {
        Showing::Form { continue_as } => continue_as,
        Showing::Checking => None,
    };

    view! {
        <main class="login">
            <span class="login-mark">"eventually"</span>
            <Show when=move || showing.get() != Showing::Checking>
                <PageHead title=Signal::derive(move || t_string!(i18n, login.title).to_owned())>
                    {t!(i18n, login.lede)}
                </PageHead>
                <form class="form" on:submit=log_in>
                    <label class="form-field">
                        <span class="form-label">{t!(i18n, login.username)}</span>
                        <input
                            class="form-input"
                            type="text"
                            autocomplete="username"
                            autocapitalize="none"
                            required
                            bind:value=username
                        />
                    </label>
                    <label class="form-field">
                        <span class="form-label">{t!(i18n, login.password)}</span>
                        <input
                            class="form-input"
                            type="password"
                            autocomplete="current-password"
                            required
                            bind:value=password
                        />
                    </label>
                    <Show when=move || wrong.get()>
                        <p class="form-message" role="alert">
                            {t!(i18n, login.wrong, <b> = <b />)}
                        </p>
                    </Show>
                    <ErrorLine error />
                    <p class="form-actions">
                        <button type="submit" class="action">{t!(i18n, login.submit)}</button>
                    </p>
                </form>
                {move || {
                    name().map(|name| view! { <ContinueAs name go_on error wrong /> })
                }}
            </Show>
        </main>
    }
}

/// Logs in as the user the server logs browsers in as (S9) and goes on, unless the server doesn't
/// or someone logged out in this browser: then it shows the form.
fn log_in_automatically(showing: RwSignal<Showing>, go_on: Callback<()>) {
    spawn_local(async move {
        let continue_as = match api::auto_login_check().await {
            Ok(auto) if !auto.logged_out => {
                if api::auto_log_in().await.is_ok() {
                    go_on.run(());
                    return;
                }
                None
            }
            Ok(auto) => Some(auto.display_name),
            Err(_) => None,
        };
        showing.set(Showing::Form { continue_as });
    });
}

/// The way back to the user the server logs browsers in as (S9), once someone logged out in this
/// browser.
#[component]
fn ContinueAs(
    name: String,
    go_on: Callback<()>,
    error: RwSignal<Option<ApiError>>,
    wrong: RwSignal<bool>,
) -> impl IntoView {
    let i18n = use_i18n();
    let continue_as = move |_| {
        spawn_local(async move {
            match api::auto_log_in().await {
                Ok(_) => go_on.run(()),
                Err(failure) => {
                    wrong.set(false);
                    error.set(Some(failure));
                }
            }
        });
    };

    view! {
        <p class="form-actions login-way">
            <button type="button" class="action" on:click=continue_as>
                {t!(i18n, login.continue_as, name)}
            </button>
        </p>
    }
}
