use std::time::Duration;

use eventually_api::{Deadline, NewTask, QuickAdd as QuickAddText};
use leptos::ev::SubmitEvent;
use leptos::html::Input;
use leptos::prelude::*;
use leptos::task::spawn_local;

use crate::api::{self, ApiError};
use crate::components::{ErrorLine, Icon, IconName};
use crate::format;
use crate::i18n::{t, use_i18n};
use crate::state::{category_name, date_locale, use_app};
use crate::words::{self, DeadlineText};

/// How long typing has to pause before the preview is asked for.
const PREVIEW_DELAY: Duration = Duration::from_millis(250);

/// A one-line field that adds a task on Enter, and shows under it what it understood while you
/// type: `#category`, `~2h`, `next week`, `due fri`, `from mon` (A5). The server reads the line
/// in both cases, through `POST /tasks/parse`. Styles: `style/components/quick-add.css`.
#[component]
pub(crate) fn QuickAdd(
    /// Where the task goes without a `#category`; the Inbox when `None`.
    #[prop(into)]
    category: Signal<Option<i64>>,
    /// The field's label, also shown as its placeholder.
    #[prop(into)]
    label: Signal<String>,
    /// Whether the syntax is shown under the empty field once it has been focused; too much for
    /// the sidebar.
    #[prop(default = true)]
    syntax: bool,
) -> impl IntoView {
    let app = use_app();
    let input = NodeRef::<Input>::new();
    let text = RwSignal::new(String::new());
    // the syntax appears with the first focus and stays, so leaving the field doesn't move what's
    // under it while it's being clicked
    let focused = RwSignal::new(false);
    // what the server made of the text, kept until the next answer so it doesn't flicker
    let preview = RwSignal::new(None::<Result<NewTask, ApiError>>);
    let error = RwSignal::new(None::<ApiError>);
    // answers to older texts are dropped
    let sequence = StoredValue::new(0_u64);
    let timer = StoredValue::new(None::<TimeoutHandle>);

    let parse = move |text| {
        let request = QuickAddText {
            text,
            category_id: category.get_untracked(),
        };
        async move { api::parse_task(&request).await }
    };
    let stop_timer = move || timer.get_value().inspect(TimeoutHandle::clear);
    // a new request: the timer of the previous one stops, and its answer will be dropped
    let next_request = move || {
        stop_timer();
        sequence.update_value(|n| *n += 1);
        sequence.get_value()
    };
    on_cleanup(move || _ = stop_timer());

    let typed = move |event| {
        let value = event_target_value(&event);
        text.set(value.clone());
        error.set(None);
        let n = next_request();
        if value.trim().is_empty() {
            preview.set(None);
            return;
        }
        let handle = set_timeout_with_handle(
            move || {
                spawn_local(async move {
                    let result = parse(value).await;
                    if sequence.get_value() == n {
                        preview.set(Some(result));
                    }
                });
            },
            PREVIEW_DELAY,
        );
        timer.set_value(handle.ok());
    };

    let add = move |event: SubmitEvent| {
        event.prevent_default();
        let value = text.get_untracked();
        if value.trim().is_empty() {
            return;
        }
        let n = next_request();
        spawn_local(async move {
            let parsed = parse(value).await;
            let created = match parsed {
                Ok(task) => api::create_task(&task).await,
                Err(failure) => Err(failure),
            };
            if sequence.get_value() != n {
                return;
            }
            match created {
                Ok(_) => {
                    if let Some(field) = input.get_untracked() {
                        field.set_value("");
                    }
                    text.set(String::new());
                    preview.set(None);
                    error.set(None);
                    app.tasks_changed();
                }
                // the server's reason goes where the preview is
                Err(failure) if failure.detail.is_some() => preview.set(Some(Err(failure))),
                Err(failure) => error.set(Some(failure)),
            }
        });
    };

    let problem = move || matches!(preview.get(), Some(Err(ref e)) if e.detail.is_some());

    view! {
        <form class="quick-add-form" on:submit=add>
            <label class="quick-add" class:is-problem=problem>
                <Icon name=IconName::Plus />
                <span class="sr-only">{label}</span>
                <input
                    type="text"
                    node_ref=input
                    placeholder=label
                    enterkeyhint="done"
                    autocomplete="off"
                    on:input=typed
                    on:focus=move |_| focused.set(syntax)
                />
            </label>
            <Preview text focused preview />
            <ErrorLine error />
        </form>
    }
}

/// Under the field: the syntax while it's empty, then what the server understood, or why it
/// couldn't.
#[component]
fn Preview(
    text: RwSignal<String>,
    focused: RwSignal<bool>,
    preview: RwSignal<Option<Result<NewTask, ApiError>>>,
) -> impl IntoView {
    let i18n = use_i18n();
    let understood = move || {
        if text.get().trim().is_empty() {
            return focused.get().then(|| {
                view! {
                    <span class="quick-add-syntax">{t!(i18n, quick_add.syntax, <code> = <code />)}</span>
                }
                .into_any()
            });
        }
        match preview.get()? {
            Ok(task) => Some(view! { <Understood task /> }.into_any()),
            Err(ApiError {
                detail: Some(detail),
                ..
            }) => Some(
                view! {
                    <span class="quick-add-problem">
                        {t!(i18n, quick_add.problem, <b> = <b />, detail)}
                    </span>
                }
                .into_any(),
            ),
            Err(_) => None,
        }
    };
    view! { <p class="quick-add-preview" aria-live="polite">{understood}</p> }
}

/// The parts of a task the preview shows: title, category, effort, deadline and start date.
#[component]
fn Understood(task: NewTask) -> impl IntoView {
    let i18n = use_i18n();
    let app = use_app();
    let today = app.today();
    let locale = date_locale(i18n.get_locale_untracked());

    let category = move || {
        let id = task.category_id.or_else(|| app.inbox_id())?;
        app.category(id).map(|category| category_name(&category))
    };
    let effort = match task.effort {
        Some(hours) => view! {
            <span class="quick-add-part">
                <span class="quick-add-part-label">{t!(i18n, quick_add.effort)}</span>
                <span class="quick-add-part-value">{words::exact(i18n, hours)}</span>
            </span>
        }
        .into_any(),
        None => view! { <span class="tag">{t!(i18n, effort.no_estimate)}</span> }.into_any(),
    };
    let deadline = task.deadline.map(|deadline| {
        let label = match deadline {
            Deadline::Hard { .. } => t!(i18n, quick_add.due).into_any(),
            Deadline::Soft { .. } => t!(i18n, quick_add.soft).into_any(),
        };
        view! {
            <span class="quick-add-part">
                <span class="quick-add-part-label">{label}</span>
                <span class="quick-add-part-value"><DeadlineText deadline today /></span>
            </span>
        }
    });
    let start = task.start_date.map(|date| {
        view! {
            <span class="quick-add-part">
                <span class="quick-add-part-label">{t!(i18n, quick_add.starts)}</span>
                <span class="quick-add-part-value">{format::date(date, today, locale)}</span>
            </span>
        }
    });

    view! {
        <span class="quick-add-title">{task.title}</span>
        <span class="quick-add-part">
            <span class="quick-add-part-label">{t!(i18n, quick_add.category)}</span>
            <span class="quick-add-part-value">{category}</span>
        </span>
        {effort}
        {deadline}
        {start}
        <span class="quick-add-hint">{t!(i18n, quick_add.enter)}</span>
    }
}
