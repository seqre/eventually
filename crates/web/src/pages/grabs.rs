//! Up for grabs, at `/up-for-grabs` (P11): the tasks of shared categories nobody has taken on,
//! with a deadline as in Next up and then without one as in Whenever. Claiming one assigns it to
//! the reader. Styles: `style/components/grabs.css`.

use eventually_api::{Task, Update, UpdateTask, Why};
use leptos::prelude::*;
use leptos::task::spawn_local;

use crate::api::{self, ApiError};
use crate::components::{DueText, ErrorLine, PageHead, ServerError};
use crate::family::Family;
use crate::i18n::{t, t_string, use_i18n};
use crate::state::use_app;
use crate::tree;
use crate::words;

/// A task the reader just claimed, which has left the list.
#[derive(Debug, Clone, PartialEq)]
struct Claimed {
    id: i64,
    title: String,
    /// Whether it has a deadline, so it went to Next up rather than Whenever.
    dated: bool,
}

#[component]
pub(crate) fn UpForGrabsPage() -> impl IntoView {
    let i18n = use_i18n();
    let app = use_app();
    let claimed = RwSignal::new(None::<Claimed>);
    let error = RwSignal::new(None::<ApiError>);

    let tasks = move || {
        app.up_for_grabs
            .get()
            .map(|result| result.map(|tasks| Family::of(tasks).roots))
    };
    let lede = move || match tasks()? {
        Ok(tasks) if tasks.is_empty() && !app.shares_any() => {
            Some(t!(i18n, grabs.not_shared).into_any())
        }
        Ok(tasks) if tasks.is_empty() => Some(t!(i18n, grabs.empty).into_any()),
        Ok(tasks) => {
            let count = tasks.len();
            Some(t!(i18n, grabs.lede, <b> = <b />, count = move || count).into_any())
        }
        Err(_) => Some(view! { <ServerError /> }.into_any()),
    };
    let undo = move |_| {
        let Some(task) = claimed.get_untracked() else {
            return;
        };
        let update = UpdateTask {
            assignee_id: Update::Clear,
            ..UpdateTask::default()
        };
        spawn_local(async move {
            match api::update_task(task.id, &update).await {
                Ok(_) => {
                    error.set(None);
                    claimed.set(None);
                    app.tasks_changed();
                }
                Err(failure) => error.set(Some(failure)),
            }
        });
    };
    let claimed_line = move || {
        claimed.get().map(|task| {
            let title = task.title.clone();
            let line = if task.dated {
                t!(i18n, grabs.claimed_next_up, <b> = <b />, title).into_any()
            } else {
                t!(i18n, grabs.claimed_whenever, <b> = <b />, title).into_any()
            };
            view! {
                <p class="grabs-claimed" role="status">
                    {line}" "
                    <button type="button" class="action" on:click=undo>{t!(i18n, grabs.undo)}</button>
                </p>
            }
        })
    };
    let sections = move || {
        let tasks = tasks()?.ok()?;
        let (dated, undated): (Vec<Task>, Vec<Task>) = tasks
            .into_iter()
            .partition(|task| matches!(task.why, Some(Why::Deadline { .. })));
        let section = |tasks: Vec<Task>, dated: bool| {
            (!tasks.is_empty()).then(|| {
                let heading = if dated {
                    t!(i18n, grabs.with_deadline).into_any()
                } else {
                    t!(i18n, grabs.whenever).into_any()
                };
                let items = tasks
                    .into_iter()
                    .map(|task| view! { <GrabsItem task claimed error /> })
                    .collect_view();
                view! {
                    <section class="grabs-section">
                        <h2 class="grabs-head">{heading}</h2>
                        <ol class="grabs-list">{items}</ol>
                    </section>
                }
            })
        };
        Some(view! { {section(dated, true)} {section(undated, false)} })
    };

    view! {
        <PageHead title=Signal::derive(move || t_string!(i18n, nav.up_for_grabs).to_owned())>
            {lede}
        </PageHead>
        {claimed_line}
        <ErrorLine error />
        {sections}
    }
}

#[component]
fn GrabsItem(
    task: Task,
    claimed: RwSignal<Option<Claimed>>,
    error: RwSignal<Option<ApiError>>,
) -> impl IntoView {
    let i18n = use_i18n();
    let app = use_app();
    let id = task.id;
    let dated = matches!(task.why, Some(Why::Deadline { .. }));
    let category = tree::path(&app.category_list(), task.category_id).join(" → ");
    let title = task.title.clone();
    let claim = {
        let title = title.clone();
        move |_| {
            let title = title.clone();
            spawn_local(async move {
                match api::claim_task(id).await {
                    Ok(_) => {
                        error.set(None);
                        claimed.set(Some(Claimed { id, title, dated }));
                        app.tasks_changed();
                    }
                    Err(failure) => error.set(Some(failure)),
                }
            });
        }
    };
    let claim_label = {
        let title = title.clone();
        move || t_string!(i18n, grabs.claim_named, title = title.clone())
    };
    let due = task.deadline.map(|deadline| {
        let (due, effective) = (task.due, task.effective_due);
        view! {
            <span class="sr-only">{t!(i18n, tasks.due)}" "</span>
            <DueText deadline due effective />
        }
    });
    let left = match task.remaining_effort {
        Some(left) => words::rounded(i18n, left).into_any(),
        None => view! { <span class="tag">{t!(i18n, effort.no_estimate)}</span> }.into_any(),
    };
    view! {
        <li class="grabs-item">
            <span class="grabs-text">
                <a class="grabs-title" href=format!("/tasks/{id}")>{title}</a>
                <span class="grabs-meta">{category}</span>
            </span>
            <span class="grabs-due">{due}</span>
            <span class="grabs-left">{left}</span>
            <button type="button" class="action" aria-label=claim_label on:click=claim>
                {t!(i18n, grabs.claim)}
            </button>
        </li>
    }
}
