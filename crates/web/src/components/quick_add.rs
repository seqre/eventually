use std::time::Duration;

use eventually_api::{Deadline, NewTask, QuickAdd as QuickAddText, Task};
use leptos::ev::{Event, SubmitEvent};
use leptos::html::Input;
use leptos::prelude::*;
use leptos::task::spawn_local;

use crate::api::{self, ApiError};
use crate::components::{ErrorLine, Icon, IconName, tidy_description};
use crate::format;
use crate::i18n::{t, t_string, use_i18n};
use crate::state::{category_name, date_locale, use_app};
use crate::words::{self, DeadlineText};

/// How long typing has to pause before the preview is asked for.
const PREVIEW_DELAY: Duration = Duration::from_millis(250);

/// A one-line field that adds a task on Enter, and shows under it what it understood while you
/// type: `#category`, `@name`, `~2h`, `next week`, `due fri`, `from mon`, `every mon` (A5, T12). The server reads the line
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
    /// The task the new one becomes a sub-task of, and its title (T7). `category` is then the
    /// parent's, and the line can't name another.
    #[prop(default = None)]
    parent: Option<(i64, String)>,
    /// Whether the field takes the focus when it appears.
    #[prop(optional)]
    autofocus: bool,
    /// Called with each task added.
    #[prop(optional)]
    on_added: Option<Callback<Task>>,
    /// A description written beside the line, which goes with the task added (T17).
    #[prop(optional)]
    description: Option<RwSignal<String>>,
) -> impl IntoView {
    let i18n = use_i18n();
    let app = use_app();
    let input = NodeRef::<Input>::new();
    let (parent_id, parent_title) = parent.unzip();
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

    let typed = move |event: Event| {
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
        let sub_task_category = category.get_untracked();
        let not_here = t_string!(i18n, quick_add.sub_task_category).to_owned();
        spawn_local(async move {
            let parsed = parse(value)
                .await
                .and_then(|task| as_sub_task(task, parent_id, sub_task_category, not_here));
            let created = match parsed {
                Ok(task) => api::create_task(&with_description(task, description)).await,
                Err(failure) => Err(failure),
            };
            if sequence.get_value() != n {
                return;
            }
            match created {
                Ok(task) => {
                    if let Some(field) = input.get_untracked() {
                        field.set_value("");
                    }
                    text.set(String::new());
                    preview.set(None);
                    error.set(None);
                    app.tasks_changed();
                    if let Some(on_added) = on_added {
                        on_added.run(task);
                    }
                }
                // the server's reason goes where the preview is
                Err(failure) if failure.detail.is_some() => preview.set(Some(Err(failure))),
                Err(failure) => error.set(Some(failure)),
            }
        });
    };

    let preview_id = super::unique_id("quick-add-preview");
    view! {
        <form class="quick-add-form" on:submit=add>
            <Field
                input
                label
                preview
                autofocus
                described_by=preview_id.clone()
                on_input=Callback::new(typed)
                on_focus=Callback::new(move |()| focused.set(syntax))
            />
            <Preview id=preview_id text focused preview parent=parent_title />
            <ErrorLine error />
        </form>
    }
}

/// The field itself: the plus, the input, and a dashed border while the line has a problem.
#[component]
fn Field(
    input: NodeRef<Input>,
    label: Signal<String>,
    /// What the server made of the line; one it can't read is a problem.
    preview: RwSignal<Option<Result<NewTask, ApiError>>>,
    autofocus: bool,
    /// The preview under it, which says what it understood or what's wrong.
    described_by: String,
    on_input: Callback<Event>,
    on_focus: Callback<()>,
) -> impl IntoView {
    let problem =
        Signal::derive(move || matches!(preview.get(), Some(Err(ref e)) if e.detail.is_some()));
    Effect::new(move || {
        if autofocus && let Some(field) = input.get() {
            let _ = field.focus();
        }
    });
    view! {
        <label class="quick-add" class:is-problem=problem>
            <Icon name=IconName::Plus />
            <span class="sr-only">{label}</span>
            <input
                type="text"
                node_ref=input
                placeholder=label
                enterkeyhint="done"
                autocomplete="off"
                aria-describedby=described_by
                aria-invalid=move || problem.get().to_string()
                on:input=move |event| on_input.run(event)
                on:focus=move |_| on_focus.run(())
            />
        </label>
    }
}

/// The task a line describes, with the description written beside the line.
fn with_description(task: NewTask, description: Option<RwSignal<String>>) -> NewTask {
    NewTask {
        description: description.and_then(|text| tidy_description(&text.get_untracked())),
        ..task
    }
}

/// The task a line describes, made a sub-task of `parent` when there is one: then it has to be
/// in the parent's category, `category`, which the line can't change (T7).
fn as_sub_task(
    mut task: NewTask,
    parent: Option<i64>,
    category: Option<i64>,
    not_here: String,
) -> Result<NewTask, ApiError> {
    if let Some(parent) = parent {
        if task.category_id != category {
            return Err(ApiError {
                status: 400,
                detail: Some(not_here),
            });
        }
        task.category_id = None;
        task.parent_id = Some(parent);
    }
    Ok(task)
}

/// Under the field: the syntax while it's empty, then what the server understood, or why it
/// couldn't.
#[component]
fn Preview(
    id: String,
    text: RwSignal<String>,
    focused: RwSignal<bool>,
    preview: RwSignal<Option<Result<NewTask, ApiError>>>,
    /// The title of the task the new one becomes a sub-task of.
    parent: Option<String>,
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
            Ok(task) => Some(view! { <Understood task parent=parent.clone() /> }.into_any()),
            Err(ApiError {
                detail: Some(detail),
                ..
            }) => Some(
                // read out as it appears; what was understood isn't, or every key would be
                view! {
                    <span class="quick-add-problem" role="alert">
                        {t!(i18n, quick_add.problem, <b> = <b />, detail)}
                    </span>
                }
                .into_any(),
            ),
            Err(_) => None,
        }
    };
    view! { <p class="quick-add-preview" id=id>{understood}</p> }
}

/// The parts of a task the preview shows: title, category, effort, deadline, schedule and start
/// date.
#[component]
fn Understood(task: NewTask, parent: Option<String>) -> impl IntoView {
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
    // `@name` in a shared category (S6)
    let assignee = task.assignee_id.map(|id| {
        let name = if app.user_id() == Some(id) {
            t_string!(i18n, person.you).to_owned()
        } else {
            app.person_name(id).unwrap_or_default()
        };
        view! {
            <span class="quick-add-part">
                <span class="quick-add-part-label">{t!(i18n, quick_add.assignee)}</span>
                <span class="quick-add-part-value">{name}</span>
            </span>
        }
    });
    // `every mon`, `5 days after the last time` (T12)
    let repeats = task.recurrence.map(|recurrence| {
        let schedule = words::schedule(i18n, &recurrence.schedule);
        view! {
            <span class="quick-add-part">
                <span class="quick-add-part-label">{t!(i18n, quick_add.repeats)}</span>
                <span class="quick-add-part-value">{schedule}</span>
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

    // a sub-task is where its parent is, so the preview names the parent instead
    let place = match parent {
        Some(parent) => view! {
            <span class="quick-add-part">
                <span class="quick-add-part-label">{t!(i18n, quick_add.part_of)}</span>
                <span class="quick-add-part-value">{parent}</span>
            </span>
        }
        .into_any(),
        None => view! {
            <span class="quick-add-part">
                <span class="quick-add-part-label">{t!(i18n, quick_add.category)}</span>
                <span class="quick-add-part-value">{category}</span>
            </span>
        }
        .into_any(),
    };
    view! {
        <span class="quick-add-title">{task.title}</span>
        {place}
        {assignee}
        {effort}
        {deadline}
        {repeats}
        {start}
        <span class="quick-add-hint">{t!(i18n, quick_add.enter)}</span>
    }
}
