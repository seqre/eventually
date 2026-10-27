use eventually_api::LoginRequest;
use leptos::ev::SubmitEvent;
use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos_router::NavigateOptions;
use leptos_router::hooks::{use_navigate, use_query_map};

use crate::api::{self, ApiError};
use crate::components::{ErrorLine, PageHead};
use crate::i18n::{t, t_string, use_i18n};

/// Logging in, at `/login?next={path}`. Styles: `style/components/login.css`.
#[component]
pub(crate) fn LoginPage() -> impl IntoView {
    let i18n = use_i18n();
    let query = use_query_map();
    let navigate = use_navigate();

    let username = RwSignal::new(String::new());
    let password = RwSignal::new(String::new());
    let error = RwSignal::new(None::<ApiError>);
    let wrong = RwSignal::new(false);

    let log_in = move |event: SubmitEvent| {
        event.prevent_default();
        let request = LoginRequest {
            username: username.get_untracked().trim().to_owned(),
            password: password.get_untracked(),
        };
        // only a path on this server, so the link can't send anyone elsewhere
        let next = query
            .read_untracked()
            .get("next")
            .filter(|next| next.starts_with('/') && !next.starts_with("//"))
            .unwrap_or_else(|| "/".to_owned());
        let navigate = navigate.clone();
        spawn_local(async move {
            match api::log_in(&request).await {
                Ok(_) => navigate(&next, NavigateOptions::default()),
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

    view! {
        <main class="login">
            <span class="login-mark">"eventually"</span>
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
                    <p class="form-message" role="alert">{t!(i18n, login.wrong, <b> = <b />)}</p>
                </Show>
                <ErrorLine error />
                <p class="form-actions">
                    <button type="submit" class="action">{t!(i18n, login.submit)}</button>
                </p>
            </form>
        </main>
    }
}
