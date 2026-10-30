//! The devices a user's notifications are pushed to (A4, N2), in the Notifications section of
//! Settings: whether this one gets them and the way to turn them on or off here, each device with
//! the way to rename or remove it from anywhere, and a test notification to all of them. Styles:
//! `style/components/{people,notifications}.css`.

use eventually_api::{PushDevice, UpdatePushDevice};
use leptos::ev::SubmitEvent;
use leptos::prelude::*;
use leptos::task::spawn_local;

use crate::api::{self, ApiError};
use crate::components::{ErrorLine, Icon, IconName, ServerError};
use crate::format;
use crate::i18n::{t, t_string, use_i18n};
use crate::push::{self, Overview, PushFailure, PushState};
use crate::state::{date_locale, use_app};

#[component]
pub(super) fn PushDevices() -> impl IntoView {
    let i18n = use_i18n();
    let version = RwSignal::new(0_u32);
    let overview = LocalResource::new(move || {
        version.track();
        push::overview()
    });
    let reload = Callback::new(move |()| version.update(|version| *version += 1));
    // the last device removed, named once it's gone
    let removed = RwSignal::new(None::<String>);

    let content = move || {
        overview.get().map(|result| match result {
            Ok(overview) => view! { <Devices overview reload removed /> }.into_any(),
            Err(_) => view! { <p><ServerError /></p> }.into_any(),
        })
    };
    view! {
        {content}
        <p class="form-message" role="status">
            {move || removed.get().map(|name| t!(i18n, push.removed, <b> = <b />, name))}
        </p>
    }
}

/// This device's line, the list and the test, for one look at the devices.
#[component]
fn Devices(
    overview: Overview,
    reload: Callback<()>,
    removed: RwSignal<Option<String>>,
) -> impl IntoView {
    let Overview {
        state,
        devices,
        here,
    } = overview;
    let any = !devices.is_empty();
    let others = devices.len() > usize::from(here.is_some());
    let rows = devices
        .into_iter()
        .map(|device| {
            let is_here = here == Some(device.id);
            view! { <DeviceRow device is_here reload removed /> }
        })
        .collect_view();
    view! {
        <HereLine state others reload removed />
        {any.then(|| view! {
            <ul class="people devices">{rows}</ul>
            <TestPush />
        })}
    }
}

/// Whether this device gets the digests, and the way to turn them on or off here. The browser
/// asks for permission the first time.
#[component]
fn HereLine(
    state: PushState,
    /// Whether other devices get them too.
    others: bool,
    reload: Callback<()>,
    removed: RwSignal<Option<String>>,
) -> impl IntoView {
    let i18n = use_i18n();
    let failure = RwSignal::new(None::<PushFailure>);
    let busy = RwSignal::new(false);

    let turn_on = move |_| {
        busy.set(true);
        removed.set(None);
        let fallback = t_string!(i18n, push.fallback_name);
        spawn_local(async move {
            let result = push::turn_on(fallback).await;
            busy.set(false);
            match result {
                Ok(()) => reload.run(()),
                Err(error) => failure.set(Some(error)),
            }
        });
    };
    let turn_off = move |_| {
        busy.set(true);
        removed.set(None);
        spawn_local(async move {
            let result = push::turn_off().await;
            busy.set(false);
            match result {
                Ok(()) => reload.run(()),
                Err(error) => failure.set(Some(PushFailure::Api(error))),
            }
        });
    };
    let on_button = move |label: AnyView| {
        view! {
            <p class="form-actions">
                <button type="button" class="action" disabled=busy on:click=turn_on>
                    <Icon name=IconName::Bell />
                    {label}
                </button>
            </p>
        }
    };

    let line = match state {
        PushState::Unsupported => view! { <p>{t!(i18n, push.unsupported)}</p> }.into_any(),
        PushState::NeedsInstall => view! {
            <p>{t!(i18n, push.needs_install, <b> = <b />, <a> = <a href="/settings#install" />)}</p>
        }
        .into_any(),
        PushState::Blocked => view! { <p>{t!(i18n, push.blocked)}</p> }.into_any(),
        PushState::Off => view! {
            <p>{t!(i18n, push.off, <b> = <b />)}</p>
            {on_button(t!(i18n, push.turn_on_here).into_any())}
        }
        .into_any(),
        PushState::Elsewhere => view! {
            <p>{t!(i18n, push.elsewhere, <b> = <b />)}</p>
            {on_button(t!(i18n, push.turn_on_too).into_any())}
        }
        .into_any(),
        PushState::On => view! {
            <p>
                {if others {
                    t!(i18n, push.on_others, <b> = <b />).into_any()
                } else {
                    t!(i18n, push.on, <b> = <b />).into_any()
                }}
            </p>
            <p class="form-actions">
                <button type="button" class="action" disabled=busy on:click=turn_off>
                    {t!(i18n, push.turn_off)}
                </button>
            </p>
        }
        .into_any(),
    };
    let failed = move || {
        failure.get().map(|failure| match failure {
            PushFailure::Blocked => view! { <p class="form-message" role="alert">{t!(i18n, push.blocked_now, <b> = <b />)}</p> }.into_any(),
            PushFailure::Browser => view! { <p class="form-message" role="alert">{t!(i18n, push.failed, <b> = <b />)}</p> }.into_any(),
            PushFailure::Api(error) => view! { <ErrorLine error=Signal::stored(Some(error)) /> }.into_any(),
        })
    };

    view! {
        <div class="push-line">{line}</div>
        {failed}
    }
}

/// A device: its name, whether it's this one and when it was added, and the ways to rename and
/// remove it.
#[component]
fn DeviceRow(
    device: PushDevice,
    is_here: bool,
    reload: Callback<()>,
    removed: RwSignal<Option<String>>,
) -> impl IntoView {
    let i18n = use_i18n();
    let app = use_app();
    let PushDevice {
        id, name, created, ..
    } = device;
    let renaming = RwSignal::new(false);
    let error = RwSignal::new(None::<ApiError>);

    let date = {
        let added = format::date_in(created, &app.time_zone());
        format::date(added, app.today(), date_locale(i18n.get_locale_untracked()))
    };
    let remove = {
        let name = name.clone();
        move |_| {
            let name = name.clone();
            spawn_local(async move {
                // this device is unsubscribed too, so it's off here as well as on the server
                let result = if is_here {
                    push::turn_off().await
                } else {
                    api::delete_push_device(id).await
                };
                match result {
                    Ok(()) => {
                        removed.set(Some(name));
                        reload.run(());
                    }
                    Err(failure) => error.set(Some(failure)),
                }
            });
        }
    };

    let shown = {
        let name = name.clone();
        move || {
            view! {
                <span class="people-who">
                    <span class="people-name">
                        {name.clone()}
                        {is_here.then(|| view! { <span class="people-role">{t!(i18n, push.here)}</span> })}
                    </span>
                    <span class="people-meta">{t!(i18n, push.added, date = date.clone())}</span>
                </span>
                <span class="people-actions">
                    <button
                        type="button"
                        class="action"
                        on:click=move |_| {
                            removed.set(None);
                            renaming.set(true);
                        }
                    >
                        {t!(i18n, push.rename)}
                    </button>
                    <button type="button" class="action" on:click=remove.clone()>
                        {t!(i18n, push.remove)}
                    </button>
                </span>
            }
        }
    };

    view! {
        <li class="people-row">
            <Show
                when=move || renaming.get()
                fallback=shown
            >
                <Rename id name=name.clone() renaming error reload />
            </Show>
            {move || error.get().is_some().then(|| view! {
                <div class="people-detail"><ErrorLine error /></div>
            })}
        </li>
    }
}

/// The name of a device, as a box to change it in.
#[component]
fn Rename(
    id: i64,
    name: String,
    renaming: RwSignal<bool>,
    error: RwSignal<Option<ApiError>>,
    reload: Callback<()>,
) -> impl IntoView {
    let i18n = use_i18n();
    let text = RwSignal::new(name.clone());
    let label = t_string!(i18n, push.rename_label, name);
    let save = move |event: SubmitEvent| {
        event.prevent_default();
        let update = UpdatePushDevice {
            name: text.get_untracked().trim().to_owned(),
        };
        spawn_local(async move {
            match api::rename_push_device(id, &update).await {
                Ok(_) => {
                    error.set(None);
                    renaming.set(false);
                    reload.run(());
                }
                Err(failure) => error.set(Some(failure)),
            }
        });
    };
    view! {
        <form class="device-rename" on:submit=save>
            <input
                class="form-input"
                type="text"
                aria-label=label
                maxlength=eventually_api::MAX_DEVICE_NAME_LENGTH.to_string()
                autocomplete="off"
                prop:value=text
                on:input=move |event| text.set(event_target_value(&event))
                autofocus
            />
            <span class="form-actions">
                <button type="submit" class="action">{t!(i18n, push.save_name)}</button>
                <button
                    type="button"
                    class="action is-quiet"
                    on:click=move |_| {
                        error.set(None);
                        renaming.set(false);
                    }
                >
                    {t!(i18n, push.cancel)}
                </button>
            </span>
        </form>
    }
}

/// A test notification to every device, quiet hours or not.
#[component]
fn TestPush() -> impl IntoView {
    let i18n = use_i18n();
    let sent = RwSignal::new(None::<u32>);
    let error = RwSignal::new(None::<ApiError>);
    let send = move |_| {
        spawn_local(async move {
            match api::test_push().await {
                Ok(test) => {
                    error.set(None);
                    sent.set(Some(test.devices));
                }
                Err(failure) => error.set(Some(failure)),
            }
        });
    };
    view! {
        <div class="push-test">
            <button type="button" class="action" on:click=send>{t!(i18n, push.test)}</button>
            <p role="status">
                {move || match sent.get() {
                    Some(count) => t!(i18n, push.test_sent, <b> = <b />, count = move || count).into_any(),
                    None => t!(i18n, push.test_hint).into_any(),
                }}
            </p>
        </div>
        <ErrorLine error />
    }
}
