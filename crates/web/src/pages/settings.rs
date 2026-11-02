use eventually_api::UpdateProfile;
use leptos::prelude::*;
use leptos::task::spawn_local;

use crate::api::{self, ApiError};
use crate::autosave::{Autosave, AutosaveForm};
use crate::components::{ErrorLine, InstallSection, PageHead};
use crate::format;
use crate::i18n::{t, t_string, use_i18n};
use crate::pages::settings_notifications::NotificationSettingsSections;
use crate::pages::settings_pacing::PacingSettings;
use crate::pages::settings_ranking::{FreeTimeSection, QuickWinsSection};
use crate::pages::webhooks::WebhooksSection;
use crate::push;
use crate::state::use_app;

/// The user's settings: the time zone their days follow (S8), their free time (F1, F2), Quick
/// wins (P12), installing the app (A4), notifications, webhooks (A3), and the user's history
/// (H2) and logging out.
#[component]
pub(crate) fn SettingsPage() -> impl IntoView {
    let i18n = use_i18n();
    let app = use_app();

    let zone = RwSignal::new(app.time_zone());
    let device_zone = format::browser_time_zone();
    let error = RwSignal::new(None::<ApiError>);
    let saved = RwSignal::new(false);

    let options = zone_options(zone);

    let autosave = Autosave::new(
        move || {
            Some(UpdateProfile {
                time_zone: Some(zone.get_untracked()),
                ..UpdateProfile::default()
            })
        },
        move |update: UpdateProfile| async move {
            match api::update_me(&update).await {
                Ok(user) => {
                    error.set(None);
                    saved.set(true);
                    app.user.set(Some(user));
                    true
                }
                Err(failure) => {
                    error.set(Some(failure));
                    false
                }
            }
        },
    );

    let username = move || {
        app.user
            .with(|user| user.as_ref().map(|u| u.username.clone()))
    };
    let use_device = {
        let device_zone = device_zone.clone();
        move |_| {
            zone.set(device_zone.clone());
            saved.set(false);
        }
    };

    view! {
        <PageHead title=Signal::derive(move || t_string!(i18n, settings.title).to_owned())>
            {move || username().map(|name| t!(i18n, settings.lede, <b> = <b />, name))}
        </PageHead>
        <AutosaveForm autosave>
            <div class="form-field">
                <label class="form-label" for="settings-time-zone">
                    {t!(i18n, settings.time_zone_label)}
                </label>
                <select
                    class="form-input"
                    id="settings-time-zone"
                    on:change=move |event| {
                        zone.set(event_target_value(&event));
                        saved.set(false);
                    }
                >
                    {options}
                </select>
                <span class="form-hint">{t!(i18n, settings.time_zone_hint)}</span>
            </div>
            <ErrorLine error />
            <p class="form-message" role="status">
                {move || {
                    saved.get().then(|| {
                        let zone = app.time_zone();
                        t!(i18n, settings.saved, <b> = <b />, zone)
                    })
                }}
            </p>
            <p class="form-actions">
                <Show when={
                    let device_zone = device_zone.clone();
                    move || zone.get() != device_zone
                }>
                    <button type="button" class="action" on:click=use_device.clone()>
                        {
                            let zone = device_zone.clone();
                            t!(i18n, settings.use_device, zone)
                        }
                    </button>
                </Show>
            </p>
        </AutosaveForm>
        <FreeTimeSection />
        <PacingSettings />
        <QuickWinsSection />
        <InstallSection />
        <NotificationSettingsSections />
        <WebhooksSection />
        <AccountSection />
    }
}

/// The time zones to choose from, with `zone`'s even when the browser doesn't know it.
fn zone_options(zone: RwSignal<String>) -> impl IntoView {
    let mut zones = format::time_zones();
    if !zones.contains(&zone.get_untracked()) {
        zones.insert(0, zone.get_untracked());
    }
    zones
        .into_iter()
        .map(|name| {
            let value = name.clone();
            view! {
                <option value=value.clone() selected=move || zone.get() == value>
                    {name}
                </option>
            }
        })
        .collect_view()
}

#[component]
fn AccountSection() -> impl IntoView {
    let i18n = use_i18n();
    let app = use_app();
    let log_out = move |_| {
        spawn_local(async move {
            // whoever uses this browser next doesn't get the user's notifications; the session
            // is gone either way once the login page loads
            let _ = push::turn_off().await;
            let _ = api::log_out().await;
            let _ = window().location().set_href("/login");
        });
    };

    view! {
        <section class="form-section">
            <h2 class="form-section-heading">{t!(i18n, settings.account_heading)}</h2>
            <p class="form-actions">
                <a class="action" href="/settings/history">{t!(i18n, history.mine_link)}</a>
                // the sidebar's way to them isn't there on a phone
                <a class="action settings-phone-only" href="/history">{t!(i18n, history.link)}</a>
                <Show when=move || app.is_admin()>
                    <a class="action" href="/admin">{t!(i18n, settings.admin_link)}</a>
                </Show>
                <button type="button" class="action" on:click=log_out>
                    {t!(i18n, settings.log_out)}
                </button>
            </p>
        </section>
    }
}
