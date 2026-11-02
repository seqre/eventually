//! "Your notifications" on a shared category's sharing page (N5): what reaches the reader from
//! the category and the ones in it, or nothing when it's muted. A category without choices of its
//! own follows the shared one it's in, or the usual choices. Styles:
//! `style/components/notifications.css`.

use eventually_api::{Category, CategoryNotifications, NotificationChoices};
use leptos::prelude::*;
use leptos::task::spawn_local;

use crate::api::{self, ApiError};
use crate::autosave::{Autosave, AutosaveForm};
use crate::components::{ErrorLine, ServerError};
use crate::i18n::{t, use_i18n};
use crate::state::{category_name, use_app};

/// What was last done to the choices.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Done {
    Saved,
    Reset,
}

#[component]
pub(crate) fn YourNotifications(category: Category) -> impl IntoView {
    let i18n = use_i18n();
    let app = use_app();
    // the Inbox is never shared, so its name is its own
    let Category {
        id,
        parent_id,
        name,
        ..
    } = category;
    // the shared category these follow while they have none of their own
    let parent = parent_id
        .and_then(|parent| app.category(parent))
        .filter(|parent| parent.shared)
        .map(|parent| category_name(&parent));
    let loaded = LocalResource::new(move || api::category_notifications(id));

    view! {
        <section class="form-section" id="notifications" aria-labelledby="notifications-heading">
            <h2 class="form-section-heading" id="notifications-heading">
                {t!(i18n, category_notifications.heading)}
            </h2>
            {move || {
                loaded.get().map(|result| match result {
                    Ok(current) => view! {
                        <Choices current name=name.clone() parent=parent.clone() />
                    }
                    .into_any(),
                    Err(_) => view! { <p><ServerError /></p> }.into_any(),
                })
            }}
        </section>
    }
}

#[component]
fn Choices(current: CategoryNotifications, name: String, parent: Option<String>) -> impl IntoView {
    let i18n = use_i18n();
    let id = current.category_id;
    let inherited = RwSignal::new(current.inherited);
    let muted = RwSignal::new(current.choices.muted);
    let assigned = RwSignal::new(current.choices.assigned);
    let new_task = RwSignal::new(current.choices.new_task);
    let completed = RwSignal::new(current.choices.completed);
    let up_for_grabs = RwSignal::new(current.choices.up_for_grabs);
    let error = RwSignal::new(None::<ApiError>);
    let done = RwSignal::new(None::<Done>);

    let show = move |answer: CategoryNotifications| {
        inherited.set(answer.inherited);
        muted.set(answer.choices.muted);
        assigned.set(answer.choices.assigned);
        new_task.set(answer.choices.new_task);
        completed.set(answer.choices.completed);
        up_for_grabs.set(answer.choices.up_for_grabs);
    };
    let autosave = Autosave::new(
        move || {
            Some(NotificationChoices {
                muted: muted.get_untracked(),
                new_task: new_task.get_untracked(),
                assigned: assigned.get_untracked(),
                completed: completed.get_untracked(),
                up_for_grabs: up_for_grabs.get_untracked(),
            })
        },
        move |choices: NotificationChoices| async move {
            match api::set_category_notifications(id, &choices).await {
                Ok(answer) => {
                    error.set(None);
                    show(answer);
                    done.set(Some(Done::Saved));
                    true
                }
                Err(failure) => {
                    error.set(Some(failure));
                    false
                }
            }
        },
    );
    let reset = move |_| {
        spawn_local(async move {
            match api::reset_category_notifications(id).await {
                Ok(answer) => {
                    error.set(None);
                    show(answer);
                    autosave.forget();
                    done.set(Some(Done::Reset));
                }
                Err(failure) => error.set(Some(failure)),
            }
        });
    };
    let choice = move |on: RwSignal<bool>, disabled: Option<RwSignal<bool>>, label: AnyView| {
        view! {
            <label class="form-choice">
                <input
                    type="checkbox"
                    prop:checked=on
                    disabled=move || disabled.is_some_and(|muted| muted.get())
                    on:change=move |event| {
                        on.set(event_target_checked(&event));
                        done.set(None);
                    }
                />
                {label}
            </label>
        }
    };

    let intro = {
        let name = name.clone();
        if parent.is_some() {
            t!(i18n, category_notifications.intro_sub, name).into_any()
        } else {
            t!(i18n, category_notifications.intro, name).into_any()
        }
    };
    let follows = {
        let parent = parent.clone();
        move || {
            inherited.get().then(|| match parent.clone() {
                Some(parent) => {
                    t!(i18n, category_notifications.follows, <b> = <b />, parent).into_any()
                }
                None => t!(i18n, category_notifications.usual).into_any(),
            })
        }
    };
    let back = {
        let parent = parent.clone();
        move || match parent.clone() {
            Some(parent) => t!(i18n, category_notifications.follow_again, parent).into_any(),
            None => t!(i18n, category_notifications.back_to_usual).into_any(),
        }
    };
    let mute_label = {
        let name = name.clone();
        view! {
            <span>{t!(i18n, category_notifications.mute, <b> = <b />, name)}</span>
        }
        .into_any()
    };

    view! {
        <p>{intro}</p>
        <AutosaveForm autosave>
            <div class="choices">
                {choice(muted, None, mute_label)}
                <p class="choices-lead">{t!(i18n, category_notifications.when_someone)}</p>
                <div class="choices-group">
                    {choice(assigned, Some(muted), t!(i18n, category_notifications.assigned).into_any())}
                    {choice(new_task, Some(muted), t!(i18n, category_notifications.new_task).into_any())}
                    {choice(completed, Some(muted), t!(i18n, category_notifications.completed).into_any())}
                </div>
                {choice(up_for_grabs, Some(muted), t!(i18n, category_notifications.up_for_grabs).into_any())}
            </div>
            <p class="form-hint">{follows}</p>
            <ErrorLine error />
            <p class="form-message" role="status">
                {move || done.get().map(|done| match done {
                    Done::Saved => t!(i18n, category_notifications.saved, <b> = <b />).into_any(),
                    Done::Reset => t!(i18n, category_notifications.reset, <b> = <b />).into_any(),
                })}
            </p>
            <p class="form-actions">
                <Show when=move || !inherited.get()>
                    <button type="button" class="action is-quiet" on:click=reset>{back.clone()}</button>
                </Show>
            </p>
        </AutosaveForm>
    }
}
