use eventually_api::NewTask;
use leptos::ev::SubmitEvent;
use leptos::html::Input;
use leptos::prelude::*;
use leptos::task::spawn_local;

use crate::api::{self, ApiError};
use crate::components::{ErrorLine, Icon, IconName};
use crate::state::use_app;

/// A one-line field that adds a task on Enter. Styles: `style/components/quick-add.css`.
#[component]
pub(crate) fn QuickAdd(
    /// Where the task goes; the Inbox when `None`.
    #[prop(into)]
    category: Signal<Option<i64>>,
    /// The field's label, also shown as its placeholder.
    #[prop(into)]
    label: Signal<String>,
) -> impl IntoView {
    let app = use_app();
    let input = NodeRef::<Input>::new();
    let error = RwSignal::new(None::<ApiError>);

    let add = move |event: SubmitEvent| {
        event.prevent_default();
        let Some(field) = input.get() else { return };
        let title = field.value().trim().to_owned();
        if title.is_empty() {
            return;
        }
        let task = NewTask {
            title,
            category_id: category.get_untracked(),
            deadline: None,
            start_date: None,
            effort: None,
        };
        spawn_local(async move {
            match api::create_task(&task).await {
                Ok(_) => {
                    field.set_value("");
                    error.set(None);
                    app.tasks_changed();
                }
                Err(failure) => error.set(Some(failure)),
            }
        });
    };

    view! {
        <form class="quick-add-form" on:submit=add>
            <label class="quick-add">
                <Icon name=IconName::Plus />
                <span class="sr-only">{label}</span>
                <input type="text" node_ref=input placeholder=label enterkeyhint="done" />
            </label>
            <ErrorLine error />
        </form>
    }
}
