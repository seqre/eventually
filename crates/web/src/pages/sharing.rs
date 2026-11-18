//! A category's sharing, at `/categories/{id}/sharing` (S4, S5, S7): who it is shared with and
//! in what role, adding and removing members, handing it over and leaving. Everyone in the
//! category sees it; only the owner changes who is in it. Styles: `style/components/people.css`.

use eventually_api::{Category, ExistingTasks, Handover, Member, NewMember, Role, TaskStateFilter};
use leptos::ev::SubmitEvent;
use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos_router::NavigateOptions;
use leptos_router::hooks::{use_navigate, use_params_map};

use crate::api::{self, ApiError};
use crate::components::{ErrorLine, Icon, IconName, PageHead, ServerError};
use crate::family::Family;
use crate::format;
use crate::i18n::{t, t_string, use_i18n};
use crate::pages::NotFoundPage;
use crate::pages::category_notifications::YourNotifications;
use crate::pages::webhooks::CategoryWebhooks;
use crate::state::{AppState, category_name, category_url, date_locale, use_app};
use crate::words;

#[component]
pub(crate) fn SharingPage() -> impl IntoView {
    let app = use_app();
    let params = use_params_map();
    let category = Memo::new(move |_| {
        let id = params.read().get("id")?.parse().ok()?;
        app.category(id)
    });
    // kept here, since the page below is drawn again when sharing changes the category
    let done = RwSignal::new(None::<Done>);
    move || match (app.categories.get(), category.get()) {
        (None, _) => None,
        (Some(_), Some(category)) => Some(view! { <Sharing category done /> }.into_any()),
        (Some(_), None) => Some(view! { <NotFoundPage /> }.into_any()),
    }
}

/// A question waiting for an answer under a member, or under Leaving.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Asking {
    Handover(i64),
    Remove(i64),
    Leave,
}

/// The change just made, said in the status line.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Done {
    Added(String),
    HandedOver(String),
}

/// What the page shows and does, shared by its parts.
#[derive(Clone, Copy)]
struct Page {
    id: i64,
    owner: bool,
    members: LocalResource<Result<Vec<Member>, ApiError>>,
    version: RwSignal<u32>,
    asking: RwSignal<Option<Asking>>,
    error: RwSignal<Option<ApiError>>,
    done: RwSignal<Option<Done>>,
    app: AppState,
}

impl Page {
    fn members(&self) -> Vec<Member> {
        self.members.get().and_then(Result::ok).unwrap_or_default()
    }

    /// The members shared with through a category this one is in: then it isn't the topmost
    /// shared category, which handing over and leaving as owner need.
    fn inherited_from(&self) -> Option<i64> {
        self.members()
            .into_iter()
            .find(|member| member.role == Role::Editor && member.shared_on != self.id)
            .map(|member| member.shared_on)
    }

    /// After a change to who is in it: the members, the categories and the tasks change too.
    fn changed(&self) {
        self.error.set(None);
        self.asking.set(None);
        self.version.update(|version| *version += 1);
        self.app.categories_changed();
        self.app.tasks_changed();
    }
}

#[component]
fn Sharing(category: Category, done: RwSignal<Option<Done>>) -> impl IntoView {
    let i18n = use_i18n();
    let app = use_app();
    let id = category.id;
    let version = RwSignal::new(0_u32);
    let members = LocalResource::new(move || {
        version.track();
        api::members(id)
    });
    let page = Page {
        id,
        owner: category.role == Role::Owner,
        members,
        version,
        asking: RwSignal::new(None),
        error: RwSignal::new(None),
        done,
        app,
    };
    let name = category_name(&category);

    let lede = {
        let name = name.clone();
        move || {
            let members = page.members.get()?.ok()?;
            let editors: Vec<String> = members
                .iter()
                .filter(|member| member.role == Role::Editor)
                .map(|member| member.display_name.clone())
                .collect();
            Some(if category.is_inbox {
                t!(i18n, sharing.inbox).into_any()
            } else if !page.owner {
                let owner = members
                    .iter()
                    .find(|member| member.role == Role::Owner)
                    .map(|member| member.display_name.clone())
                    .unwrap_or_default();
                t!(i18n, sharing.lede_editor, <b> = <b />, name = owner).into_any()
            } else if let Some(parent) = page.inherited_from() {
                let parent = app
                    .category(parent)
                    .map(|c| category_name(&c))
                    .unwrap_or_default();
                t!(i18n, sharing.lede_inside, <b> = <b />, parent).into_any()
            } else if editors.is_empty() {
                t!(i18n, sharing.lede_private, name = name.clone()).into_any()
            } else {
                let names = words::people(i18n, &editors);
                t!(i18n, sharing.lede_owner, <b> = <b />, names).into_any()
            })
        }
    };
    let unreachable = move || matches!(page.members.get(), Some(Err(_)));
    let back = {
        let name = name.clone();
        move || t_string!(i18n, sharing.back, name = name.clone())
    };

    view! {
        <PageHead title=Signal::stored(name.clone())>
            {lede}
            {move || unreachable().then(|| view! { <ServerError /> })}
        </PageHead>
        <div class="page-head-controls">
            <a class="action" href=category_url(&category)>{back}</a>
        </div>
        <p class="form-message" role="status">
            {move || page.done.get().map(|done| match done {
                Done::Added(name) => t!(i18n, sharing.added, <b> = <b />, name).into_any(),
                Done::HandedOver(name) => t!(i18n, sharing.handed_over, <b> = <b />, name).into_any(),
            })}
        </p>
        <ErrorLine error=page.error />
        {(!category.is_inbox).then(|| view! {
            <ul class="people" aria-label=move || t_string!(i18n, sharing.members_label)>
                {move || page.members().into_iter().map(|member| view! { <MemberRow member page /> }).collect_view()}
            </ul>
        })}
        {(page.owner && !category.is_inbox).then(|| view! { <AddMember category=category.clone() page /> })}
        {(page.owner && !category.is_inbox).then(|| view! { <CategoryWebhooks category_id=id name=name.clone() /> })}
        // only once it's shared: a private category notifies nobody
        {move || {
            app.category(id)
                .filter(|category| category.shared && !category.is_inbox)
                .map(|category| view! { <YourNotifications category /> })
        }}
        {(!category.is_inbox).then(|| view! { <Leaving name=name.clone() page /> })}
    }
}

#[component]
fn MemberRow(member: Member, page: Page) -> impl IntoView {
    let i18n = use_i18n();
    let app = page.app;
    let locale = date_locale(i18n.get_locale_untracked());
    let user_id = member.user_id;
    let you = app.user_id() == Some(user_id);
    let direct = member.role == Role::Owner || member.shared_on == page.id;
    let name = member.display_name.clone();
    let shown_name = if you {
        t_string!(i18n, sharing.you, name = name.clone()).to_string()
    } else {
        name.clone()
    };
    let role = match member.role {
        Role::Owner => t!(i18n, sharing.owner).into_any(),
        Role::Editor => t!(i18n, sharing.editor).into_any(),
    };
    let username = member.username.clone();
    let meta = if direct {
        let date = format::date(app.date_of(member.joined), app.today(), locale);
        view! { {t!(i18n, sharing.username, username)}" · "{t!(i18n, sharing.since, date)} }
            .into_any()
    } else {
        let through = app
            .category(member.shared_on)
            .map(|c| category_name(&c))
            .unwrap_or_default();
        view! {
            {t!(i18n, sharing.username, username)}" · "{t!(i18n, sharing.through, <b> = <b />, name = through)}
        }
        .into_any()
    };

    let editor = member.role == Role::Editor;
    let shared_on = member.shared_on;
    let actions = {
        let name = name.clone();
        move || {
            if !(page.owner && editor) {
                return None;
            }
            if !direct {
                let there = app
                    .category(shared_on)
                    .map(|c| category_name(&c))
                    .unwrap_or_default();
                return Some(
                    view! {
                        <a class="action" href=format!("/categories/{shared_on}/sharing")>
                            {t!(i18n, sharing.there, name = there)}
                        </a>
                    }
                    .into_any(),
                );
            }
            // a category inside a shared one goes with it, so only the topmost is handed over
            let topmost = page.inherited_from().is_none();
            let make_owner = {
                let name = name.clone();
                move || t_string!(i18n, sharing.make_owner_named, name = name.clone())
            };
            let remove = {
                let name = name.clone();
                move || t_string!(i18n, sharing.remove_named, name = name.clone())
            };
            Some(
                view! {
                    {topmost.then(|| view! {
                        <button
                            type="button"
                            class="action"
                            aria-label=make_owner
                            on:click=move |_| page.asking.set(Some(Asking::Handover(user_id)))
                        >
                            {t!(i18n, sharing.make_owner)}
                        </button>
                    })}
                    <button
                        type="button"
                        class="action"
                        aria-label=remove
                        on:click=move |_| page.asking.set(Some(Asking::Remove(user_id)))
                    >
                        {t!(i18n, sharing.remove)}
                    </button>
                }
                .into_any(),
            )
        }
    };

    let category = app
        .category(page.id)
        .map(|c| category_name(&c))
        .unwrap_or_default();
    let question = move || {
        let asking = page.asking.get()?;
        let name = name.clone();
        let category = category.clone();
        let (question, confirm, run): (AnyView, AnyView, Callback<()>) = match asking {
            Asking::Handover(asked) if asked == user_id => (
                t!(i18n, sharing.handover_question, <b> = <b />, name = name.clone(), category)
                    .into_any(),
                t!(i18n, sharing.handover_confirm).into_any(),
                Callback::new(move |()| {
                    let request = Handover { user_id };
                    let done = Done::HandedOver(name.clone());
                    spawn_local(async move {
                        match api::hand_over(page.id, &request).await {
                            Ok(_) => {
                                page.done.set(Some(done));
                                page.changed();
                            }
                            Err(failure) => page.error.set(Some(failure)),
                        }
                    });
                }),
            ),
            Asking::Remove(asked) if asked == user_id => (
                t!(i18n, sharing.remove_question, <b> = <b />, name = name.clone(), category)
                    .into_any(),
                t!(i18n, sharing.remove_confirm).into_any(),
                Callback::new(move |()| {
                    spawn_local(async move {
                        match api::remove_member(page.id, user_id).await {
                            Ok(()) => {
                                page.done.set(None);
                                page.changed();
                            }
                            Err(failure) => page.error.set(Some(failure)),
                        }
                    });
                }),
            ),
            _ => return None,
        };
        Some(view! {
            <div class="people-detail form-confirm">
                <p>{question}</p>
                <p class="form-actions">
                    <button type="button" class="action" on:click=move |_| run.run(())>{confirm}</button>
                    <button type="button" class="action is-quiet" on:click=move |_| page.asking.set(None)>
                        {t!(i18n, sharing.keep)}
                    </button>
                </p>
            </div>
        })
    };

    view! {
        <li class="people-row">
            <span class="people-who">
                <span>
                    <span class="people-name">{shown_name}</span>
                    <span class="people-role">{role}</span>
                </span>
                <span class="people-meta">{meta}</span>
            </span>
            <span class="people-actions">{actions}</span>
            {question}
        </li>
    }
}

/// Sharing the category with someone else, by username. The first share asks who the open tasks
/// already in it are for (S6).
#[component]
fn AddMember(category: Category, page: Page) -> impl IntoView {
    let i18n = use_i18n();
    let id = category.id;
    let name = category_name(&category);
    let username = RwSignal::new(String::new());
    let existing = RwSignal::new(ExistingTasks::Owner);
    let error = RwSignal::new(None::<ApiError>);
    // the open tasks, at any depth, that the first share asks about
    let open_tasks = LocalResource::new(move || {
        page.version.track();
        async move {
            api::category_tasks(id, TaskStateFilter::Open, true, true)
                .await
                .map(|tasks| Family::of(tasks).roots.len())
        }
    });
    let shared = move || {
        page.app
            .category(id)
            .is_some_and(|category| category.shared)
    };
    let asks = move || !shared() && open_tasks.get().and_then(Result::ok).unwrap_or(0) > 0;

    let add = move |event: SubmitEvent| {
        event.prevent_default();
        let request = NewMember {
            username: username.get_untracked().trim().to_owned(),
            existing_tasks: (!shared()).then(|| existing.get_untracked()),
        };
        spawn_local(async move {
            match api::add_member(id, &request).await {
                Ok(member) => {
                    error.set(None);
                    username.set(String::new());
                    page.done.set(Some(Done::Added(member.display_name)));
                    page.changed();
                }
                Err(failure) => error.set(Some(failure)),
            }
        });
    };
    let hint = {
        let name = name.clone();
        move || t!(i18n, sharing.add_hint, name = name.clone())
    };
    let question = {
        let name = name.clone();
        move || {
            let count = open_tasks.get().and_then(Result::ok).unwrap_or(0);
            let name = name.clone();
            t!(i18n, sharing.existing, <b> = <b />, name, count = move || count)
        }
    };
    let choice = move |value: ExistingTasks| {
        view! {
            <label class="form-choice">
                <input
                    type="radio"
                    name="existing-tasks"
                    prop:checked=move || existing.get() == value
                    on:change=move |_| existing.set(value)
                />
                {match value {
                    ExistingTasks::Owner => t!(i18n, sharing.existing_mine).into_any(),
                    ExistingTasks::Unassigned => t!(i18n, sharing.existing_unassigned).into_any(),
                }}
            </label>
        }
    };

    view! {
        <form class="form" on:submit=add>
            <div class="form-field" class:is-problem=move || error.with(Option::is_some)>
                <label class="form-label" for="share-with">{t!(i18n, sharing.add_label)}</label>
                <input
                    class="form-input"
                    id="share-with"
                    type="text"
                    autocapitalize="none"
                    autocomplete="off"
                    required
                    aria-invalid=move || error.with(Option::is_some).to_string()
                    aria-describedby="share-with-problem"
                    placeholder=move || t_string!(i18n, sharing.add_placeholder)
                    bind:value=username
                />
                <span class="form-hint">{hint}</span>
            </div>
            <Show when=asks>
                <fieldset class="form-choices">
                    <legend>{question.clone()}</legend>
                    {choice(ExistingTasks::Owner)}
                    {choice(ExistingTasks::Unassigned)}
                    <span class="form-hint">{t!(i18n, sharing.existing_hint)}</span>
                </fieldset>
            </Show>
            <ErrorLine error id="share-with-problem" />
            <p class="form-actions">
                <button type="submit" class="action">
                    <Icon name=IconName::Plus />
                    {t!(i18n, sharing.share)}
                </button>
            </p>
        </form>
    }
}

/// Leaving the category: an editor leaves; the owner leaves it to whoever has been in it
/// longest (S7). A category inside a shared one goes with it, so it is left there.
#[component]
fn Leaving(name: String, page: Page) -> impl IntoView {
    let i18n = use_i18n();
    let app = page.app;
    let navigate = use_navigate();

    let leave = Callback::new(move |()| {
        let Some(me) = app.user_id() else {
            return;
        };
        let navigate = navigate.clone();
        spawn_local(async move {
            match api::remove_member(page.id, me).await {
                Ok(()) => {
                    page.changed();
                    navigate("/", NavigateOptions::default());
                }
                Err(failure) => page.error.set(Some(failure)),
            }
        });
    });

    let content = move || {
        let members = page.members.get()?.ok()?;
        let me = app.user_id()?;
        let parent_name = |id: i64| {
            app.category(id)
                .map(|c| category_name(&c))
                .unwrap_or_default()
        };

        if page.owner {
            if let Some(parent) = page.inherited_from() {
                let parent = parent_name(parent);
                return Some(
                    view! {
                        <section class="form-section">
                            <h2 class="form-section-heading">{t!(i18n, sharing.inside_heading)}</h2>
                            <p>{t!(i18n, sharing.inside_hint, parent)}</p>
                        </section>
                    }
                    .into_any(),
                );
            }
            // the longest-standing member added to this category takes it over
            let heir = members
                .iter()
                .find(|member| member.role == Role::Editor && member.shared_on == page.id)?
                .display_name
                .clone();
            let category = name.clone();
            return Some(view! {
                <section class="form-section">
                    <h2 class="form-section-heading">{t!(i18n, sharing.leaving_heading)}</h2>
                    <p>{t!(i18n, sharing.leave_owner_hint)}</p>
                    <Leave name=name.clone() page leave>
                        {t!(i18n, sharing.leave_owner_question, <b> = <b />, category = category.clone(), name = heir.clone())}
                    </Leave>
                </section>
            }.into_any());
        }

        let mine = members.iter().find(|member| member.user_id == me)?;
        if mine.shared_on != page.id {
            let parent = parent_name(mine.shared_on);
            let shared_on = mine.shared_on;
            return Some(
                view! {
                    <section class="form-section">
                        <h2 class="form-section-heading">{t!(i18n, sharing.leaving_heading)}</h2>
                        <p>
                            <a href=format!("/categories/{shared_on}/sharing")>
                                {t!(i18n, sharing.inherited_hint, parent)}
                            </a>
                        </p>
                    </section>
                }
                .into_any(),
            );
        }
        let category = name.clone();
        Some(view! {
            <section class="form-section">
                <h2 class="form-section-heading">{t!(i18n, sharing.leaving_heading)}</h2>
                <Leave name=name.clone() page leave>
                    {t!(i18n, sharing.leave_editor_question, <b> = <b />, category = category.clone())}
                </Leave>
            </section>
        }.into_any())
    };
    view! { {content} }
}

/// "Leave …", which asks first: the question, then Leave and Keep it.
#[component]
fn Leave(name: String, page: Page, leave: Callback<()>, children: ChildrenFn) -> impl IntoView {
    let i18n = use_i18n();
    let asking = move || page.asking.get() == Some(Asking::Leave);
    let label = move || t_string!(i18n, sharing.leave, name = name.clone()).to_string();
    let question = move || asking().then(|| view! { <p>{children()}</p> });
    view! {
        <div class="form-confirm">
            {question}
            <p class="form-actions">
                <button
                    type="button"
                    class="action"
                    on:click=move |_| {
                        if asking() {
                            leave.run(());
                        } else {
                            page.asking.set(Some(Asking::Leave));
                        }
                    }
                >
                    {label}
                </button>
                <Show when=asking>
                    <button type="button" class="action is-quiet" on:click=move |_| page.asking.set(None)>
                        {t!(i18n, sharing.keep)}
                    </button>
                </Show>
            </p>
        </div>
    }
}
