//! Webhooks (A3): a user's own in Settings, a category's on its Sharing page for its owner, and
//! the server's under Admin; each at `/webhooks/:id`, with what it sends, its secret and its
//! deliveries, and new ones at `/webhooks/new`. Styles: `style/components/webhooks.css`.

use eventually_api::{
    DeliveryState, MAX_WEBHOOK_NAME_LENGTH, NewWebhook, UpdateWebhook, Webhook, WebhookDelivery,
    WebhookScope,
};
use jiff::Timestamp;
use leptos::ev::SubmitEvent;
use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos_router::NavigateOptions;
use leptos_router::hooks::{use_navigate, use_params_map, use_query_map};

use crate::api::{self, ApiError};
use crate::autosave::{Autosave, AutosaveForm};
use crate::components::{ErrorLine, Icon, IconName, PageHead, ServerError};
use crate::format;
use crate::i18n::{t, t_string, use_i18n};
use crate::pages::NotFoundPage;
use crate::state::{AppState, category_name, date_locale, use_app};
use crate::tree;

/// Whose webhooks a list shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Owner {
    /// The user's own.
    User,
    /// A category's, which only its owner sets up.
    Category(i64),
    /// The server's, which only an admin sets up.
    Server,
}

impl Owner {
    fn of(scope: WebhookScope) -> Self {
        match scope {
            WebhookScope::User { .. } => Self::User,
            WebhookScope::Category { category_id } => Self::Category(category_id),
            WebhookScope::Server { .. } => Self::Server,
        }
    }

    /// Where a new one is set up.
    fn new_href(self) -> String {
        match self {
            Self::User => "/webhooks/new".to_owned(),
            Self::Category(id) => format!("/webhooks/new?category={id}"),
            Self::Server => "/webhooks/new?server".to_owned(),
        }
    }

    /// Where its list is.
    fn back_href(self) -> String {
        match self {
            Self::User => "/settings#webhooks".to_owned(),
            Self::Category(id) => format!("/categories/{id}/sharing#webhooks"),
            Self::Server => "/admin/webhooks".to_owned(),
        }
    }
}

/// The kinds of change a webhook can be narrowed to, in two groups, each first with all of them.
const TASK_ACTIONS: &[&str] = &[
    "task.created",
    "task.updated",
    "task.moved",
    "task.completed",
    "task.rejected",
    "task.skipped",
    "task.reopened",
    "task.claimed",
    "task.checked_in",
    "task.deleted",
];
const CATEGORY_ACTIONS: &[&str] = &[
    "category.created",
    "category.renamed",
    "category.moved",
    "category.member_added",
    "category.member_removed",
    "category.owner_changed",
    "category.deleted",
];

/// What a kind of change is called in the form and the list.
fn action_name(i18n: leptos_i18n::I18nContext<crate::i18n::Locale>, action: &str) -> String {
    let name = match action {
        "task.*" => t_string!(i18n, webhooks.every_task),
        "category.*" => t_string!(i18n, webhooks.every_category),
        "task.created" => t_string!(i18n, webhooks.task_created),
        "task.updated" => t_string!(i18n, webhooks.task_updated),
        "task.moved" => t_string!(i18n, webhooks.task_moved),
        "task.completed" => t_string!(i18n, webhooks.task_completed),
        "task.rejected" => t_string!(i18n, webhooks.task_rejected),
        "task.skipped" => t_string!(i18n, webhooks.task_skipped),
        "task.reopened" => t_string!(i18n, webhooks.task_reopened),
        "task.claimed" => t_string!(i18n, webhooks.task_claimed),
        "task.checked_in" => t_string!(i18n, webhooks.task_checked_in),
        "task.deleted" => t_string!(i18n, webhooks.task_deleted),
        "category.created" => t_string!(i18n, webhooks.category_created),
        "category.renamed" => t_string!(i18n, webhooks.category_renamed),
        "category.moved" => t_string!(i18n, webhooks.category_moved),
        "category.member_added" => t_string!(i18n, webhooks.category_shared),
        "category.member_removed" => t_string!(i18n, webhooks.category_unshared),
        "category.owner_changed" => t_string!(i18n, webhooks.category_owner),
        "category.deleted" => t_string!(i18n, webhooks.category_deleted),
        _ => return action.to_owned(),
    };
    name.to_owned()
}

/// What a webhook sends, in a few words.
fn sends(i18n: leptos_i18n::I18nContext<crate::i18n::Locale>, actions: &[String]) -> String {
    if actions.is_empty() {
        return t_string!(i18n, webhooks.every_change).to_owned();
    }
    actions
        .iter()
        .map(|action| action_name(i18n, action))
        .collect::<Vec<_>>()
        .join(", ")
}

/// A moment the way the list and the deliveries show it: "Today 14:02", "Wed 28 Oct 09:15".
fn when(app: AppState, at: Timestamp, locale: &str) -> String {
    let zone = app.time_zone();
    let day = format::date(format::date_in(at, &zone), app.today(), locale);
    format!("{day} {}", format::time(at, &zone, locale))
}

/// The user's own webhooks, as a section of Settings.
#[component]
pub(crate) fn WebhooksSection() -> impl IntoView {
    let i18n = use_i18n();
    view! {
        <section class="form-section webhooks-section" id="webhooks">
            <h2 class="form-section-heading">{t!(i18n, webhooks.heading)}</h2>
            <p>{t!(i18n, webhooks.lede_user)}</p>
            <WebhookList owner=Owner::User />
        </section>
    }
}

/// A category's webhooks, as a section of its Sharing page for its owner.
#[component]
pub(crate) fn CategoryWebhooks(category_id: i64, name: String) -> impl IntoView {
    let i18n = use_i18n();
    view! {
        <section class="form-section webhooks-section" id="webhooks">
            <h2 class="form-section-heading">{t!(i18n, webhooks.heading)}</h2>
            <p>{t!(i18n, webhooks.lede_category, <b> = <b />, name)}</p>
            <WebhookList owner=Owner::Category(category_id) />
        </section>
    }
}

/// The server's webhooks, on their admin page.
#[component]
pub(crate) fn ServerWebhooks() -> impl IntoView {
    let i18n = use_i18n();
    view! {
        <section class="form-section webhooks-section" id="webhooks">
            <h2 class="form-section-heading">{t!(i18n, webhooks.server_heading)}</h2>
            <p>{t!(i18n, webhooks.lede_server)}</p>
            <WebhookList owner=Owner::Server />
        </section>
    }
}

/// The webhooks of one owner, each a row with what it sends and how its last delivery went,
/// then the way to add another.
#[component]
fn WebhookList(owner: Owner) -> impl IntoView {
    let i18n = use_i18n();
    let hooks = LocalResource::new(api::webhooks);
    let rows = move || match hooks.get() {
        None => None,
        Some(Err(_)) => Some(view! { <p class="people-empty"><ServerError /></p> }.into_any()),
        Some(Ok(hooks)) => {
            let hooks: Vec<Webhook> = hooks
                .into_iter()
                .filter(|hook| Owner::of(hook.scope) == owner)
                .collect();
            Some(if hooks.is_empty() {
                view! { <p class="people-empty">{t!(i18n, webhooks.none)}</p> }.into_any()
            } else {
                let rows = hooks
                    .into_iter()
                    .map(|hook| view! { <WebhookRow hook /> })
                    .collect_view();
                view! { <ul class="people webhooks" aria-label=move || t_string!(i18n, webhooks.heading)>{rows}</ul> }
                    .into_any()
            })
        }
    };
    let add = match owner {
        Owner::Server => t!(i18n, webhooks.add_server).into_any(),
        _ => t!(i18n, webhooks.add).into_any(),
    };
    view! {
        {rows}
        <p class="form-actions">
            <a class="action" href=owner.new_href()>
                <Icon name=IconName::Plus />
                {add}
            </a>
        </p>
    }
}

/// A webhook in a list: its name, address, what it sends and how its last delivery went.
#[component]
fn WebhookRow(hook: Webhook) -> impl IntoView {
    let i18n = use_i18n();
    let app = use_app();
    let locale = date_locale(i18n.get_locale_untracked());
    let what = sends(i18n, &hook.actions);
    let last = match &hook.last_delivery {
        _ if !hook.active => t!(i18n, webhooks.paused_line).into_any(),
        None => t!(i18n, webhooks.never_sent).into_any(),
        Some(delivery) => {
            let at = when(
                app,
                delivery.last_attempt.unwrap_or(delivery.created),
                locale,
            );
            match delivery.state {
                DeliveryState::Delivered => t!(i18n, webhooks.last_delivered, at).into_any(),
                DeliveryState::Pending => t!(i18n, webhooks.last_pending).into_any(),
                DeliveryState::Retrying => {
                    t!(i18n, webhooks.last_retrying, <b> = <b />, at).into_any()
                }
                DeliveryState::Failed => t!(i18n, webhooks.last_failed, <b> = <b />, at).into_any(),
            }
        }
    };
    let paused = (!hook.active).then(|| {
        view! { <span class="webhook-paused">{t!(i18n, webhooks.paused_tag)}</span> }
    });
    let name = hook.name.clone();
    view! {
        <li class="people-row">
            <span class="people-who">
                <span class="people-name">{hook.name}{paused}</span>
                <span class="people-meta webhook-url">{hook.url}</span>
                <span class="people-meta">{what}" · "{last}</span>
            </span>
            <span class="people-actions">
                <a
                    class="action"
                    href=format!("/webhooks/{}", hook.id)
                    aria-label=move || t_string!(i18n, webhooks.open_label, name = name.clone()).to_string()
                >
                    {t!(i18n, webhooks.open)}
                </a>
            </span>
        </li>
    }
}

/// What the form holds while it's typed in.
#[derive(Debug, Clone, Copy)]
struct Draft {
    name: RwSignal<String>,
    url: RwSignal<String>,
    /// Every change, or only the kinds in `actions`.
    every: RwSignal<bool>,
    actions: RwSignal<Vec<String>>,
}

impl Draft {
    fn new(hook: Option<&Webhook>) -> Self {
        Self {
            name: RwSignal::new(hook.map(|hook| hook.name.clone()).unwrap_or_default()),
            url: RwSignal::new(hook.map(|hook| hook.url.clone()).unwrap_or_default()),
            every: RwSignal::new(hook.is_none_or(|hook| hook.actions.is_empty())),
            actions: RwSignal::new(hook.map(|hook| hook.actions.clone()).unwrap_or_default()),
        }
    }

    /// The kinds to send, for the API: none for every change.
    fn chosen(self) -> Vec<String> {
        if self.every.get_untracked() {
            Vec::new()
        } else {
            self.actions.get_untracked()
        }
    }

    /// Whether "Only some" is chosen with nothing ticked.
    fn nothing_chosen(self) -> bool {
        !self.every.get() && self.actions.with(Vec::is_empty)
    }
}

/// Name, address and what it sends: the fields of a new webhook and of one being changed.
#[component]
fn WebhookFields(draft: Draft) -> impl IntoView {
    let i18n = use_i18n();
    view! {
        <div class="form-field">
            <label class="form-label" for="webhook-name">{t!(i18n, webhooks.name_label)}</label>
            <input
                class="form-input"
                id="webhook-name"
                maxlength=MAX_WEBHOOK_NAME_LENGTH
                required
                prop:value=draft.name
                on:input=move |event| draft.name.set(event_target_value(&event))
            />
            <span class="form-hint">{t!(i18n, webhooks.name_hint)}</span>
        </div>
        <div class="form-field">
            <label class="form-label" for="webhook-url">{t!(i18n, webhooks.url_label)}</label>
            <input
                class="form-input"
                id="webhook-url"
                type="url"
                required
                placeholder="https://"
                prop:value=draft.url
                on:input=move |event| draft.url.set(event_target_value(&event))
            />
            <span class="form-hint">{t!(i18n, webhooks.url_hint)}</span>
        </div>
        <fieldset class="form-options">
            <legend class="form-label">{t!(i18n, webhooks.sends_label)}</legend>
            <div class="form-options-row">
                <label class="form-option">
                    <input
                        type="radio"
                        name="webhook-sends"
                        prop:checked=move || draft.every.get()
                        on:change=move |_| draft.every.set(true)
                    />
                    {t!(i18n, webhooks.every_change)}
                </label>
                <label class="form-option">
                    <input
                        type="radio"
                        name="webhook-sends"
                        prop:checked=move || !draft.every.get()
                        on:change=move |_| draft.every.set(false)
                    />
                    {t!(i18n, webhooks.only_some)}
                </label>
            </div>
            <Show when=move || !draft.every.get()>
                <div class="webhook-kinds">
                    <KindGroup draft all="task.*" actions=TASK_ACTIONS />
                    <KindGroup draft all="category.*" actions=CATEGORY_ACTIONS />
                </div>
            </Show>
        </fieldset>
        <Show when=move || draft.nothing_chosen()>
            <p class="form-message" role="alert">{t!(i18n, webhooks.nothing_chosen, <b> = <b />)}</p>
        </Show>
    }
}

/// A kind of thing's changes: all of them, or the ones ticked.
#[component]
fn KindGroup(draft: Draft, all: &'static str, actions: &'static [&'static str]) -> impl IntoView {
    let i18n = use_i18n();
    let has = move |action: &str| {
        draft
            .actions
            .with(|chosen| chosen.iter().any(|a| a == action))
    };
    let toggle = move |action: &'static str, on: bool| {
        draft.actions.update(|chosen| {
            chosen.retain(|a| a != action);
            if on {
                chosen.push(action.to_owned());
            }
        });
    };
    let every = move || has(all);
    let boxes = actions
        .iter()
        .map(|&action| {
            view! {
                <label class="form-choice">
                    <input
                        type="checkbox"
                        prop:checked=move || every() || has(action)
                        disabled=every
                        on:change=move |event| toggle(action, event_target_checked(&event))
                    />
                    {action_name(i18n, action)}
                </label>
            }
        })
        .collect_view();
    view! {
        <div class="webhook-kind">
            <label class="form-choice webhook-kind-all">
                <input
                    type="checkbox"
                    prop:checked=every
                    on:change=move |event| {
                        let on = event_target_checked(&event);
                        // all of them stand for each of them
                        if on {
                            draft.actions.update(|chosen| chosen.retain(|a| !actions.contains(&a.as_str())));
                        }
                        toggle(all, on);
                    }
                />
                {action_name(i18n, all)}
            </label>
            <div class="webhook-kind-group">{boxes}</div>
        </div>
    }
}

/// Setting up a webhook, at `/webhooks/new`: the user's own, `?category=` a category's, or
/// `?server` the server's.
#[component]
pub(crate) fn NewWebhookPage() -> impl IntoView {
    let i18n = use_i18n();
    let app = use_app();
    let query = use_query_map();
    let navigate = use_navigate();
    let owner = Memo::new(move |_| {
        let query = query.read();
        if let Some(id) = query.get("category").and_then(|id| id.parse().ok()) {
            Owner::Category(id)
        } else if query.get("server").is_some() {
            Owner::Server
        } else {
            Owner::User
        }
    });
    let draft = Draft::new(None);
    let from = RwSignal::new(None::<i64>);
    let by = RwSignal::new(None::<i64>);
    let error = RwSignal::new(None::<ApiError>);

    let save = move |event: SubmitEvent| {
        event.prevent_default();
        if draft.nothing_chosen() {
            return;
        }
        let scope = match owner.get_untracked() {
            Owner::User => WebhookScope::User {
                category_id: from.get_untracked(),
            },
            Owner::Category(category_id) => WebhookScope::Category { category_id },
            Owner::Server => WebhookScope::Server {
                category_id: from.get_untracked(),
                user_id: by.get_untracked(),
            },
        };
        let new = NewWebhook {
            name: draft.name.get_untracked().trim().to_owned(),
            url: draft.url.get_untracked().trim().to_owned(),
            scope,
            actions: draft.chosen(),
        };
        let navigate = navigate.clone();
        spawn_local(async move {
            match api::create_webhook(&new).await {
                Ok(created) => {
                    // shown once, on the page it opens
                    app.webhook_secret
                        .set(Some((created.webhook.id, created.secret)));
                    navigate(
                        &format!("/webhooks/{}", created.webhook.id),
                        NavigateOptions::default(),
                    );
                }
                Err(failure) => error.set(Some(failure)),
            }
        });
    };

    view! {
        <PageHead title=Signal::derive(move || t_string!(i18n, webhooks.new_title).to_owned())>
            {move || view! { <Whose owner=owner.get() /> }}
        </PageHead>
        <form class="form" on:submit=save>
            <WebhookFields draft />
            {move || match owner.get() {
                Owner::Category(_) => None,
                Owner::User => Some(view! { <FromField from user=true /> }.into_any()),
                Owner::Server => Some(view! { <FromField from user=false /> <ByField by /> }.into_any()),
            }}
            <ErrorLine error />
            <p class="form-actions">
                <button type="submit" class="action">{t!(i18n, webhooks.create)}</button>
                <a class="action is-quiet" href=move || owner.get().back_href()>
                    {t!(i18n, webhooks.cancel)}
                </a>
            </p>
        </form>
    }
}

/// The line under the title: whose webhook it is, what that means, and the way back.
#[component]
fn Whose(owner: Owner) -> impl IntoView {
    let i18n = use_i18n();
    let app = use_app();
    let back = owner.back_href();
    match owner {
        Owner::User => {
            t!(i18n, webhooks.whose_user, <a> = <a class="action" href=back.clone() />).into_any()
        }
        Owner::Category(id) => {
            let name = app
                .category(id)
                .map(|c| category_name(&c))
                .unwrap_or_default();
            t!(i18n, webhooks.whose_category, <b> = <b />, <a> = <a class="action" href=back.clone() />, name)
                .into_any()
        }
        Owner::Server => {
            t!(i18n, webhooks.whose_server, <a> = <a class="action" href=back.clone() />).into_any()
        }
    }
}

/// Only the changes in one category and those in it.
#[component]
fn FromField(from: RwSignal<Option<i64>>, user: bool) -> impl IntoView {
    let i18n = use_i18n();
    let app = use_app();
    let options = move || {
        tree::tree(&app.category_list())
            .into_iter()
            .map(|node| {
                let id = node.category.id;
                let indent = "\u{2003}".repeat(node.depth);
                view! { <option value=id.to_string()>{indent}{category_name(&node.category)}</option> }
            })
            .collect_view()
    };
    view! {
        <div class="form-field">
            <label class="form-label" for="webhook-from">{t!(i18n, webhooks.from_label)}</label>
            <select
                class="form-input"
                id="webhook-from"
                on:change=move |event| from.set(event_target_value(&event).parse().ok())
            >
                <option value="">{t!(i18n, webhooks.from_everywhere)}</option>
                {options}
            </select>
            {user.then(|| view! { <span class="form-hint">{t!(i18n, webhooks.from_hint)}</span> })}
        </div>
    }
}

/// Only the changes one person makes; for the server's webhooks.
#[component]
fn ByField(by: RwSignal<Option<i64>>) -> impl IntoView {
    let i18n = use_i18n();
    let accounts = LocalResource::new(api::accounts);
    let options = move || {
        accounts
            .get()
            .and_then(Result::ok)
            .unwrap_or_default()
            .into_iter()
            .map(|account| view! { <option value=account.id.to_string()>{account.display_name}</option> })
            .collect_view()
    };
    view! {
        <div class="form-field">
            <label class="form-label" for="webhook-by">{t!(i18n, webhooks.by_label)}</label>
            <select
                class="form-input"
                id="webhook-by"
                on:change=move |event| by.set(event_target_value(&event).parse().ok())
            >
                <option value="">{t!(i18n, webhooks.by_anyone)}</option>
                {options}
            </select>
        </div>
    }
}

/// A webhook, at `/webhooks/:id`.
#[component]
pub(crate) fn WebhookPage() -> impl IntoView {
    let params = use_params_map();
    let id = Memo::new(move |_| {
        params
            .read()
            .get("id")
            .and_then(|id| id.parse::<i64>().ok())
    });
    let hook = LocalResource::new(move || {
        let id = id.get();
        async move {
            match id {
                Some(id) => api::webhook(id).await.map(Some),
                None => Ok(None),
            }
        }
    });
    move || match hook.get() {
        None => None,
        Some(Ok(Some(hook))) => Some(view! { <WebhookEditor hook /> }.into_any()),
        Some(Err(error)) if error.status == 0 => Some(
            view! {
                <PageHead title=Signal::stored(String::new())>
                    <ServerError />
                </PageHead>
            }
            .into_any(),
        ),
        Some(_) => Some(view! { <NotFoundPage /> }.into_any()),
    }
}

#[component]
fn WebhookEditor(hook: Webhook) -> impl IntoView {
    let i18n = use_i18n();
    let id = hook.id;
    let owner = Owner::of(hook.scope);
    let title = RwSignal::new(hook.name.clone());
    let draft = Draft::new(Some(&hook));
    let active = RwSignal::new(hook.active);
    let error = RwSignal::new(None::<ApiError>);
    let saved = RwSignal::new(false);
    // a test or a change of what it sends shows in the deliveries
    let deliveries_version = RwSignal::new(0_u64);

    let autosave = Autosave::new(
        move || {
            if draft.nothing_chosen() {
                return None;
            }
            Some(UpdateWebhook {
                name: Some(draft.name.get_untracked().trim().to_owned()),
                url: Some(draft.url.get_untracked().trim().to_owned()),
                actions: Some(draft.chosen()),
                active: Some(active.get_untracked()),
            })
        },
        move |update: UpdateWebhook| async move {
            match api::update_webhook(id, &update).await {
                Ok(hook) => {
                    error.set(None);
                    title.set(hook.name);
                    saved.set(true);
                    true
                }
                Err(failure) => {
                    saved.set(false);
                    error.set(Some(failure));
                    false
                }
            }
        },
    );

    view! {
        <PageHead title=title>
            <Whose owner />
        </PageHead>
        <FreshSecret id />
        <AutosaveForm autosave on:input=move |_| saved.set(false)>
            <WebhookFields draft />
            <Narrowed scope=hook.scope />
            <label class="form-choice">
                <input
                    type="checkbox"
                    prop:checked=move || !active.get()
                    on:change=move |event| active.set(!event_target_checked(&event))
                />
                {t!(i18n, webhooks.paused_choice, <b> = <b />)}
            </label>
            <ErrorLine error />
            <p class="form-message" role="status">
                {move || saved.get().then(|| t!(i18n, webhooks.saved, <b> = <b />))}
            </p>
        </AutosaveForm>
        <Deliveries id version=deliveries_version />
        <Signing id />
        <Deleting id owner />
    }
}

/// Which category or person a webhook was narrowed to when it was set up, which stays.
#[component]
fn Narrowed(scope: WebhookScope) -> impl IntoView {
    let i18n = use_i18n();
    let app = use_app();
    let (category, person) = match scope {
        WebhookScope::User { category_id } => (category_id, None),
        WebhookScope::Server {
            category_id,
            user_id,
        } => (category_id, user_id),
        WebhookScope::Category { .. } => (None, None),
    };
    let category = category.map(|id| {
        let name = app.category(id).map_or_else(
            || t_string!(i18n, webhooks.hidden_category).to_owned(),
            |c| category_name(&c),
        );
        view! { <p class="form-hint">{t!(i18n, webhooks.from_line, <b> = <b />, name)}</p> }
    });
    let person = person.map(|id| {
        let name = app.person_name(id).unwrap_or_else(|| format!("#{id}"));
        view! { <p class="form-hint">{t!(i18n, webhooks.by_line, <b> = <b />, name)}</p> }
    });
    view! { {category}{person} }
}

/// The secret of a webhook just set up or given a new one, until the page is left.
#[component]
fn FreshSecret(id: i64) -> impl IntoView {
    let app = use_app();
    on_cleanup(move || app.webhook_secret.set(None));
    move || {
        app.webhook_secret
            .get()
            .filter(|(hook, _)| *hook == id)
            .map(|(_, secret)| view! { <SecretBox secret /> })
    }
}

/// A secret to copy now, since it isn't shown again.
#[component]
fn SecretBox(secret: String) -> impl IntoView {
    let i18n = use_i18n();
    let copied = RwSignal::new(false);
    let copy = {
        let secret = secret.clone();
        move |_| {
            // the promise only says whether the browser allowed it; the field can be copied too
            let _ = window().navigator().clipboard().write_text(&secret);
            copied.set(true);
        }
    };
    view! {
        <div class="webhook-secret" role="status">
            <p>{t!(i18n, webhooks.secret_line, <b> = <b />, <code> = <code />)}</p>
            <div class="link-box-row">
                <input
                    class="form-input"
                    readonly
                    aria-label=move || t_string!(i18n, webhooks.secret_label)
                    prop:value=secret
                    on:focus=move |event| {
                        let input: web_sys::HtmlInputElement = event_target(&event);
                        input.select();
                    }
                />
                <button type="button" class="action" on:click=copy>
                    {move || if copied.get() {
                        t!(i18n, webhooks.copied).into_any()
                    } else {
                        t!(i18n, webhooks.copy).into_any()
                    }}
                </button>
            </div>
        </div>
    }
}

/// The webhook's latest deliveries, and a test to send.
#[component]
fn Deliveries(id: i64, version: RwSignal<u64>) -> impl IntoView {
    let i18n = use_i18n();
    let deliveries = LocalResource::new(move || {
        version.track();
        api::webhook_deliveries(id)
    });
    let tested = RwSignal::new(false);
    let error = RwSignal::new(None::<ApiError>);
    let test = move |_| {
        spawn_local(async move {
            match api::test_webhook(id).await {
                Ok(_) => {
                    error.set(None);
                    tested.set(true);
                    version.update(|version| *version += 1);
                }
                Err(failure) => error.set(Some(failure)),
            }
        });
    };
    let list = move || match deliveries.get() {
        None => None,
        Some(Err(_)) => Some(view! { <p class="people-empty"><ServerError /></p> }.into_any()),
        Some(Ok(list)) if list.is_empty() => {
            Some(view! { <p class="people-empty">{t!(i18n, webhooks.nothing_sent)}</p> }.into_any())
        }
        Some(Ok(list)) => {
            let rows = list
                .into_iter()
                .map(|delivery| view! { <DeliveryRow delivery /> })
                .collect_view();
            Some(view! { <ul class="deliveries">{rows}</ul> }.into_any())
        }
    };
    view! {
        <section class="form-section webhooks-section">
            <h2 class="form-section-heading">{t!(i18n, webhooks.deliveries_heading)}</h2>
            <p>{t!(i18n, webhooks.deliveries_lede)}</p>
            <div class="push-test">
                <button type="button" class="action" on:click=test>{t!(i18n, webhooks.test)}</button>
                <p role="status">
                    {move || if tested.get() {
                        t!(i18n, webhooks.tested, <b> = <b />).into_any()
                    } else {
                        t!(i18n, webhooks.test_hint).into_any()
                    }}
                </p>
            </div>
            <ErrorLine error />
            {list}
        </section>
    }
}

/// A delivery: what became of it, which change it was, when, and why it failed if it did.
#[component]
fn DeliveryRow(delivery: WebhookDelivery) -> impl IntoView {
    let i18n = use_i18n();
    let app = use_app();
    let locale = date_locale(i18n.get_locale_untracked());
    let at = when(
        app,
        delivery.last_attempt.unwrap_or(delivery.created),
        locale,
    );
    let (class, state) = match delivery.state {
        DeliveryState::Pending => ("delivery-state", t_string!(i18n, webhooks.state_pending)),
        DeliveryState::Delivered => ("delivery-state", t_string!(i18n, webhooks.state_delivered)),
        DeliveryState::Retrying => (
            "delivery-state is-retrying",
            t_string!(i18n, webhooks.state_retrying),
        ),
        DeliveryState::Failed => (
            "delivery-state is-failed",
            t_string!(i18n, webhooks.state_failed),
        ),
    };
    let problem = delivery
        .status_code
        .map(|code| code.to_string())
        .or(delivery.error.clone())
        .unwrap_or_default();
    let count = delivery.attempts;
    let detail = match delivery.state {
        DeliveryState::Pending => t!(i18n, webhooks.detail_pending).into_any(),
        DeliveryState::Delivered => t!(
            i18n,
            webhooks.detail_delivered,
            problem,
            count = move || count
        )
        .into_any(),
        DeliveryState::Retrying => {
            t!(i18n, webhooks.detail_retrying, <b> = <b />, problem, count = move || count)
                .into_any()
        }
        DeliveryState::Failed => {
            t!(i18n, webhooks.detail_failed, <b> = <b />, problem, count = move || count).into_any()
        }
    };
    view! {
        <li class="delivery">
            <span class=class>{state}</span>
            <span class="delivery-what">{delivery.action}</span>
            <span class="delivery-when">{at}</span>
            <span class="delivery-detail">{detail}</span>
        </li>
    }
}

/// A new secret, which asks first since the old one stops working.
#[component]
fn Signing(id: i64) -> impl IntoView {
    let i18n = use_i18n();
    let app = use_app();
    let asking = RwSignal::new(false);
    let error = RwSignal::new(None::<ApiError>);
    let renew = move |_| {
        spawn_local(async move {
            match api::new_webhook_secret(id).await {
                Ok(secret) => {
                    error.set(None);
                    asking.set(false);
                    app.webhook_secret.set(Some((id, secret.secret)));
                    window().scroll_to_with_x_and_y(0.0, 0.0);
                }
                Err(failure) => error.set(Some(failure)),
            }
        });
    };
    view! {
        <section class="form-section webhooks-section">
            <h2 class="form-section-heading">{t!(i18n, webhooks.signing_heading)}</h2>
            <p>{t!(i18n, webhooks.signing_lede)}</p>
            <div class="form-confirm">
                <Show when=move || asking.get()>
                    <p>{t!(i18n, webhooks.renew_question, <b> = <b />)}</p>
                </Show>
                <p class="form-actions">
                    <button
                        type="button"
                        class="action"
                        on:click=move |event| if asking.get_untracked() { renew(event) } else { asking.set(true) }
                    >
                        {t!(i18n, webhooks.renew)}
                    </button>
                    <Show when=move || asking.get()>
                        <button type="button" class="action is-quiet" on:click=move |_| asking.set(false)>
                            {t!(i18n, webhooks.keep)}
                        </button>
                    </Show>
                </p>
            </div>
            <ErrorLine error />
        </section>
    }
}

/// Deleting the webhook, which asks first.
#[component]
fn Deleting(id: i64, owner: Owner) -> impl IntoView {
    let i18n = use_i18n();
    let navigate = use_navigate();
    let asking = RwSignal::new(false);
    let error = RwSignal::new(None::<ApiError>);
    let delete = move || {
        let navigate = navigate.clone();
        spawn_local(async move {
            match api::delete_webhook(id).await {
                Ok(()) => navigate(&owner.back_href(), NavigateOptions::default()),
                Err(failure) => error.set(Some(failure)),
            }
        });
    };
    view! {
        <section class="form-section webhooks-section">
            <h2 class="form-section-heading">{t!(i18n, webhooks.deleting_heading)}</h2>
            <div class="form-confirm">
                <Show when=move || asking.get()>
                    <p>{t!(i18n, webhooks.delete_question, <b> = <b />)}</p>
                </Show>
                <p class="form-actions">
                    <button
                        type="button"
                        class="action"
                        on:click=move |_| if asking.get_untracked() { delete() } else { asking.set(true) }
                    >
                        {t!(i18n, webhooks.delete)}
                    </button>
                    <Show when=move || asking.get()>
                        <button type="button" class="action is-quiet" on:click=move |_| asking.set(false)>
                            {t!(i18n, webhooks.keep)}
                        </button>
                    </Show>
                </p>
            </div>
            <ErrorLine error />
        </section>
    }
}
