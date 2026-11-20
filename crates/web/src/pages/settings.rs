use eventually_api::UpdateProfile;
use jiff::Timestamp;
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
use crate::state::{date_locale, use_app};

/// The latest hour a day can end at, as on the server.
const LATEST_DAY_END: u8 = 6;

/// The user's settings: the time zone their days follow and the hour they end (S8), their free time (F1, F2), Quick
/// wins (P12), installing the app (A4), notifications, webhooks (A3), and the user's history
/// (H2) and logging out.
#[component]
pub(crate) fn SettingsPage() -> impl IntoView {
    let i18n = use_i18n();
    let app = use_app();

    let zone = RwSignal::new(app.time_zone());
    let day_end = RwSignal::new(app.day_end());
    let device_zone = format::browser_time_zone();
    let error = RwSignal::new(None::<ApiError>);
    let saved = RwSignal::new(false);

    let options = zone_options(zone);

    let autosave = Autosave::new(
        move || {
            Some(UpdateProfile {
                time_zone: Some(zone.get_untracked()),
                day_end: Some(day_end.get_untracked()),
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
            <DayEndField day_end saved />
            <ErrorLine error />
            <p class="form-message" role="status">
                {move || saved.get().then(saved_line)}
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

/// The hour the user's day ends at (S8), saved with the time zone.
#[component]
fn DayEndField(day_end: RwSignal<u8>, saved: RwSignal<bool>) -> impl IntoView {
    let i18n = use_i18n();
    view! {
        <div class="form-field">
            <label class="form-label" for="settings-day-end">
                {t!(i18n, settings.day_end_label)}
            </label>
            <select
                class="form-input form-hour"
                id="settings-day-end"
                on:change=move |event| {
                    if let Ok(hour) = event_target_value(&event).parse() {
                        day_end.set(hour);
                        saved.set(false);
                    }
                }
            >
                {day_end_options(day_end)}
            </select>
            <span class="form-hint">{t!(i18n, settings.day_end_hint)}</span>
        </div>
    }
}

/// What the "Saved." line says: the time zone the days follow, and when they end unless at
/// midnight.
fn saved_line() -> AnyView {
    let i18n = use_i18n();
    let app = use_app();
    let zone = app.time_zone();
    match app.day_end() {
        0 => t!(i18n, settings.saved, <b> = <b />, zone).into_any(),
        hour => {
            let end = hour_label(hour);
            t!(i18n, settings.saved_day_end, <b> = <b />, zone, end).into_any()
        }
    }
}

/// The hours a day can end at: midnight, then each hour to 6:00.
fn day_end_options(day_end: RwSignal<u8>) -> impl IntoView {
    (0..=LATEST_DAY_END)
        .map(|hour| {
            view! {
                <option value=hour.to_string() selected=move || day_end.get() == hour>
                    {hour_label(hour)}
                </option>
            }
        })
        .collect_view()
}

/// An hour the day can end at, such as "03:00", or "midnight" for 0.
fn hour_label(hour: u8) -> String {
    let i18n = use_i18n();
    if hour == 0 {
        return t_string!(i18n, settings.midnight).to_owned();
    }
    let locale = date_locale(i18n.get_locale_untracked());
    // that hour on the first day of 1970, in UTC
    let at = Timestamp::from_second(i64::from(hour) * 3600).unwrap_or(Timestamp::UNIX_EPOCH);
    format::time(at, "UTC", locale)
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
                <a class="action settings-phone-only" href="/statistics">{t!(i18n, statistics.link)}</a>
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
