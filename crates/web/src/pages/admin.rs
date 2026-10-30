//! The admin pages (S2, P5, A3): the accounts, the invitations, the ranking weights and the
//! server's webhooks, each at its own address under `/admin`. Styles: `style/components/people.css`.

use eventually_api::{
    Account, CreatedInvitation, CreatedPasswordReset, Invitation, LinkState, NewInvitation,
    RankingWeights, UpdateAccount,
};
use jiff::Timestamp;
use leptos::ev::SubmitEvent;
use leptos::prelude::*;
use leptos::task::spawn_local;

use crate::api::{self, ApiError};
use crate::components::{ErrorLine, Icon, IconName, PageHead, ServerError};
use crate::format;
use crate::i18n::{t, t_string, use_i18n};
use crate::pages::settings_pacing::{NumberBox, box_text, parse_from};
use crate::pages::webhooks::ServerWebhooks;
use crate::state::{AppState, date_locale, use_app};

/// One of the admin pages.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AdminPage {
    Accounts,
    Invitations,
    Ranking,
    Webhooks,
}

impl AdminPage {
    const ALL: [Self; 4] = [
        Self::Accounts,
        Self::Invitations,
        Self::Ranking,
        Self::Webhooks,
    ];

    fn href(self) -> &'static str {
        match self {
            Self::Accounts => "/admin",
            Self::Invitations => "/admin/invitations",
            Self::Ranking => "/admin/ranking",
            Self::Webhooks => "/admin/webhooks",
        }
    }
}

/// The accounts on the server, at `/admin`.
#[component]
pub(crate) fn AccountsPage() -> impl IntoView {
    view! { <AdminOnly page=AdminPage::Accounts /> }
}

/// The invitations, at `/admin/invitations`.
#[component]
pub(crate) fn InvitationsPage() -> impl IntoView {
    view! { <AdminOnly page=AdminPage::Invitations /> }
}

/// The ranking weights, at `/admin/ranking`.
#[component]
pub(crate) fn RankingPage() -> impl IntoView {
    view! { <AdminOnly page=AdminPage::Ranking /> }
}

/// The server's webhooks, at `/admin/webhooks` (A3).
#[component]
pub(crate) fn ServerWebhooksPage() -> impl IntoView {
    view! { <AdminOnly page=AdminPage::Webhooks /> }
}

/// An admin page, or a line saying it's for admins.
#[component]
fn AdminOnly(page: AdminPage) -> impl IntoView {
    let i18n = use_i18n();
    let app = use_app();
    move || {
        if app.is_admin() {
            match page {
                AdminPage::Accounts => view! { <Accounts /> }.into_any(),
                AdminPage::Invitations => view! { <Invitations /> }.into_any(),
                AdminPage::Ranking => view! { <Ranking /> }.into_any(),
                AdminPage::Webhooks => view! {
                    <PageHead title=Signal::derive(move || t_string!(i18n, admin.webhooks).to_owned())>
                        {t!(i18n, webhooks.admin_lede)}
                    </PageHead>
                    <Tabs current=AdminPage::Webhooks />
                    <ServerWebhooks />
                }
                .into_any(),
            }
        } else {
            view! {
                <PageHead title=Signal::derive(move || t_string!(i18n, admin.only_title).to_owned())>
                    {t!(i18n, admin.only_lede)}
                </PageHead>
            }
            .into_any()
        }
    }
}

/// The admin pages as text tabs under the title.
#[component]
fn Tabs(current: AdminPage) -> impl IntoView {
    let i18n = use_i18n();
    let tabs = AdminPage::ALL
        .into_iter()
        .map(|page| {
            let label = match page {
                AdminPage::Accounts => t!(i18n, admin.accounts).into_any(),
                AdminPage::Invitations => t!(i18n, admin.invitations).into_any(),
                AdminPage::Ranking => t!(i18n, admin.ranking).into_any(),
                AdminPage::Webhooks => t!(i18n, admin.webhooks).into_any(),
            };
            view! {
                <a
                    class="filters-button"
                    href=page.href()
                    aria-current=(page == current).then_some("page")
                >
                    {label}
                </a>
            }
        })
        .collect_view();
    view! {
        <div class="page-head-controls">
            <nav class="filters" aria-label=move || t_string!(i18n, admin.label)>{tabs}</nav>
        </div>
    }
}

/// A day the way the admin sees it.
fn day(app: AppState, timestamp: Timestamp, locale: &str) -> String {
    let zone = app.time_zone();
    format::date(format::date_in(timestamp, &zone), app.today(), locale)
}

/// A one-time link to copy and send (S2), with what it does.
#[component]
fn LinkBox(link: String, children: Children) -> impl IntoView {
    let i18n = use_i18n();
    let copied = RwSignal::new(false);
    let copy = {
        let link = link.clone();
        move |_| {
            // the promise only says whether the browser allowed it; the field can be copied too
            let _ = window().navigator().clipboard().write_text(&link);
            copied.set(true);
        }
    };
    view! {
        <div class="link-box">
            <p>{children()}</p>
            <div class="link-box-row">
                <input
                    class="form-input"
                    readonly
                    aria-label=move || t_string!(i18n, admin.link_label)
                    prop:value=link
                    on:focus=move |event| {
                        event_target::<web_sys::HtmlInputElement>(&event).select();
                    }
                />
                <button type="button" class="action" on:click=copy>{t!(i18n, admin.copy)}</button>
            </div>
            <p class="form-message" role="status">
                {move || copied.get().then_some(t!(i18n, admin.copied))}
            </p>
        </div>
    }
}

/// The link a token makes on this server, such as `https://example.org/join/<token>`.
fn link(path: &str, token: &str) -> String {
    let origin = window().location().origin().unwrap_or_default();
    format!("{origin}/{path}/{token}")
}

/// What is open under an account's row.
#[derive(Debug, Clone, PartialEq)]
enum Open {
    Reset(CreatedPasswordReset),
    Delete,
}

#[component]
fn Accounts() -> impl IntoView {
    let i18n = use_i18n();
    let version = RwSignal::new(0_u32);
    let accounts = LocalResource::new(move || {
        version.track();
        api::accounts()
    });
    let open = RwSignal::new(None::<(i64, Open)>);
    let error = RwSignal::new(None::<ApiError>);

    let count = move || {
        accounts
            .get()
            .and_then(Result::ok)
            .map(|accounts| accounts.len())
    };
    let rows = move || {
        accounts.get().map(|result| match result {
            Ok(accounts) => accounts
                .into_iter()
                .map(|account| view! { <AccountRow account open error version /> })
                .collect_view()
                .into_any(),
            Err(_) => view! { <li><ServerError /></li> }.into_any(),
        })
    };

    view! {
        <PageHead title=Signal::derive(move || t_string!(i18n, admin.accounts).to_owned())>
            {move || count().map(|count| t!(i18n, accounts.lede, <b> = <b />, count = move || count))}
        </PageHead>
        <Tabs current=AdminPage::Accounts />
        <ErrorLine error />
        <ul class="people">{rows}</ul>
    }
}

#[component]
fn AccountRow(
    account: Account,
    open: RwSignal<Option<(i64, Open)>>,
    error: RwSignal<Option<ApiError>>,
    version: RwSignal<u32>,
) -> impl IntoView {
    let i18n = use_i18n();
    let app = use_app();
    let id = account.id;
    let you = app.user_id() == Some(id);
    let name = account.display_name.clone();

    let update = move |update: UpdateAccount| {
        spawn_local(async move {
            match api::update_account(id, &update).await {
                Ok(_) => {
                    error.set(None);
                    version.update(|version| *version += 1);
                }
                Err(failure) => error.set(Some(failure)),
            }
        });
    };
    let reset = move |_| {
        spawn_local(async move {
            match api::create_password_reset(id).await {
                Ok(reset) => {
                    error.set(None);
                    open.set(Some((id, Open::Reset(reset))));
                }
                Err(failure) => error.set(Some(failure)),
            }
        });
    };
    let delete = move |_| {
        spawn_local(async move {
            match api::delete_account(id).await {
                Ok(()) => {
                    error.set(None);
                    open.set(None);
                    version.update(|version| *version += 1);
                }
                Err(failure) => error.set(Some(failure)),
            }
        });
    };

    let (is_admin, active) = (account.is_admin, account.active);
    let named = {
        let name = name.clone();
        move |action: String| t_string!(i18n, accounts.named, action, name = name.clone())
    };
    let admin_label = {
        let named = named.clone();
        move || {
            named(if is_admin {
                t_string!(i18n, accounts.remove_admin).to_owned()
            } else {
                t_string!(i18n, accounts.make_admin).to_owned()
            })
        }
    };
    let active_label = {
        let named = named.clone();
        move || {
            named(if active {
                t_string!(i18n, accounts.deactivate).to_owned()
            } else {
                t_string!(i18n, accounts.reactivate).to_owned()
            })
        }
    };
    let reset_label = {
        let named = named.clone();
        move || named(t_string!(i18n, accounts.reset).to_owned())
    };
    let delete_label = move || named(t_string!(i18n, accounts.delete).to_owned());

    let detail = {
        let name = name.clone();
        move || {
            let (open_id, what) = open.get()?;
            if open_id != id {
                return None;
            }
            let name = name.clone();
            Some(match what {
                Open::Reset(reset) => {
                    let date = day(app, reset.expires, date_locale(i18n.get_locale()));
                    view! {
                        <div class="people-detail">
                            <LinkBox link=link("reset-password", &reset.token)>
                                {t!(i18n, accounts.reset_made, <b> = <b />, name = name.clone(), date = date.clone())}
                            </LinkBox>
                        </div>
                    }
                    .into_any()
                }
                Open::Delete => view! {
                    <div class="people-detail form-confirm">
                        <p>{t!(i18n, accounts.delete_question, <b> = <b />, name = name.clone())}</p>
                        <p class="form-actions">
                            <button type="button" class="action" on:click=delete>
                                {t!(i18n, accounts.delete_confirm)}
                            </button>
                            <button type="button" class="action is-quiet" on:click=move |_| open.set(None)>
                                {t!(i18n, admin.keep)}
                            </button>
                        </p>
                    </div>
                }
                .into_any(),
            })
        }
    };

    let username = account.username.clone();
    let meta = move || {
        let username = username.clone();
        if active {
            t!(i18n, accounts.username, username).into_any()
        } else {
            t!(i18n, accounts.deactivated, username).into_any()
        }
    };
    let shown_name = if you {
        t_string!(i18n, accounts.you, name = name.clone()).to_owned()
    } else {
        name.clone()
    };

    view! {
        <li class="people-row" class:is-inactive=!active>
            <span class="people-who">
                <span>
                    <span class="people-name">{shown_name}</span>
                    {is_admin.then(|| view! { <span class="people-role">{t!(i18n, accounts.admin)}</span> })}
                </span>
                <span class="people-meta">{meta}</span>
            </span>
            <span class="people-actions">
                <button
                    type="button"
                    class="action"
                    aria-label=admin_label
                    on:click=move |_| update(UpdateAccount { is_admin: Some(!is_admin), active: None })
                >
                    {if is_admin { t!(i18n, accounts.remove_admin).into_any() } else { t!(i18n, accounts.make_admin).into_any() }}
                </button>
                // the admin doesn't lock themselves out
                {(!you).then(|| view! {
                    <button
                        type="button"
                        class="action"
                        aria-label=active_label
                        on:click=move |_| update(UpdateAccount { is_admin: None, active: Some(!active) })
                    >
                        {if active { t!(i18n, accounts.deactivate).into_any() } else { t!(i18n, accounts.reactivate).into_any() }}
                    </button>
                })}
                {active.then(|| view! {
                    <button type="button" class="action" aria-label=reset_label on:click=reset>
                        {t!(i18n, accounts.reset)}
                    </button>
                })}
                {(!you).then(|| view! {
                    <button
                        type="button"
                        class="action"
                        aria-label=delete_label
                        on:click=move |_| open.set(Some((id, Open::Delete)))
                    >
                        {t!(i18n, accounts.delete)}
                    </button>
                })}
            </span>
            {detail}
        </li>
    }
}

#[component]
fn Invitations() -> impl IntoView {
    let i18n = use_i18n();
    let version = RwSignal::new(0_u32);
    let invitations = LocalResource::new(move || {
        version.track();
        api::invitations()
    });
    // for the usernames of those who joined
    let accounts = LocalResource::new(move || {
        version.track();
        api::accounts()
    });
    let note = RwSignal::new(String::new());
    let created = RwSignal::new(None::<CreatedInvitation>);
    let error = RwSignal::new(None::<ApiError>);

    let create = move |event: SubmitEvent| {
        event.prevent_default();
        let text = note.get_untracked().trim().to_owned();
        let request = NewInvitation {
            note: (!text.is_empty()).then_some(text),
        };
        spawn_local(async move {
            match api::create_invitation(&request).await {
                Ok(invitation) => {
                    error.set(None);
                    created.set(Some(invitation));
                    note.set(String::new());
                    version.update(|version| *version += 1);
                }
                Err(failure) => error.set(Some(failure)),
            }
        });
    };

    let app = use_app();
    let made = move || {
        created.get().map(|created| {
            let date = day(
                app,
                created.invitation.expires,
                date_locale(i18n.get_locale()),
            );
            let line = match created.invitation.note.clone() {
                Some(name) => {
                    t!(i18n, invitations.made, <b> = <b />, name, date = date.clone()).into_any()
                }
                None => {
                    t!(i18n, invitations.made_no_note, <b> = <b />, date = date.clone()).into_any()
                }
            };
            view! { <LinkBox link=link("join", &created.token)>{line}</LinkBox> }
        })
    };
    let rows = move || {
        let accounts = accounts.get().and_then(Result::ok).unwrap_or_default();
        invitations.get().map(|result| match result {
            Ok(list) if list.is_empty() => {
                view! { <li class="people-row"><span class="people-meta">{t!(i18n, invitations.none)}</span></li> }
                    .into_any()
            }
            Ok(list) => list
                .into_iter()
                .map(|invitation| {
                    let username = invitation.user_id.and_then(|id| {
                        accounts
                            .iter()
                            .find(|account| account.id == id)
                            .map(|account| format!("@{}", account.username))
                    });
                    view! { <InvitationRow invitation username error version /> }
                })
                .collect_view()
                .into_any(),
            Err(_) => view! { <li><ServerError /></li> }.into_any(),
        })
    };

    view! {
        <PageHead title=Signal::derive(move || t_string!(i18n, admin.invitations).to_owned())>
            {t!(i18n, invitations.lede)}
        </PageHead>
        <Tabs current=AdminPage::Invitations />
        <form class="form" on:submit=create>
            <div class="form-field">
                <label class="form-label" for="invitation-note">{t!(i18n, invitations.note_label)}</label>
                <div class="form-row">
                    <input
                        class="form-input"
                        id="invitation-note"
                        type="text"
                        placeholder=move || t_string!(i18n, invitations.note_placeholder)
                        bind:value=note
                    />
                    <button type="submit" class="action">
                        <Icon name=IconName::Plus />
                        {t!(i18n, invitations.create)}
                    </button>
                </div>
                <span class="form-hint">{t!(i18n, invitations.note_hint)}</span>
            </div>
            <ErrorLine error />
        </form>
        {made}
        <ul class="people">{rows}</ul>
    }
}

#[component]
fn InvitationRow(
    invitation: Invitation,
    username: Option<String>,
    error: RwSignal<Option<ApiError>>,
    version: RwSignal<u32>,
) -> impl IntoView {
    let i18n = use_i18n();
    let app = use_app();
    let locale = date_locale(i18n.get_locale_untracked());
    let id = invitation.id;
    let made = day(app, invitation.created, locale);
    let date = day(app, invitation.expires, locale);
    let pending = invitation.state == LinkState::Pending;
    let note = invitation
        .note
        .clone()
        .unwrap_or_else(|| t_string!(i18n, invitations.no_note).to_owned());
    let state = match invitation.state {
        LinkState::Pending => t!(i18n, invitations.pending, <b> = <b />, date).into_any(),
        LinkState::Used => {
            let name = username.unwrap_or_default();
            t!(i18n, invitations.used, <b> = <b />, name).into_any()
        }
        LinkState::Expired => t!(i18n, invitations.expired, date).into_any(),
    };
    let meta = view! { {t!(i18n, invitations.made_on, made)}" · "{state} };
    let withdraw = move |_| {
        spawn_local(async move {
            match api::revoke_invitation(id).await {
                Ok(()) => {
                    error.set(None);
                    version.update(|version| *version += 1);
                }
                Err(failure) => error.set(Some(failure)),
            }
        });
    };
    let withdraw_label = {
        let name = note.clone();
        move || t_string!(i18n, invitations.withdraw_named, name = name.clone())
    };
    view! {
        <li class="people-row" class:is-inactive=!pending>
            <span class="people-who">
                <span class="people-name">{note}</span>
                <span class="people-meta">{meta}</span>
            </span>
            <span class="people-actions">
                {pending.then(|| view! {
                    <button type="button" class="action" aria-label=withdraw_label on:click=withdraw>
                        {t!(i18n, invitations.withdraw)}
                    </button>
                })}
            </span>
        </li>
    }
}

/// The weights every ranking on the server uses (P4, P5), as typed.
fn weights(pressure: &str, hard: &str, unblocking: &str) -> Option<RankingWeights> {
    Some(RankingWeights {
        deadline_pressure: parse_from(pressure)?,
        hard_deadline: parse_from(hard)?,
        unblocking: parse_from(unblocking)?,
    })
}

/// The weights a new server starts with.
const USUAL: RankingWeights = RankingWeights {
    deadline_pressure: 1.0,
    hard_deadline: 1.5,
    unblocking: 0.25,
};

#[component]
fn Ranking() -> impl IntoView {
    let i18n = use_i18n();
    let app = use_app();
    let loaded = LocalResource::new(api::ranking_weights);
    let pressure = RwSignal::new(String::new());
    let hard = RwSignal::new(String::new());
    let unblocking = RwSignal::new(String::new());
    let error = RwSignal::new(None::<ApiError>);
    let saved = RwSignal::new(false);
    let fill = move |weights: RankingWeights| {
        pressure.set(box_text(weights.deadline_pressure));
        hard.set(box_text(weights.hard_deadline));
        unblocking.set(box_text(weights.unblocking));
    };
    Effect::new(move || {
        if let Some(Ok(weights)) = loaded.get() {
            fill(weights);
        }
    });
    let typed = move || weights(&pressure.get(), &hard.get(), &unblocking.get());

    let save = move |event: SubmitEvent| {
        event.prevent_default();
        let Some(weights) = typed() else {
            return;
        };
        spawn_local(async move {
            match api::set_ranking_weights(&weights).await {
                Ok(weights) => {
                    error.set(None);
                    fill(weights);
                    saved.set(true);
                    app.tasks_changed();
                }
                Err(failure) => error.set(Some(failure)),
            }
        });
    };
    let usual = move |_| {
        fill(USUAL);
        saved.set(false);
    };
    let problem =
        |text: RwSignal<String>| Signal::derive(move || parse_from(&text.get()).is_none());
    let none = Signal::stored(String::new());
    let times = Signal::derive(move || t_string!(i18n, ranking_weights.times).to_owned());

    view! {
        <PageHead title=Signal::derive(move || t_string!(i18n, admin.ranking).to_owned())>
            {t!(i18n, ranking_weights.lede)}
        </PageHead>
        <Tabs current=AdminPage::Ranking />
        <form class="form" on:submit=save>
            <div class="settings-limits">
                <div class="settings-limit">
                    <span>{t!(i18n, ranking_weights.pressure)}</span>
                    <NumberBox
                        text=pressure
                        label=Signal::derive(move || t_string!(i18n, ranking_weights.pressure_label).to_owned())
                        suffix=times
                        problem=problem(pressure)
                        saved
                    />
                </div>
                <div class="settings-limit">
                    <span>{t!(i18n, ranking_weights.hard)}</span>
                    <NumberBox
                        text=hard
                        label=Signal::derive(move || t_string!(i18n, ranking_weights.hard_label).to_owned())
                        suffix=none
                        problem=problem(hard)
                        saved
                    />
                    <span>{t!(i18n, ranking_weights.hard_after)}</span>
                </div>
                <div class="settings-limit">
                    <span>{t!(i18n, ranking_weights.unblocking)}</span>
                    <NumberBox
                        text=unblocking
                        label=Signal::derive(move || t_string!(i18n, ranking_weights.unblocking_label).to_owned())
                        suffix=none
                        problem=problem(unblocking)
                        saved
                    />
                </div>
            </div>
            <span class="form-hint">{t!(i18n, ranking_weights.unblocking_hint)}</span>
            <Show when=move || loaded.get().is_some() && typed().is_none()>
                <p class="free-time-problem" role="alert">{t!(i18n, ranking_weights.problem, <b> = <b />)}</p>
            </Show>
            <ErrorLine error />
            <p class="form-message" role="status">
                {move || saved.get().then_some(t!(i18n, ranking_weights.saved))}
            </p>
            <p class="form-actions">
                <button type="submit" class="action">{t!(i18n, ranking_weights.save)}</button>
                <button type="button" class="action is-quiet" on:click=usual>
                    {t!(i18n, ranking_weights.usual)}
                </button>
            </p>
        </form>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn weights_are_read() {
        assert_eq!(
            weights("1", "1,5", " 0.25 "),
            Some(RankingWeights {
                deadline_pressure: 1.0,
                hard_deadline: 1.5,
                unblocking: 0.25,
            })
        );
        assert_eq!(weights("-1", "1.5", "0"), None);
        assert_eq!(weights("1", "", "0"), None);
    }
}
