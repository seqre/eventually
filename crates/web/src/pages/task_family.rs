//! The task page's sub-tasks (T6, T7, K3): the line saying which task it is part of, how a
//! parent's estimate splits across its sub-tasks, the Sub-tasks section with its own quick add
//! and list, and the "Part of" field of the task forms. Styles:
//! `style/components/sub-tasks.css` and `style/components/form.css`.

use std::collections::HashSet;

use eventually_api::{RankedListQuery, Task, TaskState, Update, UpdateTask};
use leptos::ev::KeyboardEvent;
use leptos::html::Input;
use leptos::prelude::Update as _;
use leptos::prelude::*;
use leptos::task::spawn_local;

use crate::api::{self, ApiError, RankedList};
use crate::components::{ErrorLine, ListView, QuickAdd, TaskList};
use crate::effort;
use crate::i18n::{t, t_string, use_i18n};
use crate::state::{category_name, use_app};
use crate::words;

/// The task a task is a sub-task of, as the forms show and send it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Parent {
    pub(super) id: i64,
    pub(super) title: String,
}

/// Under the page title of a sub-task: the task it is part of, and a way to take it out (T7).
#[component]
pub(super) fn PartOfLine(
    task: RwSignal<Task>,
    /// Gets the task back once it is a top-level task.
    taken_out: Callback<Task>,
) -> impl IntoView {
    let i18n = use_i18n();
    let error = RwSignal::new(None::<ApiError>);
    let parent = LocalResource::new(move || {
        let parent_id = task.with(|task| task.parent_id);
        async move {
            match parent_id {
                Some(id) => api::task(id).await.ok(),
                None => None,
            }
        }
    });
    let out = move |_| {
        let id = task.with_untracked(|task| task.id);
        let update = UpdateTask {
            parent_id: Update::Clear,
            ..UpdateTask::default()
        };
        spawn_local(async move {
            match api::update_task(id, &update).await {
                Ok(task) => {
                    error.set(None);
                    taken_out.run(task);
                }
                Err(failure) => error.set(Some(failure)),
            }
        });
    };
    move || {
        let parent = parent.get().flatten()?;
        let href = Signal::stored(format!("/tasks/{}", parent.id));
        let title = parent.title;
        Some(view! {
            <p class="page-head-lede page-head-part">
                {t!(i18n, sub_tasks.part_of_line, <a> = <a href=href />, title)}
                <button type="button" class="action" on:click=out>
                    {t!(i18n, sub_tasks.take_out)}
                </button>
            </p>
            <ErrorLine error />
        })
    }
}

/// Under a parent's figures: how much of its own estimate its sub-tasks cover, and that time is
/// logged on them (T5, T6).
#[component]
pub(super) fn EffortSplit(task: RwSignal<Task>, sub_tasks: Signal<Vec<Task>>) -> impl IntoView {
    let i18n = use_i18n();
    move || {
        let task = task.get();
        if task.sub_tasks == 0 {
            return None;
        }
        // the estimates of its own sub-tasks that aren't rejected or skipped cover part of its own
        let covered: f64 = sub_tasks.with(|sub_tasks| {
            sub_tasks
                .iter()
                .filter(|sub_task| {
                    sub_task.parent_id == Some(task.id)
                        && !matches!(sub_task.state, TaskState::Rejected | TaskState::Skipped)
                })
                .filter_map(|sub_task| sub_task.effort)
                .sum()
        });
        let covered_minutes = effort::minutes(covered);
        let split = match task.own_effort.map(effort::minutes) {
            Some(own) if covered_minutes < own => {
                let rest = words::rounded(i18n, effort::hours(own - covered_minutes));
                let covered = words::rounded(i18n, covered);
                t!(i18n, sub_tasks.split_part, <b> = <b />, covered, rest).into_any()
            }
            Some(own) if covered_minutes == own => {
                let estimate = words::rounded(i18n, effort::hours(own));
                t!(i18n, sub_tasks.split_all, <b> = <b />, estimate).into_any()
            }
            Some(own) => {
                let estimate = words::rounded(i18n, effort::hours(own));
                let covered = words::rounded(i18n, covered);
                t!(i18n, sub_tasks.split_more, <b> = <b />, covered, estimate).into_any()
            }
            None if covered_minutes > 0 => {
                let covered = words::rounded(i18n, covered);
                t!(i18n, sub_tasks.split_only, <b> = <b />, covered).into_any()
            }
            None => ().into_any(),
        };
        Some(view! {
            <p class="effort-split">{split}" "{t!(i18n, sub_tasks.logged_on_them)}</p>
        })
    }
}

/// The task page's Sub-tasks section: how many there are, a quick add for another, and the open
/// ones as a category's list, dragged into order and tied among themselves (O1, O2), each followed
/// by its own. The closed ones show on request.
#[component]
pub(super) fn SubTasksSection(task: RwSignal<Task>, sub_tasks: Signal<Vec<Task>>) -> impl IntoView {
    let i18n = use_i18n();
    let show_closed = RwSignal::new(false);
    let open = Signal::derive(move || {
        sub_tasks.with(|sub_tasks| {
            sub_tasks
                .iter()
                .filter(|sub_task| sub_task.state == TaskState::Open)
                .cloned()
                .collect::<Vec<_>>()
        })
    });
    let closed = Signal::derive(move || {
        sub_tasks.with(|sub_tasks| {
            sub_tasks
                .iter()
                .filter(|sub_task| sub_task.state != TaskState::Open)
                .cloned()
                .collect::<Vec<_>>()
        })
    });
    let summary = move || {
        let open = open.with(Vec::len);
        let closed = closed.with(Vec::len);
        match (open, closed) {
            (0, 0) => None,
            (open, 0) => Some(t!(i18n, sub_tasks.count_open, count = move || open).into_any()),
            (open, closed) => {
                Some(t!(i18n, sub_tasks.count_both, open = open, closed = closed).into_any())
            }
        }
    };
    let (id, title, category_id, is_open) = task.with_untracked(|task| {
        (
            task.id,
            task.title.clone(),
            task.category_id,
            task.state == TaskState::Open,
        )
    });
    let add = is_open.then(|| {
        view! {
            <QuickAdd
                category=Signal::stored(Some(category_id))
                label=Signal::derive(move || t_string!(i18n, sub_tasks.add_field).to_owned())
                syntax=false
                parent=Some((id, title.clone()))
            />
        }
    });
    let closed_count = move || closed.with(Vec::len);
    view! {
        <section class="sub-tasks" aria-labelledby="sub-tasks-heading">
            <div class="sub-tasks-head">
                <h2 id="sub-tasks-heading">{t!(i18n, sub_tasks.heading)}</h2>
                <span>{summary}</span>
            </div>
            {add}
            <Show
                when=move || !open.with(Vec::is_empty)
                fallback=move || {
                    view! { <p class="sub-tasks-empty">{t!(i18n, sub_tasks.none_open)}</p> }
                }
            >
                <TaskList tasks=open view=ListView::Open />
            </Show>
            <Show when=move || { closed_count() > 0 }>
                <p class="task-list-more">
                    <button
                        type="button"
                        class="action"
                        aria-expanded=move || show_closed.get().to_string()
                        on:click=move |_| show_closed.update(|shown| *shown = !*shown)
                    >
                        {move || {
                            let count = closed_count();
                            t!(i18n, sub_tasks.closed_toggle, count = move || count)
                        }}
                    </button>
                </p>
                <Show when=move || show_closed.get()>
                    <TaskList tasks=closed view=ListView::Closed />
                </Show>
            </Show>
        </section>
    }
}

/// The open tasks a task can become a sub-task of, from Next up and Whenever.
async fn candidates() -> Vec<Task> {
    let query = RankedListQuery::default();
    let mut tasks = api::ranked_list(RankedList::NextUp, &query)
        .await
        .unwrap_or_default();
    tasks.extend(
        api::ranked_list(RankedList::Whenever, &query)
            .await
            .unwrap_or_default(),
    );
    tasks
}

/// How many matches the "Part of" field lists at most.
const MATCHES: usize = 6;

/// The "Part of" field: type to find an open task to make this one a sub-task of, or choose
/// None (T7). `excluded` are the task itself and its own sub-tasks, which can't be its parent.
#[component]
pub(super) fn PartOfField(
    value: RwSignal<Option<Parent>>,
    #[prop(into)] excluded: Signal<HashSet<i64>>,
) -> impl IntoView {
    let i18n = use_i18n();
    let input = NodeRef::<Input>::new();
    let text = RwSignal::new(value.with_untracked(|value| {
        value
            .as_ref()
            .map(|parent| parent.title.clone())
            .unwrap_or_default()
    }));
    let searching = RwSignal::new(false);
    let active = RwSignal::new(0_usize);
    let tasks = LocalResource::new(candidates);

    let matches = Memo::new(move |_| {
        let query = text.get().trim().to_lowercase();
        let excluded = excluded.get();
        let mut found: Vec<Task> = tasks.get().unwrap_or_default();
        found.retain(|task| {
            !excluded.contains(&task.id) && task.title.to_lowercase().contains(&query)
        });
        found.truncate(MATCHES);
        found
    });
    // the options: None first, then the matching tasks
    let options = move || {
        let mut options = vec![None];
        options.extend(matches.get().into_iter().map(Some));
        options
    };
    let choose = move |task: Option<Task>| {
        let parent = task.map(|task| Parent {
            id: task.id,
            title: task.title,
        });
        text.set(parent.as_ref().map(|p| p.title.clone()).unwrap_or_default());
        value.set(parent);
        searching.set(false);
    };
    let keydown = move |event: KeyboardEvent| {
        on_key(&event, options().len(), searching, active, || {
            choose(options().get(active.get_untracked()).cloned().flatten());
        });
    };
    view! {
        <div class="form-field">
            <label class="form-label" for="task-part-of">{t!(i18n, sub_tasks.part_of_label)}</label>
            <div class="form-search">
                <input
                    class="form-input"
                    id="task-part-of"
                    type="text"
                    role="combobox"
                    autocomplete="off"
                    aria-autocomplete="list"
                    aria-controls="part-of-options"
                    aria-expanded=move || searching.get().to_string()
                    aria-activedescendant=move || {
                        searching.get().then(|| format!("part-of-{}", active.get()))
                    }
                    placeholder=move || t_string!(i18n, sub_tasks.part_of_placeholder)
                    node_ref=input
                    prop:value=text
                    on:input=move |event| {
                        let typed = event_target_value(&event);
                        if typed.trim().is_empty() {
                            value.set(None);
                        }
                        text.set(typed);
                        active.set(usize::from(value.with_untracked(Option::is_none)));
                        searching.set(true);
                    }
                    on:focus=move |_| searching.set(true)
                    on:blur=move |_| {
                        searching.set(false);
                        // what was typed but not chosen gives way to what is chosen
                        text.set(value.get_untracked().map(|parent| parent.title).unwrap_or_default());
                    }
                    on:keydown=keydown
                />
                <ul
                    class="form-search-results"
                    id="part-of-options"
                    role="listbox"
                    aria-label=move || t_string!(i18n, sub_tasks.part_of_label)
                    hidden=move || !searching.get()
                >
                    <PartOfOptions options=Signal::derive(options) active choose=Callback::new(choose) />
                </ul>
            </div>
            <span class="form-hint">{t!(i18n, sub_tasks.part_of_hint)}</span>
        </div>
    }
}

/// What a key does in the "Part of" field: the arrows move through the `count` options, Enter
/// chooses the active one, and Escape closes the list.
fn on_key(
    event: &KeyboardEvent,
    count: usize,
    searching: RwSignal<bool>,
    active: RwSignal<usize>,
    choose: impl FnOnce(),
) {
    match event.key().as_str() {
        "ArrowDown" => {
            event.prevent_default();
            searching.set(true);
            active.update(|active| *active = (*active + 1).min(count - 1));
        }
        "ArrowUp" => {
            event.prevent_default();
            active.update(|active| *active = active.saturating_sub(1));
        }
        "Enter" if searching.get_untracked() => {
            event.prevent_default();
            choose();
        }
        "Escape" if searching.get_untracked() => {
            event.prevent_default();
            searching.set(false);
        }
        _ => {}
    }
}

/// The options under the "Part of" field: None, then the tasks that match what was typed, each
/// with its category.
#[component]
fn PartOfOptions(
    options: Signal<Vec<Option<Task>>>,
    active: RwSignal<usize>,
    choose: Callback<Option<Task>>,
) -> impl IntoView {
    let i18n = use_i18n();
    let app = use_app();
    move || {
        options
            .get()
            .into_iter()
            .enumerate()
            .map(|(index, task)| {
                let is_active = move || active.get() == index;
                let (label, detail) = match &task {
                    None => (
                        t_string!(i18n, sub_tasks.part_of_none).to_owned(),
                        t_string!(i18n, sub_tasks.part_of_none_detail).to_owned(),
                    ),
                    Some(task) => (
                        task.title.clone(),
                        app.category(task.category_id)
                            .map(|category| category_name(&category))
                            .unwrap_or_default(),
                    ),
                };
                view! {
                    <li
                        class="form-search-option"
                        class:is-none=task.is_none()
                        class:is-active=is_active
                        role="option"
                        id=format!("part-of-{index}")
                        aria-selected=move || is_active().to_string()
                        // chosen before the field loses the focus
                        on:mousedown=move |event| {
                            event.prevent_default();
                            choose.run(task.clone());
                        }
                    >
                        <b>{label}</b>
                        <span>{detail}</span>
                    </li>
                }
            })
            .collect_view()
    }
}
