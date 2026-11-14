//! Adding tasks in a few seconds, at `/add?category={id}` (A4, A5): the quick-add field, focused,
//! with what it understood under it, and the tasks just added, so the next can follow. The phone's
//! Add tab and the installed app's "Add a task" shortcut open it. Styles:
//! `style/components/add.css`.

use eventually_api::Task;
use leptos::prelude::*;
use leptos_router::hooks::use_query_map;

use crate::components::{DescriptionField, PageHead, QuickAdd};
use crate::i18n::{t, t_string, use_i18n};
use crate::state::{category_name, use_app};
use crate::words::DeadlineText;

#[component]
pub(crate) fn AddPage() -> impl IntoView {
    let i18n = use_i18n();
    let query = use_query_map();
    let app = use_app();
    let category = Memo::new(move |_| {
        query
            .read()
            .get("category")
            .and_then(|id| id.parse::<i64>().ok())
    });
    // the Inbox is where a task goes without a `#category`
    let label = Signal::derive(
        move || match category.get().and_then(|id| app.category(id)) {
            Some(category) if !category.is_inbox => {
                let name = category_name(&category);
                t_string!(i18n, category_page.add_to, name)
            }
            _ => t_string!(i18n, nav.quick_add).to_owned(),
        },
    );
    let full_form = move || match category.get() {
        Some(id) => format!("/tasks/new?category={id}"),
        None => "/tasks/new".to_owned(),
    };
    // newest first
    let added = RwSignal::new(Vec::<Task>::new());
    let description = RwSignal::new(String::new());

    view! {
        <div class="add-page">
            <PageHead title=Signal::derive(move || t_string!(i18n, add.title).to_owned())>""</PageHead>
            <QuickAdd
                category=category
                label
                autofocus=true
                on_added=Callback::new(move |task| {
                    added.update(|added| added.insert(0, task));
                    description.set(String::new());
                })
                description
            />
            <div class="add-description">
                <DescriptionField value=description with_next=true />
            </div>
            <Show when=move || added.with(|added| !added.is_empty())>
                <h2 class="sr-only">{t!(i18n, add.just_added)}</h2>
                <ul class="added">
                    <For each=move || added.get() key=|task| task.id let:task>
                        <Added task />
                    </For>
                </ul>
            </Show>
            <p class="add-more">
                {t!(i18n, add.more)}" "
                <a class="action" href=full_form>{t!(i18n, add.full_form)}</a>
            </p>
        </div>
    }
}

/// A task just added: its title, where it went and when it's due, and the way to it.
#[component]
fn Added(task: Task) -> impl IntoView {
    let i18n = use_i18n();
    let app = use_app();
    let today = app.today();
    let category_id = task.category_id;
    let category = move || {
        let category = app
            .category(category_id)
            .map(|category| category_name(&category))
            .unwrap_or_default();
        t!(i18n, add.in_category, category)
    };
    let deadline = task.deadline.map(|deadline| {
        view! { " · "<DeadlineText deadline today /> }
    });
    view! {
        <li class="added-row">
            <span>
                <span class="added-title">{task.title}</span>
                <span class="added-meta">{category}{deadline}</span>
            </span>
            <a class="action" href=format!("/tasks/{}", task.id)>{t!(i18n, notifications.show_it)}</a>
        </li>
    }
}
