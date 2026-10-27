use eventually_api::{Place, Section, Task, TaskState};
use leptos::html::Button;
use leptos::prelude::*;
use leptos::task::spawn_local;

use crate::api::{self, ApiError};
use crate::components::check_in::{CheckInChooser, CheckInLogged, Logged, log_work};
use crate::components::drag::{Drag, DropLine, GRIP_HINT, Grip};
use crate::components::ordering::{Ghost, Move, Moved, OrderActions, focus_move};
use crate::components::{ErrorLine, Icon, IconName};
use crate::format;
use crate::i18n::{t, t_string, use_i18n};
use crate::order::{self, Sections, Target};
use crate::state::{AppState, date_locale, use_app};
use crate::words::{self, DeadlineText};

/// Which tasks a list shows; the columns and actions follow from it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ListView {
    /// Open tasks that have started: due date and remaining effort, and every action.
    Open,
    /// Open tasks before their start date (T8): when they start instead of when they're due.
    Upcoming,
    /// Completed and rejected tasks: when they were closed and the time spent.
    Closed,
}

/// What the last action on the list did, announced under it.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Done {
    Completed(String),
    Rejected(String),
}

/// What the list's live region last read out about the order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Announcement {
    /// Where a task went.
    Moved(i64),
    /// A drag was cancelled.
    Cancelled,
}

/// The state rows share: which is selected, which is asking how long, the last check-in, and
/// the order and the task in hand.
#[derive(Clone, Copy)]
struct Rows {
    view: Signal<ListView>,
    sections: Memo<Sections>,
    selected: RwSignal<Option<i64>>,
    choosing: RwSignal<Option<i64>>,
    logged: RwSignal<Option<Logged>>,
    busy: RwSignal<bool>,
    done: RwSignal<Option<Done>>,
    error: RwSignal<Option<ApiError>>,
    /// The task whose note says where it moved.
    moved: RwSignal<Option<i64>>,
    announcement: RwSignal<Option<Announcement>>,
    /// A move the server took, waiting for the list to come back with it, and the action to
    /// focus again then.
    pending_move: StoredValue<Option<(i64, Option<Move>)>>,
    drag: Drag,
}

/// The tasks of one category as a list (V1). Open tasks come in three sections (C4): those with a
/// deadline, the ones in order, dragged by their grip and tied by dropping one onto another
/// (O1, O2), and Unranked (O4). Selecting a row opens its note with the actions, as in the Next
/// up sheet; "Worked on it" asks how long right there (T5). Styles:
/// `style/components/task-list.css` and `style/components/check-in.css`.
#[component]
pub(crate) fn TaskList(
    #[prop(into)] tasks: Signal<Vec<Task>>,
    #[prop(into)] view: Signal<ListView>,
) -> impl IntoView {
    let i18n = use_i18n();
    let sections = Memo::new(move |_| Sections::of(tasks.get()));
    // the list's one live region says either what happened to a task or where the order went
    let done = RwSignal::new(None);
    let announcement = RwSignal::new(None);
    let cancelled = Callback::new(move |()| {
        done.set(None);
        announcement.set(Some(Announcement::Cancelled));
    });
    let rows = Rows {
        view,
        sections,
        selected: RwSignal::new(None),
        choosing: RwSignal::new(None),
        logged: RwSignal::new(None),
        busy: RwSignal::new(false),
        done,
        error: RwSignal::new(None),
        moved: RwSignal::new(None),
        announcement,
        pending_move: StoredValue::new(None),
        drag: Drag::new(
            Signal::derive(move || sections.with(Sections::groups)),
            cancelled,
        ),
    };
    // once the list comes back after a move, the note says where the task went
    Effect::new(move || {
        tasks.track();
        if let Some((id, focus)) = rows.pending_move.try_update_value(Option::take).flatten() {
            rows.moved.set(Some(id));
            rows.done.set(None);
            rows.announcement.set(Some(Announcement::Moved(id)));
            focus_move(id, focus);
        }
    });

    let body = move || match view.get() {
        ListView::Open => view! { <OpenSections rows /> }.into_any(),
        ListView::Upcoming | ListView::Closed => view! { <FlatList tasks rows /> }.into_any(),
    };
    let done_news = move || {
        rows.done.get().map(|done| match done {
            Done::Completed(title) => {
                t!(i18n, tasks.completed_status, <b> = <b />, title).into_any()
            }
            Done::Rejected(title) => t!(i18n, tasks.rejected_status, <b> = <b />, title).into_any(),
        })
    };

    let order_news = move || {
        announcement.get().map(|news| match news {
            Announcement::Moved(id) => view! { <Moved id sections /> }.into_any(),
            Announcement::Cancelled => t!(i18n, order.cancelled).into_any(),
        })
    };

    view! {
        {body}
        <Ghost drag=rows.drag sections />
        <p class="task-list-status" role="status">
            {done_news}
            // already on screen in the task's note
            {move || order_news().map(|news| view! { <span class="sr-only">{news}</span> })}
        </p>
        <ErrorLine error=rows.error />
    }
}

/// Tasks that haven't started yet or are closed: one list, with no order to change.
#[component]
fn FlatList(tasks: Signal<Vec<Task>>, rows: Rows) -> impl IntoView {
    let i18n = use_i18n();
    let view = rows.view;
    let list = move || {
        tasks
            .get()
            .into_iter()
            .map(|task| view! { <TaskRow task rows /> })
            .collect_view()
    };
    let when_column = move || match view.get() {
        ListView::Open => t!(i18n, tasks.column_due).into_any(),
        ListView::Upcoming => t!(i18n, tasks.column_starts).into_any(),
        ListView::Closed => t!(i18n, tasks.column_closed).into_any(),
    };
    let effort_column = move || match view.get() {
        ListView::Closed => t!(i18n, tasks.column_spent).into_any(),
        _ => t!(i18n, tasks.column_left).into_any(),
    };
    view! {
        <section class="task-list" aria-label=move || t_string!(i18n, tasks.label)>
            <div class="task-list-head" aria-hidden="true">
                <span></span>
                <span>{t!(i18n, tasks.column_task)}</span>
                <span>{when_column}</span>
                <span class="is-num">{effort_column}</span>
            </div>
            <ol class="task-list-rows">{list}</ol>
        </section>
    }
}

/// The open tasks in their three sections (C4). The deadline section shows only when it has
/// tasks; Unranked also shows while a task is in hand, to drop it back into.
#[component]
fn OpenSections(rows: Rows) -> impl IntoView {
    let i18n = use_i18n();
    let sections = rows.sections;
    let drag = rows.drag;
    let task_rows = move |tasks: &[Task]| {
        tasks
            .iter()
            .map(|task| view! { <TaskRow task=task.clone() rows /> })
            .collect_view()
    };
    let deadline_rows = move || sections.with(|sections| task_rows(&sections.deadline));
    let ordered_rows = move || {
        sections.with(|sections| {
            sections
                .ordered
                .iter()
                .map(|group| match group.as_slice() {
                    [task] => view! { <TaskRow task=task.clone() rows /> }.into_any(),
                    _ => view! { <Tie group=group.clone() rows /> }.into_any(),
                })
                .collect_view()
        })
    };
    let unranked_rows = move || sections.with(|sections| task_rows(&sections.unranked));
    let no_order = move || sections.with(|sections| sections.ordered.is_empty());
    let no_unranked = move || sections.with(|sections| sections.unranked.is_empty());

    view! {
        <Show when=move || sections.with(|sections| !sections.deadline.is_empty())>
            <section
                class="task-list"
                data-section="deadline"
                aria-label=move || section_label(i18n, Section::Deadline)
            >
                <SectionHead section=Section::Deadline />
                <ol class="task-list-rows">{deadline_rows}</ol>
            </section>
        </Show>
        <Show when=move || !no_order() || !no_unranked()>
            <section
                class="task-list"
                data-section="ordered"
                class:is-drop-target=move || drag.target.get() == Target::First
                aria-label=move || section_label(i18n, Section::Ordered)
            >
                <SectionHead section=Section::Ordered />
                <ol class="task-list-rows">{ordered_rows}</ol>
                <Show when=no_order>
                    <p class="task-list-empty">{t!(i18n, order.empty_order, <b> = <b />)}</p>
                </Show>
                <DropLine section=Section::Ordered drag />
            </section>
        </Show>
        <Show when=move || !no_unranked() || drag.lifted.get().is_some()>
            <section
                class="task-list"
                data-section="unranked"
                class:is-drop-target=move || drag.target.get() == Target::Unranked && no_unranked()
                aria-label=move || section_label(i18n, Section::Unranked)
            >
                <SectionHead section=Section::Unranked />
                <ol class="task-list-rows">{unranked_rows}</ol>
                <Show when=no_unranked>
                    <p class="task-list-empty">{t!(i18n, order.empty_unranked)}</p>
                </Show>
                <DropLine section=Section::Unranked drag />
            </section>
        </Show>
        <p class="sr-only" id=GRIP_HINT>{t!(i18n, order.grip_hint)}</p>
    }
}

/// Tied tasks: about as important, at one place in the order, held by an ink bracket (O1).
#[component]
fn Tie(group: Vec<Task>, rows: Rows) -> impl IntoView {
    let i18n = use_i18n();
    let ids: Vec<i64> = group.iter().map(|task| task.id).collect();
    let is_target = move || matches!(rows.drag.target.get(), Target::TieWith(with) if with.iter().any(|id| ids.contains(id)));
    let tasks = group
        .into_iter()
        .map(|task| view! { <TaskRow task rows tied=true /> })
        .collect_view();
    view! {
        <li class="task-list-tie" class:is-tie-target=is_target>
            <span class="sr-only">{t!(i18n, order.tied)}</span>
            <ol>{tasks}</ol>
        </li>
    }
}

/// A section's head: its name over the 2px ink rule, and the columns it has.
#[component]
fn SectionHead(section: Section) -> impl IntoView {
    let i18n = use_i18n();
    let due = (section == Section::Deadline).then_some(t!(i18n, tasks.column_due));
    view! {
        <div class="task-list-head" aria-hidden="true">
            <span></span>
            <span class="task-list-section">{move || section_label(i18n, section)}</span>
            <span>{due}</span>
            <span class="is-num">{t!(i18n, tasks.column_left)}</span>
        </div>
    }
}

fn section_label(
    i18n: leptos_i18n::I18nContext<crate::i18n::Locale>,
    section: Section,
) -> &'static str {
    match section {
        Section::Deadline => t_string!(i18n, order.with_deadline),
        Section::Ordered => t_string!(i18n, order.in_order),
        Section::Unranked => t_string!(i18n, order.unranked),
    }
}

/// Places a task through the API; once the list comes back, its note says where it went and the
/// focus returns to `focus`, the move that sent it there.
fn send_place(rows: &Rows, app: AppState, id: i64, place: Place, focus: Option<Move>) {
    let rows = *rows;
    rows.selected.set(Some(id));
    rows.choosing.set(None);
    rows.logged.set(None);
    rows.moved.set(None);
    spawn_local(async move {
        match api::place_task(id, &place).await {
            Ok(_) => {
                rows.error.set(None);
                rows.pending_move.set_value(Some((id, focus)));
                app.tasks_changed();
            }
            Err(failure) => rows.error.set(Some(failure)),
        }
    });
}

#[component]
fn TaskRow(
    task: Task,
    rows: Rows,
    /// Part of a tie, whose bracket is drawn around the group.
    #[prop(optional)]
    tied: bool,
) -> impl IntoView {
    let i18n = use_i18n();
    let app = use_app();
    let today = app.today();
    let time_zone = app.time_zone();
    let locale = date_locale(i18n.get_locale_untracked());
    let id = task.id;
    let view_kind = rows.view.get_untracked();
    let is_open = task.state == TaskState::Open;

    let closed_on = task
        .closed
        .map(|closed| format::date(format::date_in(closed, &time_zone), today, locale));
    let when = match (view_kind, task.state, closed_on) {
        (_, TaskState::Completed, Some(on)) => Some(t!(i18n, tasks.completed_on, on).into_any()),
        (_, TaskState::Rejected, Some(on)) => Some(t!(i18n, tasks.rejected_on, on).into_any()),
        (ListView::Upcoming, _, _) => task.start_date.map(|date| {
            view! {
                <span class="task-list-due-label">{t!(i18n, tasks.starts)}" "</span>
                {format::date(date, today, locale)}
            }
            .into_any()
        }),
        _ => task.deadline.map(|deadline| {
            view! {
                <span class="task-list-due-label">{t!(i18n, tasks.due)}" "</span>
                <DeadlineText deadline today />
            }
            .into_any()
        }),
    };
    let effort = match (view_kind, task.remaining_effort) {
        (ListView::Closed, _) => (task.time_spent > 0.0).then(|| {
            view! {
                <span class="sr-only">{t!(i18n, tasks.spent_label)}" "</span>
                {words::exact(i18n, task.time_spent)}
            }
            .into_any()
        }),
        (_, Some(left)) => Some(
            view! {
                <span class="sr-only">{t!(i18n, tasks.left_label)}" "</span>
                {words::rounded(i18n, left)}
            }
            .into_any(),
        ),
        (_, None) => Some(
            view! {
                <span class="sr-only">{t!(i18n, tasks.no_estimate_label)}</span>
                <span aria-hidden="true">"—"</span>
            }
            .into_any(),
        ),
    };
    let unestimated_tag = (task.effort.is_none() && is_open)
        .then(|| view! { <span class="tag">{t!(i18n, effort.no_estimate)}</span> });

    let (estimate, remaining, time_spent, deadline) = (
        task.effort,
        task.remaining_effort,
        task.time_spent,
        task.deadline,
    );
    let facts = move || {
        let spent = (time_spent > 0.0).then(|| words::exact(i18n, time_spent));
        let effort = match (estimate, remaining, spent) {
            (Some(estimate), Some(left), Some(spent)) => {
                let estimate = words::rounded(i18n, estimate);
                let left = words::rounded(i18n, left);
                t!(i18n, tasks.left_of, <b> = <b />, left, estimate, spent).into_any()
            }
            (Some(estimate), Some(left), None) => {
                let estimate = words::rounded(i18n, estimate);
                let left = words::rounded(i18n, left);
                t!(i18n, tasks.left_of_nothing_logged, <b> = <b />, left, estimate).into_any()
            }
            (_, _, Some(spent)) => t!(i18n, tasks.unestimated_spent, <b> = <b />, spent).into_any(),
            (_, _, None) => t!(i18n, tasks.unestimated, <b> = <b />).into_any(),
        };
        let due = deadline
            .filter(|_| view_kind == ListView::Upcoming)
            .map(|deadline| {
                view! { " " {t!(i18n, tasks.due_on, due = move || view! { <DeadlineText deadline today /> })} }
            });
        view! { <p class="task-list-facts">{effort}{due}</p> }
    };

    let title = task.title.clone();
    let close = move |reject: bool| {
        let title = title.clone();
        move |_| {
            let title = title.clone();
            spawn_local(async move {
                let result = if reject {
                    api::reject_task(id).await
                } else {
                    api::complete_task(id).await
                };
                match result {
                    Ok(_) => {
                        rows.error.set(None);
                        rows.announcement.set(None);
                        rows.done.set(Some(if reject {
                            Done::Rejected(title)
                        } else {
                            Done::Completed(title)
                        }));
                        rows.selected.set(None);
                        rows.logged.set(None);
                        app.tasks_changed();
                    }
                    Err(failure) => rows.error.set(Some(failure)),
                }
            });
        }
    };

    let log = Callback::new(move |minutes: Option<i64>| {
        rows.busy.set(true);
        spawn_local(async move {
            match log_work(id, minutes).await {
                Ok(logged) => {
                    rows.error.set(None);
                    rows.logged.set(Some(logged));
                    rows.choosing.set(None);
                    app.tasks_changed();
                }
                Err(failure) => rows.error.set(Some(failure)),
            }
            rows.busy.set(false);
        });
    });
    // after Cancel, the focus goes back to "Worked on it"
    let worked = NodeRef::<Button>::new();
    let refocus = StoredValue::new(false);
    Effect::new(move || {
        if let Some(button) = worked.get()
            && refocus.get_value()
        {
            refocus.set_value(false);
            let _ = button.focus();
        }
    });
    let cancel = Callback::new(move |()| {
        refocus.set_value(true);
        rows.choosing.set(None);
    });
    let undo = Callback::new(move |()| {
        let Some(logged) = rows.logged.get_untracked() else {
            return;
        };
        spawn_local(async move {
            match api::undo_check_in(id, logged.check_in.id).await {
                Ok(()) => {
                    rows.error.set(None);
                    refocus.set_value(true);
                    rows.logged.set(None);
                    app.tasks_changed();
                }
                Err(failure) => rows.error.set(Some(failure)),
            }
        });
    });

    let can_log = is_open && view_kind == ListView::Open;
    let edit_label = edit_label(i18n, &task.title);
    let actions = move || {
        if rows.choosing.get() == Some(id) {
            return view! { <CheckInChooser on_log=log on_cancel=cancel busy=rows.busy /> }
                .into_any();
        }
        let close = close.clone();
        view! {
            <p class="task-list-actions">
                {can_log
                    .then(|| {
                        view! {
                            <button
                                type="button"
                                class="action"
                                node_ref=worked
                                on:click=move |_| rows.choosing.set(Some(id))
                            >
                                <Icon name=IconName::Clock />
                                {t!(i18n, check_in.worked_on_it)}
                            </button>
                            <button type="button" class="action" on:click=close(false)>
                                <Icon name=IconName::Check />
                                {t!(i18n, tasks.complete)}
                            </button>
                            <button type="button" class="action" on:click=close(true)>
                                <Icon name=IconName::Reject />
                                {t!(i18n, tasks.reject)}
                            </button>
                        }
                    })}
                <a class="action" href=format!("/tasks/{id}") aria-label=edit_label.clone()>
                    {t!(i18n, tasks.edit)}
                </a>
            </p>
        }
        .into_any()
    };
    let note_text = move || match rows.logged.get() {
        Some(logged) if logged.task.id == id => view! {
            <CheckInLogged logged on_undo=undo set_left_href=format!("/tasks/{id}") />
        }
        .into_any(),
        _ if rows.moved.get() == Some(id) => view! {
            <p class="task-list-moved">
                <Moved id sections=rows.sections />
            </p>
        }
        .into_any(),
        _ => facts().into_any(),
    };
    let ordering = (view_kind == ListView::Open && is_open)
        .then_some(task.section)
        .flatten()
        .filter(|section| *section != Section::Deadline)
        .map(|_| Ordering::new(&rows, id, &task.title));
    let grip = ordering.as_ref().map(Ordering::grip);
    let order_actions = ordering.map(Ordering::actions);

    let select_label = {
        let title = task.title.clone();
        move || t_string!(i18n, tasks.select, title = title.clone())
    };
    view! {
        <li
            class="task-list-row"
            data-id=id
            class:is-lifted=move || rows.drag.lifted.get() == Some(id)
            class:is-tie-target=move || {
                !tied && matches!(rows.drag.target.get(), Target::TieWith(with) if with == [id])
            }
            class:is-closed=!is_open
            class:is-rejected=task.state == TaskState::Rejected
            class:is-upcoming=view_kind == ListView::Upcoming
            class:is-selected=move || rows.selected.get() == Some(id)
        >
            <input
                type="radio"
                name="task-list"
                aria-label=select_label
                prop:checked=move || rows.selected.get() == Some(id)
                on:change=move |_| {
                    rows.selected.set(Some(id));
                    rows.choosing.set(None);
                    rows.logged.set(None);
                    rows.moved.set(None);
                }
            />
            {grip}
            <span class="task-list-title">{task.title.clone()}{unestimated_tag}</span>
            <span class="task-list-due">{when}</span>
            <span class="task-list-left">{effort}</span>
            <div class="task-list-note">
                {note_text}
                {actions}
                {order_actions}
            </div>
        </li>
    }
}

/// How a row in the order or in Unranked is moved: by its grip, or by the moves in its note.
struct Ordering {
    rows: Rows,
    app: AppState,
    id: i64,
    grip_label: String,
}

impl Ordering {
    fn new(rows: &Rows, id: i64, title: &str) -> Self {
        let i18n = use_i18n();
        let title = title.to_owned();
        Self {
            rows: *rows,
            app: use_app(),
            id,
            grip_label: t_string!(i18n, order.grip, title).to_string(),
        }
    }

    fn grip(&self) -> impl IntoView + use<> {
        let Self { rows, app, id, .. } = *self;
        // a tap selects the task and takes the keyboard to its moves
        let on_tap = Callback::new(move |()| {
            rows.selected.set(Some(id));
            rows.choosing.set(None);
            rows.logged.set(None);
            rows.moved.set(None);
            focus_move(id, None);
        });
        let on_drop = Callback::new(move |target: Target| match target.place() {
            Some(place) => send_place(&rows, app, id, place, None),
            None => rows.selected.set(Some(id)),
        });
        view! { <Grip id label=self.grip_label.clone() drag=rows.drag on_tap on_drop /> }
    }

    fn actions(self) -> impl IntoView {
        let Self { rows, app, id, .. } = self;
        let moves = rows
            .sections
            .with_untracked(|sections| order::moves(&sections.groups(), id));
        let on_move = Callback::new(move |(kind, place): (Move, Place)| {
            send_place(&rows, app, id, place, Some(kind));
        });
        view! { <OrderActions moves on_move /> }
    }
}

fn edit_label(i18n: leptos_i18n::I18nContext<crate::i18n::Locale>, title: &str) -> String {
    let title = title.to_owned();
    t_string!(i18n, tasks.edit_named, title).to_string()
}
