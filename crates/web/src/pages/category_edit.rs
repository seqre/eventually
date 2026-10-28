use eventually_api::{
    Category, DeleteCategoryQuery, TaskDisposal, TaskStateFilter, Update, UpdateCategory,
};
use leptos::ev::SubmitEvent;
use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos_router::NavigateOptions;
use leptos_router::hooks::{use_navigate, use_params_map};

use crate::api::{self, ApiError};
use crate::components::{CategorySelect, ErrorLine, PageHead};
use crate::i18n::{t, t_string, use_i18n};
use crate::pages::NotFoundPage;
use crate::state::{category_url, use_app};
use crate::tree;

/// Renaming, moving and deleting a category, at `/categories/{id}/edit`.
#[component]
pub(crate) fn EditCategoryPage() -> impl IntoView {
    let app = use_app();
    let params = use_params_map();
    let category = Memo::new(move |_| {
        let id = params.read().get("id")?.parse().ok()?;
        app.category(id).filter(|c| !c.is_inbox)
    });

    move || match (app.categories.get(), category.get()) {
        (None, _) => None,
        (Some(_), Some(category)) => Some(view! { <CategoryEditor category /> }.into_any()),
        (Some(_), None) => Some(view! { <NotFoundPage /> }.into_any()),
    }
}

#[component]
fn CategoryEditor(category: Category) -> impl IntoView {
    let i18n = use_i18n();
    let app = use_app();
    let navigate = use_navigate();

    let id = category.id;
    let name = RwSignal::new(category.name.clone());
    let parent = RwSignal::new(category.parent_id);
    let error = RwSignal::new(None::<ApiError>);

    // a category can't move into itself or what's inside it, nor into the Inbox
    let own_tree = Signal::derive(move || tree::with_descendants(&app.category_list(), id));
    let parents = Signal::derive(move || {
        app.category_list()
            .into_iter()
            .filter(|c| !c.is_inbox)
            .collect::<Vec<_>>()
    });

    let save = {
        let original = category.clone();
        let navigate = navigate.clone();
        move |event: SubmitEvent| {
            event.prevent_default();
            let new_name = name.get_untracked().trim().to_owned();
            let new_parent = parent.get_untracked();
            let update = UpdateCategory {
                name: (new_name != original.name).then_some(new_name),
                parent_id: match new_parent {
                    new if new == original.parent_id => Update::Keep,
                    Some(parent) => Update::Set(parent),
                    None => Update::Clear,
                },
            };
            let navigate = navigate.clone();
            spawn_local(async move {
                match api::update_category(id, &update).await {
                    Ok(category) => {
                        app.categories_changed();
                        navigate(&category_url(&category), NavigateOptions::default());
                    }
                    Err(failure) => error.set(Some(failure)),
                }
            });
        }
    };

    let sub_count = move || own_tree.get().len() - 1;
    let lede_name = category.name.clone();

    view! {
        <PageHead title=Signal::derive(move || t_string!(i18n, category_edit.title).to_owned())>
            {t!(i18n, category_edit.lede, <b> = <b />, name = lede_name)}
        </PageHead>
        <form class="form" on:submit=save>
            <label class="form-field">
                <span class="form-label">{t!(i18n, categories_page.name_label)}</span>
                <input class="form-input" type="text" required bind:value=name />
            </label>
            <div class="form-field">
                <label class="form-label" for="category-parent">
                    {t!(i18n, categories_page.parent_label)}
                </label>
                <CategorySelect
                    id="category-parent"
                    value=parent
                    categories=parents
                    exclude=own_tree
                    none_label=Signal::derive(move || t_string!(i18n, categories_page.top_level).to_owned())
                />
            </div>
            <ErrorLine error />
            <p class="form-actions">
                <button type="submit" class="action">{t!(i18n, category_edit.save)}</button>
                <a class="action" href=format!("/categories?parent={id}")>
                    {t!(i18n, category_edit.add_sub)}
                </a>
            </p>
        </form>
        <section class="form-section">
            <h2 class="form-section-heading">{t!(i18n, category_edit.delete_heading)}</h2>
            <p>
                {move || match sub_count() {
                    0 => t!(i18n, category_edit.delete_alone).into_any(),
                    count => t!(i18n, category_edit.delete_subs, count = move || count).into_any(),
                }}
            </p>
            <DeleteCategory category own_tree />
        </section>
    }
}

/// The delete-or-move question when a category with tasks is deleted (K7). The tasks are
/// counted across the category and its sub-categories, closed ones included, since all of them
/// go with it.
#[component]
fn DeleteCategory(category: Category, own_tree: Signal<Vec<i64>>) -> impl IntoView {
    let i18n = use_i18n();
    let app = use_app();
    let navigate = use_navigate();

    let id = category.id;
    let asked = RwSignal::new(false);
    let task_count = RwSignal::new(None::<usize>);
    let disposal = RwSignal::new(TaskDisposal::Move);
    let move_to = RwSignal::new(app.inbox_id());
    let error = RwSignal::new(None::<ApiError>);

    let targets = Signal::derive(move || {
        let excluded = own_tree.get();
        app.category_list()
            .into_iter()
            .filter(|c| !excluded.contains(&c.id))
            .collect::<Vec<_>>()
    });

    let ask = move |_| {
        asked.set(true);
        task_count.set(None);
        let ids = own_tree.get_untracked();
        spawn_local(async move {
            let mut count = 0;
            for id in ids {
                match api::category_tasks(id, TaskStateFilter::All, false).await {
                    Ok(tasks) => count += tasks.len(),
                    Err(failure) => {
                        error.set(Some(failure));
                        return;
                    }
                }
            }
            task_count.set(Some(count));
        });
    };

    let delete = move |_| {
        let query = match task_count.get_untracked() {
            Some(0) | None => DeleteCategoryQuery::default(),
            Some(_) => match disposal.get_untracked() {
                TaskDisposal::Delete => DeleteCategoryQuery {
                    tasks: Some(TaskDisposal::Delete),
                    move_to: None,
                },
                TaskDisposal::Move => DeleteCategoryQuery {
                    tasks: Some(TaskDisposal::Move),
                    move_to: move_to.get_untracked(),
                },
            },
        };
        let navigate = navigate.clone();
        spawn_local(async move {
            match api::delete_category(id, &query).await {
                Ok(()) => {
                    app.categories_changed();
                    app.tasks_changed();
                    let url = match query.move_to.and_then(|target| app.category(target)) {
                        Some(target) => category_url(&target),
                        None => "/".to_owned(),
                    };
                    navigate(&url, NavigateOptions::default());
                }
                Err(failure) => error.set(Some(failure)),
            }
        });
    };

    let name = category.name.clone();
    let question = move || {
        let name = name.clone();
        task_count.get().map(|count| {
            if count == 0 {
                return t!(i18n, category_edit.no_tasks).into_any();
            }
            let choice = move |value: TaskDisposal| {
                move |_| disposal.set(value)
            };
            view! {
                <fieldset class="form-choices">
                    <legend>
                        {t!(i18n, category_edit.tasks_question, <b> = <b />, name, count = move || count)}
                    </legend>
                    <label class="form-choice">
                        <input
                            type="radio"
                            name="task-disposal"
                            prop:checked=move || disposal.get() == TaskDisposal::Move
                            on:change=choice(TaskDisposal::Move)
                        />
                        {t!(i18n, category_edit.move_tasks)}
                    </label>
                    <div class="form-choice-detail">
                        <label class="sr-only" for="category-move-to">
                            {t!(i18n, category_edit.move_to_label)}
                        </label>
                        <CategorySelect id="category-move-to" value=move_to categories=targets />
                    </div>
                    <label class="form-choice">
                        <input
                            type="radio"
                            name="task-disposal"
                            prop:checked=move || disposal.get() == TaskDisposal::Delete
                            on:change=choice(TaskDisposal::Delete)
                        />
                        {t!(i18n, category_edit.delete_tasks)}
                    </label>
                </fieldset>
            }
            .into_any()
        })
    };

    let confirm_name = category.name.clone();
    view! {
        <Show
            when=move || asked.get()
            fallback=move || {
                view! {
                    <p class="form-actions">
                        <button type="button" class="action" on:click=ask>
                            {t!(i18n, category_edit.delete)}
                        </button>
                    </p>
                }
            }
        >
            <div class="form-confirm">
                {question.clone()}
                <ErrorLine error />
                <p class="form-actions">
                    <button
                        type="button"
                        class="action"
                        disabled=move || task_count.get().is_none()
                        on:click=delete.clone()
                    >
                        {
                            let name = confirm_name.clone();
                            t!(i18n, category_edit.delete_confirm, name)
                        }
                    </button>
                    <button type="button" class="action" on:click=move |_| asked.set(false)>
                        {t!(i18n, category_edit.keep)}
                    </button>
                </p>
            </div>
        </Show>
    }
}
