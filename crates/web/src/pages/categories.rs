use eventually_api::{NewCategory, Role};
use leptos::ev::SubmitEvent;
use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos_router::hooks::use_query_map;

use crate::api::{self, ApiError};
use crate::components::{CategorySelect, ErrorLine, Icon, IconName, PageHead};
use crate::i18n::{t, t_string, use_i18n};
use crate::state::{category_name, category_url, use_app};
use crate::tree;

/// All categories as a tree, with a form for a new one, at `/categories?parent={id}`.
#[component]
pub(crate) fn CategoriesPage() -> impl IntoView {
    let i18n = use_i18n();
    let app = use_app();
    let query = use_query_map();

    let name = RwSignal::new(String::new());
    let parent = RwSignal::new(
        query
            .read_untracked()
            .get("parent")
            .and_then(|id| id.parse().ok()),
    );
    let error = RwSignal::new(None::<ApiError>);
    let added = RwSignal::new(None::<String>);

    // the Inbox can't hold sub-categories, and only its owner adds them to a category (S5)
    let parents = Signal::derive(move || {
        app.category_list()
            .into_iter()
            .filter(|c| !c.is_inbox && c.role == Role::Owner)
            .collect::<Vec<_>>()
    });

    let add = move |event: SubmitEvent| {
        event.prevent_default();
        let category = NewCategory {
            name: name.get_untracked().trim().to_owned(),
            parent_id: parent.get_untracked(),
        };
        spawn_local(async move {
            match api::create_category(&category).await {
                Ok(category) => {
                    error.set(None);
                    name.set(String::new());
                    added.set(Some(category.name));
                    app.categories_changed();
                }
                Err(failure) => error.set(Some(failure)),
            }
        });
    };

    view! {
        <PageHead title=Signal::derive(move || t_string!(i18n, categories_page.title).to_owned())>
            {t!(i18n, categories_page.lede)}
        </PageHead>
        <form class="form" on:submit=add>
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
                    none_label=Signal::derive(move || t_string!(i18n, categories_page.top_level).to_owned())
                />
            </div>
            <ErrorLine error />
            <p class="form-message" role="status">
                {move || added.get().map(|name| t!(i18n, categories_page.added, <b> = <b />, name))}
            </p>
            <p class="form-actions">
                <button type="submit" class="action">
                    <Icon name=IconName::Plus />
                    {t!(i18n, categories_page.add)}
                </button>
            </p>
        </form>
        <CategoryTree />
    }
}

/// Every category, nested, each with a link to its list and to editing it. Styles:
/// `style/components/category-tree.css`.
#[component]
fn CategoryTree() -> impl IntoView {
    let i18n = use_i18n();
    let app = use_app();

    let rows = move || {
        tree::tree(&app.category_list())
            .into_iter()
            .map(|node| {
                let category = node.category;
                let edit = (!category.is_inbox).then(|| {
                    let label = t_string!(
                        i18n,
                        categories_page.edit_named,
                        name = category.name.clone()
                    );
                    view! {
                        <a
                            class="action"
                            href=format!("/categories/{}/edit", category.id)
                            aria-label=label
                        >
                            {t!(i18n, categories_page.edit)}
                        </a>
                    }
                });
                view! {
                    <li class="category-tree-row" style=format!("--depth: {}", node.depth)>
                        <a class="category-tree-name" href=category_url(&category)>
                            {category_name(&category)}
                        </a>
                        {edit}
                    </li>
                }
            })
            .collect_view()
    };

    view! {
        <section class="category-tree" aria-label=move || t_string!(i18n, categories_page.title)>
            <ul>{rows}</ul>
        </section>
    }
}
