use eventually_api::{
    Category, DeleteCategoryQuery, Margin, MarginCategory, Role, TaskDisposal, TaskStateFilter,
    Update, UpdateCategory,
};
use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos_router::NavigateOptions;
use leptos_router::hooks::{use_navigate, use_params_map};

use crate::api::{self, ApiError};
use crate::autosave::{Autosave, AutosaveForm};
use crate::components::{CategorySelect, ErrorLine, PageHead};
use crate::i18n::{t, t_string, use_i18n};
use crate::pages::NotFoundPage;
use crate::state::{category_name, category_url, use_app};
use crate::tree;

/// Renaming, moving and deleting a category, at `/categories/{id}/edit`. Only its owner does
/// that (S5); everyone in it sets their own safety margin for it here.
#[component]
pub(crate) fn EditCategoryPage() -> impl IntoView {
    let app = use_app();
    let params = use_params_map();
    let category = move || {
        let id = params.read().get("id")?.parse().ok()?;
        app.category(id).filter(|c| !c.is_inbox)
    };
    // only which category it is decides the editor, which saving a change to it mustn't replace
    let shown = Memo::new(move |_| {
        app.categories
            .with(Option::is_some)
            .then(|| category().map(|category| category.id))
    });

    move || match shown.get() {
        None => None,
        Some(Some(_)) => {
            untrack(category).map(|category| view! { <CategoryEditor category /> }.into_any())
        }
        Some(None) => Some(view! { <NotFoundPage /> }.into_any()),
    }
}

#[component]
fn CategoryEditor(category: Category) -> impl IntoView {
    let i18n = use_i18n();
    let app = use_app();

    let id = category.id;
    let name = RwSignal::new(category.name.clone());
    // the name and parent as last saved, which what's typed is sent against
    let stored = RwSignal::new(category.clone());
    let saved = RwSignal::new(false);
    let parent = RwSignal::new(category.parent_id);
    let error = RwSignal::new(None::<ApiError>);
    // the reader's own margin switch for it (M5), saved with their margin
    let margin = LocalResource::new(api::margin);
    // `None` until the margin comes back
    let switch = RwSignal::new(None::<Switch>);
    Effect::new(move || {
        if let Some(Ok(margin)) = margin.get() {
            switch.set(Some(own_switch(&margin, id)));
        }
    });

    let owner = category.role == Role::Owner;
    // a category can't move into itself or what's inside it, nor into the Inbox or a category
    // someone else owns
    let own_tree = Signal::derive(move || tree::with_descendants(&app.category_list(), id));
    let parents = Signal::derive(move || {
        app.category_list()
            .into_iter()
            .filter(|c| !c.is_inbox && c.role == Role::Owner)
            .collect::<Vec<_>>()
    });

    let autosave = Autosave::new(
        move || {
            let original = stored.get_untracked();
            let new_name = name.get_untracked().trim().to_owned();
            let update = UpdateCategory {
                // a non-owner can't rename or move it
                name: (owner && new_name != original.name).then_some(new_name),
                parent_id: match parent.get_untracked() {
                    new if new == original.parent_id => Update::Keep,
                    Some(parent) => Update::Set(parent),
                    None => Update::Clear,
                },
            };
            let switched = switch
                .get_untracked()
                .zip(margin.get_untracked().and_then(Result::ok))
                .filter(|(chosen, margin)| *chosen != own_switch(margin, id))
                .map(|(chosen, margin)| with_switch(margin, id, chosen));
            (update != UpdateCategory::default() || switched.is_some())
                .then_some((update, switched))
        },
        move |(update, switched): (UpdateCategory, Option<Margin>)| async move {
            if let Some(switched) = switched {
                if let Err(failure) = api::set_margin(&switched).await {
                    error.set(Some(failure));
                    return false;
                }
                margin.refetch();
                app.tasks_changed();
            }
            if update != UpdateCategory::default() {
                match api::update_category(id, &update).await {
                    Ok(category) => {
                        stored.set(category);
                        app.categories_changed();
                    }
                    Err(failure) => {
                        error.set(Some(failure));
                        return false;
                    }
                }
            }
            error.set(None);
            saved.set(true);
            true
        },
    );

    let sub_count = move || own_tree.get().len() - 1;
    let lede_name = move || stored.with(|category| category.name.clone());
    let saved_line = move || {
        view! {
            <p class="form-message" role="status">
                {move || saved.get().then(|| t!(i18n, category_edit.saved, <b> = <b />))}
            </p>
        }
    };
    let back_link = move || {
        view! {
            <a class="action" href=move || stored.with(category_url)>
                {move || t!(i18n, category_edit.back, name = lede_name())}
            </a>
        }
    };

    let margin = Signal::derive(move || margin.get().and_then(Result::ok));

    if !owner {
        return view! {
            <PageHead title=Signal::derive(move || t_string!(i18n, category_edit.title).to_owned())>
                {t!(i18n, category_edit.editor_lede, <b> = <b />, name = lede_name())}
            </PageHead>
            <AutosaveForm autosave on:input=move |_| saved.set(false)>
                <MarginField parent switch margin />
                <ErrorLine error />
                {saved_line()}
                <p class="form-actions">{back_link()}</p>
            </AutosaveForm>
        }
        .into_any();
    }

    view! {
        <PageHead title=Signal::derive(move || t_string!(i18n, category_edit.title).to_owned())>
            {move || t!(i18n, category_edit.lede, <b> = <b />, name = lede_name())}
        </PageHead>
        <AutosaveForm autosave on:input=move |_| saved.set(false)>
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
            <MarginField parent switch margin />
            <ErrorLine error />
            {saved_line()}
            <p class="form-actions">
                {back_link()}
                <a class="action" href=format!("/categories?parent={id}")>
                    {t!(i18n, category_edit.add_sub)}
                </a>
            </p>
        </AutosaveForm>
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
    .into_any()
}

/// The reader's own margin switch for a category (M5).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Switch {
    /// As its parent has it, or on for a top-level category.
    AsParent,
    On,
    Off,
}

impl Switch {
    fn applies(self) -> Option<bool> {
        match self {
            Self::AsParent => None,
            Self::On => Some(true),
            Self::Off => Some(false),
        }
    }
}

/// The reader's own margin switch for a category.
fn own_switch(margin: &Margin, id: i64) -> Switch {
    match margin
        .categories
        .iter()
        .find(|category| category.category_id == id)
        .map(|category| category.applies)
    {
        None => Switch::AsParent,
        Some(true) => Switch::On,
        Some(false) => Switch::Off,
    }
}

/// The margin with the switch for a category set to `chosen`.
fn with_switch(mut margin: Margin, id: i64, chosen: Switch) -> Margin {
    margin
        .categories
        .retain(|category| category.category_id != id);
    if let Some(applies) = chosen.applies() {
        margin.categories.push(MarginCategory {
            category_id: id,
            applies,
        });
    }
    margin
}

/// Whether the margin applies in a category: its own switch, or its nearest parent's, and on at
/// the top (M5).
fn applies_in(margin: &Margin, categories: &[Category], id: i64) -> bool {
    let mut next = Some(id);
    while let Some(id) = next {
        if let Some(applies) = own_switch(margin, id).applies() {
            return applies;
        }
        next = categories
            .iter()
            .find(|category| category.id == id)
            .and_then(|category| category.parent_id);
    }
    true
}

/// The reader's safety margin in this category (M5): as its parent has it, or on or off here
/// and in the sub-categories that follow it. It is theirs alone, saved with their margin.
#[component]
fn MarginField(
    parent: RwSignal<Option<i64>>,
    switch: RwSignal<Option<Switch>>,
    margin: Signal<Option<Margin>>,
) -> impl IntoView {
    let i18n = use_i18n();
    let app = use_app();
    let parent_name = move || {
        parent
            .get()
            .and_then(|parent| app.category(parent))
            .map(|category| category_name(&category))
    };
    let option = move |value: Switch| {
        let label = move || match value {
            Switch::AsParent => match parent_name() {
                Some(parent) => t_string!(i18n, category_edit.margin_as_parent, parent).to_string(),
                None => t_string!(i18n, category_edit.margin_as_usual).to_owned(),
            },
            Switch::On => t_string!(i18n, category_edit.margin_on).to_owned(),
            Switch::Off => t_string!(i18n, category_edit.margin_off).to_owned(),
        };
        view! {
            <label class="form-option">
                <input
                    type="radio"
                    name="category-margin"
                    prop:checked=move || switch.get() == Some(value)
                    on:change=move |_| switch.set(Some(value))
                />
                {label}
            </label>
        }
    };
    let hint = move || {
        let margin = margin.get()?;
        if margin.ranges.is_empty() {
            return Some(
                t!(i18n, category_edit.margin_none, <a> = <a href="/settings#margin" />).into_any(),
            );
        }
        Some(match switch.get()? {
            Switch::On => t!(i18n, category_edit.margin_set_on).into_any(),
            Switch::Off => t!(i18n, category_edit.margin_set_off).into_any(),
            Switch::AsParent => match parent.get() {
                Some(parent_id) => {
                    let parent = parent_name().unwrap_or_default();
                    if applies_in(&margin, &app.category_list(), parent_id) {
                        t!(i18n, category_edit.margin_follows_on, <b> = <b />, parent).into_any()
                    } else {
                        t!(i18n, category_edit.margin_follows_off, <b> = <b />, parent).into_any()
                    }
                }
                None => t!(i18n, category_edit.margin_usual).into_any(),
            },
        })
    };
    view! {
        <Show when=move || switch.get().is_some()>
            <fieldset class="form-options form-field">
                <legend class="form-label">{t!(i18n, category_edit.margin_label)}</legend>
                <div class="form-options-row">
                    {option(Switch::AsParent)}
                    {option(Switch::On)}
                    {option(Switch::Off)}
                </div>
                <span class="form-hint">{hint}</span>
            </fieldset>
        </Show>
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
                match api::category_tasks(id, TaskStateFilter::All, false, false).await {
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
