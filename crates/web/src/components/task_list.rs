use std::collections::{HashMap, HashSet};

use eventually_api::{Place, Section, Task, TaskState, Why};
use leptos::html::Button;
use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos_router::hooks::use_location;

use crate::api::{self, ApiError};
use crate::components::check_in::{CheckInChooser, CheckInLogged, Logged, Work, log_work};
use crate::components::closed_line::{self, Closing};
use crate::components::drag::{Drag, DropLine, GRIP_HINT, Grip};
use crate::components::ordering::{Ghost, Move, Moved, OrderActions, focus_move};
use crate::components::{
    DescriptionMark, DueText, ErrorLine, Icon, IconName, PaceMarks, PaceReason, PersonMark,
    QuickAdd, RepeatMark, TimerActions, TimerMark, TimerStop, WhyLine, WhyMath,
};
use crate::deadline;
use crate::family::{self, Family};
use crate::format;
use crate::i18n::{t, t_string, use_i18n};
use crate::order::{self, Sections, Target};
use crate::ranking::{self, Place as ListPlace};
use crate::state::{AppState, category_name, date_locale, use_app};
use crate::words;

/// Which tasks a list shows; the columns and actions follow from it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ListView {
    /// Open tasks that have started: due date and remaining effort, and every action.
    Open,
    /// Open tasks before their start date (T8): when they start instead of when they're due.
    Upcoming,
    /// Completed and rejected tasks: when they were closed and the time spent.
    Closed,
    /// A parent category's whole subtree, merged (C5): its open tasks in the same sections, each
    /// with its category, and the order only shown, since each category keeps its own.
    Merged,
    /// A list across categories, numbered, each task saying why it is where it is (P6–P8, P12).
    Ranked(Ranking),
}

/// Which list across categories a ranked list is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Ranking {
    /// Tasks with a deadline, by deadline pressure (P7).
    NextUp,
    /// Tasks without a deadline, the categories' orders merged, Unranked last (P8).
    Whenever,
    /// Tasks with a small first estimate: with a deadline, then without (P12).
    QuickWins,
}

impl ListView {
    /// Whether rows say which category they're in: lists of more than one category.
    fn shows_category(self) -> bool {
        matches!(self, Self::Merged | Self::Ranked(_))
    }

    /// Whether open tasks can be logged on and closed from the list.
    fn acts(self) -> bool {
        !matches!(self, Self::Upcoming | Self::Closed)
    }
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
    /// The task under the pointer, in the list or elsewhere, such as Next up's profile.
    hovered: RwSignal<Option<i64>>,
    /// The row that shows the task under the pointer, which lights up when it is elsewhere.
    previewed: Memo<Option<i64>>,
    choosing: RwSignal<Option<i64>>,
    /// The task whose note has the chooser open with what the timer measured (T5).
    stopping: RwSignal<Option<i64>>,
    logged: RwSignal<Option<Logged>>,
    busy: RwSignal<bool>,
    error: RwSignal<Option<ApiError>>,
    /// The task whose note says where it moved.
    moved: RwSignal<Option<i64>>,
    announcement: RwSignal<Option<Announcement>>,
    /// A move the server took, waiting for the list to come back with it, and the action to
    /// focus again then.
    pending_move: StoredValue<Option<(i64, Option<Move>)>>,
    drag: Drag,
    /// The tasks the list ranks, in its order, for the tasks ranked around one (P6).
    tasks: Signal<Vec<Task>>,
    /// The numbers in a ranked list's rank column.
    places: Memo<HashMap<i64, ListPlace>>,
    /// The tasks Next up ranks that are due later (P7), under the list once asked for.
    later: Memo<HashSet<i64>>,
    /// The task whose math is open under its note.
    why_open: RwSignal<Option<i64>>,
    /// The list's tasks, each followed by its sub-tasks (T6).
    family: Memo<Family>,
    /// The parents whose sub-tasks are folded away, as this browser remembers them.
    folded: RwSignal<HashSet<i64>>,
    /// The task whose note has the field for adding a sub-task open.
    adding: RwSignal<Option<i64>>,
    /// The task with open sub-tasks whose note asks whether to close them too, and whether the
    /// question is about rejecting it.
    asking: RwSignal<Option<(i64, bool)>>,
}

impl Rows {
    /// The order a task is moved in: the list's for a task it ranks, or its siblings' for a
    /// sub-task that follows its parent.
    fn scope(self, id: i64) -> Signal<Sections> {
        let parent = self.family.with_untracked(|family| {
            family
                .task(id)
                .and_then(|task| task.parent_id)
                .filter(|&parent| family.task(parent).is_some())
        });
        match parent {
            None => self.sections.into(),
            Some(parent) => Signal::derive(move || {
                Sections::of(self.family.with(|family| family.children(parent).to_vec()))
            }),
        }
    }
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
    /// The selected task, for a page that shows it elsewhere too, such as Next up's profile.
    #[prop(optional)]
    selected: Option<RwSignal<Option<i64>>>,
    /// The task under the pointer, for the same.
    #[prop(optional)]
    hovered: Option<RwSignal<Option<i64>>>,
    /// Whether the list of tasks that haven't started is a section under the open ones, headed
    /// by its name.
    #[prop(optional)]
    section: bool,
) -> impl IntoView {
    let i18n = use_i18n();
    let family = Memo::new(move |_| Family::of(tasks.get()));
    // only the tasks the list ranks have a place in it; sub-tasks follow their parent
    let roots = Signal::derive(move || family.with(|family| family.roots.clone()));
    let sections = Memo::new(move |_| Sections::of(roots.get()));
    let announcement = RwSignal::new(None);
    let cancelled = Callback::new(move |()| announcement.set(Some(Announcement::Cancelled)));
    let hovered = hovered.unwrap_or_else(|| RwSignal::new(None));
    let folded = RwSignal::new(family::folded());
    let app = use_app();
    let later = Memo::new(move |_| {
        if view.get() != ListView::Ranked(Ranking::NextUp) {
            return HashSet::new();
        }
        let today = app.today();
        family.with(|family| {
            family
                .roots
                .iter()
                .filter(|task| {
                    family
                        .soonest_due(task)
                        .is_some_and(|due| deadline::is_due_later(due, today))
                })
                .map(|task| task.id)
                .collect()
        })
    });
    let rows = Rows {
        view,
        sections,
        selected: selected.unwrap_or_else(|| RwSignal::new(None)),
        hovered,
        previewed: Memo::new(move |_| {
            let id = hovered.get()?;
            family.with(|family| folded.with(|folded| family.shown(id, folded)))
        }),
        choosing: RwSignal::new(None),
        stopping: RwSignal::new(None),
        logged: RwSignal::new(None),
        busy: RwSignal::new(false),
        error: RwSignal::new(None),
        moved: RwSignal::new(None),
        announcement,
        pending_move: StoredValue::new(None),
        drag: Drag::new(
            Signal::derive(move || sections.with(Sections::groups)),
            cancelled,
        ),
        tasks: roots,
        places: Memo::new(move |_| {
            let number_unranked = view.get() == ListView::Ranked(Ranking::QuickWins);
            // the tasks due later are numbered on from the others, under which they come
            let later = later.get();
            roots.with(|tasks| {
                let (soon, due_later): (Vec<Task>, Vec<Task>) = tasks
                    .iter()
                    .cloned()
                    .partition(|task| !later.contains(&task.id));
                ranking::places(&[soon, due_later].concat(), number_unranked)
            })
        }),
        later,
        why_open: RwSignal::new(None),
        family,
        folded,
        adding: RwSignal::new(None),
        asking: RwSignal::new(None),
    };
    // once the list comes back after a move, the note says where the task went
    Effect::new(move || {
        tasks.track();
        if let Some((id, focus)) = rows.pending_move.try_update_value(Option::take).flatten() {
            rows.moved.set(Some(id));
            rows.announcement.set(Some(Announcement::Moved(id)));
            focus_move(id, focus);
        }
    });

    let body = move || match view.get() {
        ListView::Open | ListView::Merged => view! { <OpenSections rows /> }.into_any(),
        ListView::Upcoming | ListView::Closed => view! { <FlatList rows section /> }.into_any(),
        ListView::Ranked(ranking) => view! { <RankedSections ranking rows /> }.into_any(),
    };
    let order_news = move || {
        announcement.get().map(|news| match news {
            Announcement::Moved(id) => view! { <Moved id sections=rows.scope(id) /> }.into_any(),
            Announcement::Cancelled => t!(i18n, order.cancelled).into_any(),
        })
    };

    view! {
        {body}
        <Ghost drag=rows.drag sections />
        <p class="task-list-status" role="status">
            // already on screen in the task's note
            {move || order_news().map(|news| view! { <span class="sr-only">{news}</span> })}
        </p>
        <ErrorLine error=rows.error />
    }
}

/// Tasks that haven't started yet or are closed: one list, with no order to change. As a
/// `section` under another list, its head names it.
#[component]
fn FlatList(rows: Rows, section: bool) -> impl IntoView {
    let i18n = use_i18n();
    let view = rows.view;
    let tasks = rows.tasks;
    let list = move || {
        tasks
            .get()
            .into_iter()
            .map(|task| view! { <TaskFamily task rows /> })
            .collect_view()
    };
    let when_column = move || match view.get() {
        ListView::Upcoming => t!(i18n, tasks.column_starts).into_any(),
        ListView::Closed => t!(i18n, tasks.column_closed).into_any(),
        _ => t!(i18n, tasks.column_due).into_any(),
    };
    let effort_column = move || match view.get() {
        ListView::Closed => t!(i18n, tasks.column_spent).into_any(),
        _ => t!(i18n, tasks.column_left).into_any(),
    };
    let label = move || {
        if section {
            t_string!(i18n, tasks.upcoming_section)
        } else {
            t_string!(i18n, tasks.label)
        }
    };
    let task_column = move || {
        if section {
            view! { <span class="task-list-section">{t!(i18n, tasks.upcoming_section)}</span> }
                .into_any()
        } else {
            view! { <span>{t!(i18n, tasks.column_task)}</span> }.into_any()
        }
    };
    view! {
        <section class="task-list is-flat" class:is-section=section aria-label=label>
            <div class="task-list-head" aria-hidden="true">
                <span></span>
                {task_column}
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
            .map(|task| view! { <TaskFamily task=task.clone() rows /> })
            .collect_view()
    };
    let deadline_rows = move || sections.with(|sections| task_rows(&sections.deadline));
    let ordered_rows = move || {
        sections.with(|sections| {
            sections
                .ordered
                .iter()
                .map(|group| match group.as_slice() {
                    [task] => view! { <TaskFamily task=task.clone() rows /> }.into_any(),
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
                <Show when=move || rows.view.get() == ListView::Merged && !no_order()>
                    <MergedOrder sections />
                </Show>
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
    // a ranked list numbers the tie once, on its first task
    let tasks = group
        .into_iter()
        .enumerate()
        .map(|(index, task)| view! { <TaskFamily task rows tied=true follows={index > 0} /> })
        .collect_view();
    view! {
        <li class="task-list-tie" class:is-tie-target=is_target>
            <span class="sr-only">{t!(i18n, order.tied)}</span>
            <ol>{tasks}</ol>
        </li>
    }
}

/// In a merged list, where the order of each category is changed: in the category itself.
#[component]
fn MergedOrder(sections: Memo<Sections>) -> impl IntoView {
    let i18n = use_i18n();
    let app = use_app();
    let links = move || {
        let mut ids: Vec<i64> = sections.with(|sections| {
            sections
                .ordered
                .iter()
                .flatten()
                .chain(&sections.unranked)
                .map(|task| task.category_id)
                .collect()
        });
        ids.dedup();
        let mut seen = Vec::new();
        ids.retain(|id| {
            let new = !seen.contains(id);
            seen.push(*id);
            new
        });
        ids.into_iter()
            .filter_map(|id| app.category(id))
            .enumerate()
            .map(|(index, category)| {
                view! {
                    {(index > 0).then_some(", ")}
                    <a href=format!("/categories/{}", category.id)>{category_name(&category)}</a>
                }
            })
            .collect_view()
    };
    view! {
        <p class="task-list-aside">{t!(i18n, category_page.merged_order, names = links)}</p>
    }
}

/// A list across categories (P7, P8, P12): one numbered list for Next up, with the tasks due
/// later under it once asked for, and for Whenever and Quick wins the two parts the server sends
/// them in, each under its own head.
#[component]
fn RankedSections(ranking: Ranking, rows: Rows) -> impl IntoView {
    let i18n = use_i18n();
    let tasks = rows.tasks;
    let later = rows.later;
    let in_part = move |first: bool, task: &Task| match ranking {
        Ranking::NextUp => first != later.with(|later| later.contains(&task.id)),
        Ranking::Whenever => first == matches!(task.why, Some(Why::Ordered { .. })),
        Ranking::QuickWins => first == matches!(task.why, Some(Why::Deadline { .. })),
    };
    let part = move |first: bool| {
        move || {
            tasks.with(|tasks| {
                let in_part = |task: &&Task| in_part(first, task);
                grouped(tasks.iter().filter(in_part).cloned().collect(), &rows)
            })
        }
    };
    let (first_label, second_label) = match ranking {
        Ranking::NextUp => (
            t_string!(i18n, lists.task),
            t_string!(i18n, lists.due_later),
        ),
        Ranking::Whenever => (
            t_string!(i18n, lists.in_order),
            t_string!(i18n, lists.unranked),
        ),
        Ranking::QuickWins => (
            t_string!(i18n, lists.with_deadline),
            t_string!(i18n, lists.without_deadline),
        ),
    };
    let label = match ranking {
        Ranking::NextUp => t_string!(i18n, lists.next_up_label),
        Ranking::Whenever => t_string!(i18n, lists.whenever_label),
        Ranking::QuickWins => t_string!(i18n, lists.quick_wins_label),
    };
    let paced = ranking == Ranking::NextUp;
    // Next up's tasks due later wait under a line that says how many there are
    let later_count = move || later.with(HashSet::len);
    let show_later = RwSignal::new(false);
    // a task picked elsewhere, such as in a nudge, brings them out when it is one of them
    Effect::new(move || {
        let Some(id) = rows.selected.get() else {
            return;
        };
        let root = rows.family.with(|family| {
            let mut task = family.task(id)?;
            while let Some(parent) = task.parent_id.and_then(|parent| family.task(parent)) {
                task = parent;
            }
            Some(task.id)
        });
        if root.is_some_and(|root| later.with(|later| later.contains(&root))) {
            show_later.set(true);
        }
    });
    let has_part =
        move |first: bool| tasks.with(|tasks| tasks.iter().any(|task| in_part(first, task)));
    let has_second = move || has_part(false) && (ranking != Ranking::NextUp || show_later.get());
    let has_first = move || has_part(true);
    let has_later = move || paced && later_count() > 0;
    let due = ranking != Ranking::Whenever;
    view! {
        <Show when=has_first>
            <section class="task-list" class:is-paced=paced aria-label=label>
                <RankedHead
                    label=first_label
                    due
                    section=ranking != Ranking::NextUp
                    numbered=true
                    per_day=paced
                />
                <ol class="task-list-rows">{part(true)}</ol>
            </section>
        </Show>
        <Show when=has_later>
            <p class="task-list-more">
                <button
                    type="button"
                    class="action task-list-later"
                    aria-expanded=move || show_later.get().to_string()
                    aria-controls="due-later"
                    on:click=move |_| show_later.update(|shown| *shown = !*shown)
                >
                    {t!(i18n, lists.due_later_count, <span> = <span />, n = later_count)}
                </button>
            </p>
        </Show>
        <Show when=has_second>
            <section
                class="task-list"
                class:is-paced=paced
                aria-label=second_label
                id=if paced { "due-later" } else { "unranked" }
            >
                <RankedHead
                    label=second_label
                    due=ranking != Ranking::Whenever
                    section=true
                    numbered=ranking != Ranking::Whenever
                    per_day=paced
                />
                <ol class="task-list-rows">{part(false)}</ol>
            </section>
        </Show>
    }
}

/// Rows for these tasks, with tied runs held together by their bracket.
fn grouped(tasks: Vec<Task>, rows: &Rows) -> Vec<AnyView> {
    let rows = *rows;
    let places = rows.places.get();
    let mut views = Vec::new();
    let mut run: Vec<Task> = Vec::new();
    let flush = |run: &mut Vec<Task>, views: &mut Vec<AnyView>| match run.len() {
        0 => {}
        1 => views.push(view! { <TaskFamily task=run.remove(0) rows /> }.into_any()),
        _ => views.push(view! { <Tie group=std::mem::take(run) rows /> }.into_any()),
    };
    for task in tasks {
        let place = places.get(&task.id).copied();
        let continues = run.last().is_some_and(|last| {
            place.is_some_and(|place| place.tied)
                && places.get(&last.id).map(|last| last.number) == place.map(|place| place.number)
        });
        if !continues {
            flush(&mut run, &mut views);
        }
        run.push(task);
    }
    flush(&mut run, &mut views);
    views
}

/// The head of a ranked list or one of its parts: the rank column, if the part is numbered, then
/// the part's name, and in Next up the hours a day each task needs (F4).
#[component]
fn RankedHead(
    label: &'static str,
    due: bool,
    section: bool,
    numbered: bool,
    per_day: bool,
) -> impl IntoView {
    let i18n = use_i18n();
    view! {
        <div class="task-list-head" aria-hidden="true">
            <span>{numbered.then_some("#")}</span>
            <span class:task-list-section=section>{label}</span>
            <span>{due.then_some(t!(i18n, tasks.column_due))}</span>
            <span class="is-num">{t!(i18n, tasks.column_left)}</span>
            {per_day.then(|| view! { <span class="is-num">{t!(i18n, pacing.column_per_day)}</span> })}
        </div>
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

/// A task's row, and when it has sub-tasks in the list, theirs under it, indented and each
/// followed by its own, unless the user folded them away (T6). A family is held together in one
/// list item, which a drag moves as one.
#[component]
fn TaskFamily(
    task: Task,
    rows: Rows,
    #[prop(optional)] tied: bool,
    #[prop(optional)] follows: bool,
) -> impl IntoView {
    let id = task.id;
    let has_children = rows
        .family
        .with_untracked(|family| !family.children(id).is_empty());
    if !has_children {
        return view! { <TaskRow task rows tied follows /> }.into_any();
    }
    view! {
        <li class="task-list-family">
            <ol>
                <TaskRow task rows tied follows />
                <SubTaskRows parent=id root=id depth=1 rows />
            </ol>
        </li>
    }
    .into_any()
}

/// The rows of a task's sub-tasks in the list, each followed by its own, unless folded.
#[component]
fn SubTaskRows(parent: i64, root: i64, depth: usize, rows: Rows) -> impl IntoView {
    move || {
        if rows.folded.with(|folded| folded.contains(&parent)) {
            return Vec::new();
        }
        rows.family
            .with(|family| family.children(parent).to_vec())
            .into_iter()
            .map(|task| {
                let id = task.id;
                view! {
                    <TaskRow task rows sub=(root, depth) />
                    <SubTaskRows parent=id root depth=depth + 1 rows />
                }
                .into_any()
            })
            .collect::<Vec<_>>()
    }
}

#[component]
fn TaskRow(
    task: Task,
    rows: Rows,
    /// Part of a tie, whose bracket is drawn around the group.
    #[prop(optional)]
    tied: bool,
    /// After the first task of a tie, so a ranked list doesn't number it again.
    #[prop(optional)]
    follows: bool,
    /// A sub-task following its parent: the task its family starts with, and how deep it is.
    #[prop(optional)]
    sub: Option<(i64, usize)>,
) -> impl IntoView {
    let i18n = use_i18n();
    let app = use_app();
    let today = app.today();
    let locale = date_locale(i18n.get_locale_untracked());
    let id = task.id;
    let view_kind = rows.view.get_untracked();
    let is_open = task.state == TaskState::Open;
    let depth = sub.map_or(0, |(_, depth)| depth);
    let parent_title = sub.and_then(|_| {
        let parent = task.parent_id?;
        rows.family
            .with_untracked(|family| family.task(parent).map(|parent| parent.title.clone()))
    });

    let closed_on = task
        .closed
        .map(|closed| format::date(app.date_of(closed), today, locale));
    let when = match (view_kind, task.state, closed_on) {
        (_, TaskState::Completed, Some(on)) => Some(t!(i18n, tasks.completed_on, on).into_any()),
        (_, TaskState::Rejected, Some(on)) => Some(t!(i18n, tasks.rejected_on, on).into_any()),
        (_, TaskState::Skipped, Some(on)) => Some(t!(i18n, tasks.skipped_on, on).into_any()),
        (ListView::Upcoming, _, _) => task.start_date.map(|date| {
            view! {
                <span class="task-list-due-label">{t!(i18n, tasks.starts)}" "</span>
                {format::date(date, today, locale)}
            }
            .into_any()
        }),
        _ => task.deadline.map(|deadline| {
            let (due, effective) = (task.due, task.effective_due);
            view! {
                <span class="task-list-due-label">{t!(i18n, tasks.due)}" "</span>
                <DueText deadline due effective />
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
    // who it is for, in a category's list of a shared category; the lists across categories
    // hold only the reader's own tasks (P9)
    let assignee = task.assignee_id;
    let person = (is_open
        && !matches!(view_kind, ListView::Ranked(_))
        && app
            .category(task.category_id)
            .is_some_and(|category| category.shared))
    .then(|| view! { <PersonMark assignee /> });
    // an open occurrence of a recurring task says how it repeats (T12)
    let recurs = task.recurrence.is_some();
    let repeat_mark = task
        .recurrence
        .as_ref()
        .filter(|_| is_open)
        .map(|recurrence| view! { <RepeatMark schedule=recurrence.schedule.clone() /> });

    let (estimate, remaining, time_spent, deadline) = (
        task.effort,
        task.remaining_effort,
        task.time_spent,
        task.deadline,
    );
    let (due, effective) = (task.due, task.effective_due);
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
                view! { " " {t!(i18n, tasks.due_on, due = move || view! { <DueText deadline due effective /> })} }
            });
        view! { <p class="task-list-facts">{effort}{due}</p> }
    };

    let open_sub_tasks = task.open_sub_tasks;
    let pathname = use_location().pathname;
    // a second click while the first is on its way would find the task already closed
    let closing_now = StoredValue::new(false);
    let close = move |closing: Closing, with_sub_tasks: bool| {
        let reject = closing == Closing::Reject;
        // a task with open sub-tasks closes only with them, so the note asks first (K3); skipping
        // takes them along
        if open_sub_tasks > 0 && !with_sub_tasks && closing != Closing::Skip {
            select(&rows, id);
            rows.asking.set(Some((id, reject)));
            return;
        }
        if closing_now.get_value() {
            return;
        }
        closing_now.set_value(true);
        let path = pathname.get_untracked();
        spawn_local(async move {
            let result = match closing {
                Closing::Complete => api::complete_task(id, with_sub_tasks).await,
                Closing::Reject => api::reject_task(id, with_sub_tasks).await,
                Closing::Skip => api::skip_task(id).await,
            };
            match result {
                Ok(closed) => {
                    rows.error.set(None);
                    rows.announcement.set(None);
                    rows.asking.set(None);
                    rows.logged.set(None);
                    if rows.selected.get_untracked() == Some(id) {
                        rows.selected.set(None);
                    }
                    closed_line::announce(app, closed, closing, with_sub_tasks, path).await;
                    app.tasks_changed();
                }
                Err(failure) => {
                    closing_now.try_set_value(false);
                    rows.error.set(Some(failure));
                }
            }
        });
    };

    let log = Callback::new(move |work: Work| {
        rows.busy.set(true);
        spawn_local(async move {
            match log_work(app, id, work).await {
                Ok(logged) => {
                    rows.error.set(None);
                    rows.logged.set(Some(logged));
                    rows.choosing.set(None);
                    rows.stopping.set(None);
                    app.tasks_changed();
                }
                Err(failure) => rows.error.set(Some(failure)),
            }
            rows.busy.set(false);
        });
    });
    // completed with the timer's work, the line about it starts here, as after closing it
    let completed = Callback::new(move |_: Task| {
        rows.announcement.set(None);
        rows.asking.set(None);
        rows.logged.set(None);
        rows.stopping.set(None);
        if rows.selected.get_untracked() == Some(id) {
            rows.selected.set(None);
        }
        pathname.get_untracked()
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
        rows.stopping.set(None);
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

    let ranked_or_dated =
        matches!(view_kind, ListView::Ranked(_)) || matches!(task.why, Some(Why::Deadline { .. }));
    // a sub-task's place is among its siblings, which the math doesn't cover
    let shows_why = is_open && ranked_or_dated && task.why.is_some() && depth == 0;
    let first = rows
        .places
        .with_untracked(|places| places.get(&id).map(|place| place.number))
        == Some(1);
    let why_toggle = move || {
        let open = move || rows.why_open.get() == Some(id);
        shows_why.then(|| view! {
            <button
                type="button"
                class="action"
                aria-expanded=move || open().to_string()
                aria-controls=format!("why-{id}")
                on:click=move |_| rows.why_open.update(|why| *why = if *why == Some(id) { None } else { Some(id) })
            >
                {move || {
                    if open() {
                        t!(i18n, why.hide).into_any()
                    } else if first {
                        t!(i18n, why.why_first).into_any()
                    } else {
                        t!(i18n, why.why_here).into_any()
                    }
                }}
            </button>
        })
    };
    let order_category = (view_kind == ListView::Merged
        && is_open
        && task.section != Some(Section::Deadline))
    .then(|| {
        let name = app
            .category(task.category_id)
            .map(|category| category_name(&category))
            .unwrap_or_default();
        (task.category_id, name)
    });
    let order_link = move || {
        order_category.clone().map(|(category_id, category)| {
            view! {
                <a class="action" href=format!("/categories/{category_id}")>
                    {t!(i18n, category_page.change_order, category)}
                </a>
            }
        })
    };
    let (why, category_id) = (task.why, task.category_id);
    let tied_with: Vec<String> = if tied {
        rows.tasks.with_untracked(|tasks| {
            let key = |other: &Task| match other.why {
                Some(Why::Ordered { rank, .. }) => Some((other.category_id, rank)),
                _ => None,
            };
            let mine = key(&task);
            tasks
                .iter()
                .filter(|other| other.id != id && mine.is_some() && key(other) == mine)
                .map(|other| other.title.clone())
                .collect()
        })
    } else {
        Vec::new()
    };
    // a parent ranked by one of its sub-tasks' deadlines: that sub-task's title and deadline
    let ranked_by = match task.why {
        Some(Why::Deadline {
            sub_task_id: Some(sub_task),
            ..
        }) => rows.family.with_untracked(|family| {
            family.task(sub_task).and_then(|sub_task| {
                Some((
                    sub_task.title.clone(),
                    sub_task.deadline?,
                    sub_task.due,
                    sub_task.effective_due,
                ))
            })
        }),
        _ => None,
    };
    let mut math_task = task.clone();
    if let Some((_, deadline, due, effective)) = &ranked_by {
        math_task.deadline = Some(*deadline);
        math_task.due = *due;
        math_task.effective_due = *effective;
    }
    let (deadline, effective, ranked_by) = match ranked_by {
        Some((title, deadline, _, effective)) => (Some(deadline), effective, Some(title)),
        None => (deadline, effective, None),
    };
    // Next up says first why a task needs attention (F5)
    let paced = view_kind == ListView::Ranked(Ranking::NextUp) && depth == 0;
    let pacing = task.pacing.filter(|_| paced);
    let math = move || {
        (rows.why_open.get() == Some(id)).then(|| {
            let (above, below) = rows.tasks.with(|tasks| ranking::neighbours(tasks, id));
            view! { <WhyMath task=math_task.clone() above below tied /> }
        })
    };
    let rank = (matches!(view_kind, ListView::Ranked(_)) && depth == 0).then(|| {
        let number = rows
            .places
            .with_untracked(|places| places.get(&id).map(|place| place.number))
            .filter(|_| !follows);
        view! { <span class="task-list-rank">{number}</span> }
    });
    // sub-tasks are in their parent's category
    let category_line = (view_kind.shows_category() && depth == 0).then(|| {
        let name = app
            .category(task.category_id)
            .map(|category| category_name(&category))
            .unwrap_or_default();
        view! { <span class="task-list-cat">{name}</span> }
    });
    // progress is logged on sub-tasks (T5, T6)
    let can_log = is_open && view_kind.acts() && task.sub_tasks == 0;
    let can_close = is_open && view_kind.acts();
    // an occurrence can be skipped ahead of its day too, from Not started yet (T12)
    let can_skip = is_open && recurs && (view_kind.acts() || view_kind == ListView::Upcoming);
    let edit_label = edit_label(i18n, &task.title);
    let title_for_add = task.title.clone();
    // one click completes it (K1), with Undo right after
    let done_box = can_close.then(|| {
        let title = task.title.clone();
        let label = t_string!(i18n, tasks.complete_named, title).to_string();
        view! {
            <button
                type="button"
                class="task-list-done"
                aria-label=label
                on:click=move |event| {
                    // the next row slides under the pointer, so the second click of a double
                    // click would complete that one too
                    if event.detail() < 2 {
                        close(Closing::Complete, false);
                    }
                }
            >
                <Icon name=IconName::Check />
            </button>
        }
    });
    let actions = move || {
        if rows.stopping.get() == Some(id) {
            return view! {
                <TimerStop
                    task_id=id
                    on_log=log
                    on_cancel=cancel
                    on_completed=completed
                    busy=rows.busy
                    error=rows.error
                />
            }
            .into_any();
        }
        if rows.choosing.get() == Some(id) {
            return view! { <CheckInChooser on_log=log on_cancel=cancel busy=rows.busy /> }
                .into_any();
        }
        if rows.adding.get() == Some(id) {
            return view! { <AddSubTask parent=id title=title_for_add.clone() rows /> }.into_any();
        }
        if let Some((asked, reject)) = rows.asking.get()
            && asked == id
        {
            return view! {
                <CloseQuestion
                    title=title_for_add.clone()
                    open=open_sub_tasks
                    reject
                    on_close=Callback::new(move |()| close(if reject { Closing::Reject } else { Closing::Complete }, true))
                    on_cancel=Callback::new(move |()| rows.asking.set(None))
                />
            }
            .into_any();
        }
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
                            <TimerActions
                                task_id=id
                                on_stop=Callback::new(move |()| rows.stopping.set(Some(id)))
                                error=rows.error
                            />
                        }
                    })}
                {can_close
                    .then(|| {
                        view! {
                            <button
                                type="button"
                                class="action"
                                on:click=move |_| close(Closing::Complete, false)
                            >
                                <Icon name=IconName::Check />
                                {t!(i18n, tasks.complete)}
                            </button>
                        }
                    })}
                {can_skip
                    .then(|| {
                        view! {
                            <button
                                type="button"
                                class="action"
                                on:click=move |_| close(Closing::Skip, false)
                            >
                                <Icon name=IconName::Skip />
                                {t!(i18n, tasks.skip)}
                            </button>
                        }
                    })}
                {can_close
                    .then(|| {
                        view! {
                            <button
                                type="button"
                                class="action"
                                on:click=move |_| close(Closing::Reject, false)
                            >
                                <Icon name=IconName::Reject />
                                {t!(i18n, tasks.reject)}
                            </button>
                            <button
                                type="button"
                                class="action"
                                on:click=move |_| {
                                    rows.asking.set(None);
                                    rows.adding.set(Some(id));
                                }
                            >
                                <Icon name=IconName::Plus />
                                {t!(i18n, sub_tasks.add_action)}
                            </button>
                        }
                    })}
                <a class="action" href=format!("/tasks/{id}") aria-label=edit_label.clone()>
                    {t!(i18n, tasks.edit)}
                </a>
                {why_toggle}
                {order_link.clone()}
            </p>
        }
        .into_any()
    };
    let note_text = move || match rows.logged.get() {
        Some(logged) if logged.task.id == id => view! {
            <CheckInLogged logged on_undo=undo set_left_href=format!("/tasks/{id}") />
        }
        .into_any(),
        _ if matches!(view_kind, ListView::Ranked(_)) => view! {
            <div class="task-list-note-text">
                {pacing.map(|pacing| view! { <PaceReason pacing /> })}
                <WhyLine
                    free_left=pacing.and_then(|pacing| pacing.free)
                    why=why
                    deadline
                    effective
                    category_id
                    tied_with=tied_with.clone()
                    parent=parent_title.clone()
                    ranked_by=ranked_by.clone()
                />
            </div>
        }
        .into_any(),
        _ if rows.moved.get() == Some(id) => view! {
            <p class="task-list-moved">
                <Moved id sections=rows.scope(id) />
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
    let grip = ordering.as_ref().filter(|_| depth == 0).map(Ordering::grip);
    let order_actions = ordering.map(Ordering::actions);

    let fold = fold(&rows, id);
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
            class:is-overdue=task.due.is_some_and(|due| is_open && due < today)
            class:is-pace-over=paced
                && task.pacing.is_some_and(|pacing| pacing.status == Some(eventually_api::PacingStatus::Over))
            class:is-selected=move || rows.selected.get() == Some(id)
            class:is-previewed=move || rows.previewed.get() == Some(id)
            class:is-sub={depth > 0}
            style:--depth=(depth > 0).then(|| depth.to_string())
            data-root=sub.map(|(root, _)| root)
            on:pointerenter=move |_| rows.hovered.set(Some(id))
            on:pointerleave=move |_| {
                if rows.hovered.get_untracked() == Some(id) {
                    rows.hovered.set(None);
                }
            }
        >
            <input
                type="radio"
                name="task-list"
                aria-label=select_label
                prop:checked=move || rows.selected.get() == Some(id)
                // a radio stays checked when clicked again, so that closes the row here
                on:click=move |_| {
                    if rows.selected.get_untracked() == Some(id) {
                        clear_note(&rows);
                        rows.selected.set(None);
                    }
                }
                on:change=move |_| select(&rows, id)
            />
            {grip}
            {rank}
            {done_box}
            <span class="task-list-title">
                {task.title.clone()}
                {task.description.clone().map(|text| view! { <DescriptionMark text /> })}
                {unestimated_tag}
                {person}
                {repeat_mark}
                <TimerMark task_id=id />
                {paced.then(|| view! { <PaceMarks pacing=task.pacing /> })}
            </span>
            {category_line}
            {fold}
            <span class="task-list-due">{when}</span>
            <span class="task-list-left">{effort}</span>
            {paced.then(|| per_day(i18n, task.pacing))}
            <div class="task-list-note">
                {note_text}
                {actions}
                {order_actions}
                {math}
            </div>
        </li>
    }
}

/// Selects a task, which opens its note as it first is.
fn select(rows: &Rows, id: i64) {
    clear_note(rows);
    rows.selected.set(Some(id));
}

/// Takes back whatever the note of the selected task was showing.
fn clear_note(rows: &Rows) {
    rows.choosing.set(None);
    rows.stopping.set(None);
    rows.logged.set(None);
    rows.moved.set(None);
    rows.adding.set(None);
    rows.asking.set(None);
}

/// Next up's Per day column: the hours a day a task needs to be done by its deadline (F4).
fn per_day(
    i18n: leptos_i18n::I18nContext<crate::i18n::Locale>,
    pacing: Option<eventually_api::Pacing>,
) -> impl IntoView {
    let figure = match pacing {
        Some(pacing) => words::per_day(i18n, pacing.needed_per_day).into_any(),
        None => view! { <span aria-hidden="true">"—"</span> }.into_any(),
    };
    view! {
        <span class="task-list-perday" class:is-none=pacing.is_none()>
            <span class="sr-only">{t!(i18n, pacing.per_day_label)}" "</span>
            {figure}
        </span>
    }
}

/// Under a parent's title: how many of its sub-tasks follow it, and a way to fold them away,
/// which this browser remembers (T6).
fn fold(rows: &Rows, id: i64) -> Option<AnyView> {
    let rows = *rows;
    let count = rows
        .family
        .with_untracked(|family| family.children(id).len());
    if count == 0 {
        return None;
    }
    let i18n = use_i18n();
    let open = move || !rows.folded.with(|folded| folded.contains(&id));
    let toggle = move |_| {
        rows.folded.update(|folded| {
            if !folded.remove(&id) {
                folded.insert(id);
            }
            family::remember_folded(folded);
        });
    };
    Some(
        view! {
            <button
                type="button"
                class="task-list-fold"
                aria-expanded=move || open().to_string()
                on:click=toggle
            >
                <Icon name=IconName::Chevron />
                {t!(i18n, sub_tasks.fold, count = move || count)}
            </button>
        }
        .into_any(),
    )
}

/// In a selected task's note: a quick-add field for a sub-task of it, which stays open to add
/// the next one until Cancel or Escape.
#[component]
fn AddSubTask(parent: i64, title: String, rows: Rows) -> impl IntoView {
    let i18n = use_i18n();
    let category = rows
        .family
        .with_untracked(|family| family.task(parent).map(|task| task.category_id));
    let label = t_string!(i18n, sub_tasks.add_to, title = title.clone()).to_string();
    let close = move || rows.adding.set(None);
    let added = Callback::new(move |_: Task| {
        // the new sub-task shows under its parent even if they were folded away
        rows.folded.update(|folded| {
            if folded.remove(&parent) {
                family::remember_folded(folded);
            }
        });
    });
    view! {
        <div
            class="task-list-add"
            on:keydown=move |event| {
                if event.key() == "Escape" {
                    close();
                }
            }
        >
            <QuickAdd
                category=Signal::stored(category)
                label=Signal::stored(label)
                syntax=false
                parent=Some((parent, title))
                autofocus=true
                on_added=added
            />
            <button type="button" class="action is-quiet" on:click=move |_| close()>
                {t!(i18n, sub_tasks.cancel)}
            </button>
        </div>
    }
}

/// In a selected task's note: a task with open sub-tasks closes only together with them, so
/// the note asks first (K2, K3).
#[component]
fn CloseQuestion(
    title: String,
    open: u32,
    reject: bool,
    on_close: Callback<()>,
    on_cancel: Callback<()>,
) -> impl IntoView {
    let i18n = use_i18n();
    let confirm = NodeRef::<Button>::new();
    Effect::new(move || {
        if let Some(button) = confirm.get() {
            let _ = button.focus();
        }
    });
    let label = if reject {
        t_string!(i18n, sub_tasks.reject_label, title = title.clone()).to_string()
    } else {
        t_string!(i18n, sub_tasks.complete_label, title = title.clone()).to_string()
    };
    view! {
        <div
            class="task-list-question"
            role="group"
            aria-label=label
            on:keydown=move |event| {
                if event.key() == "Escape" {
                    on_cancel.run(());
                }
            }
        >
            <span class="task-list-question-text">
                {t!(i18n, sub_tasks.open_question, <b> = <b />, title, count = move || open)}
            </span>
            <button type="button" class="action" node_ref=confirm on:click=move |_| on_close.run(())>
                {if reject {
                    view! {
                        <Icon name=IconName::Reject />
                        {t!(i18n, sub_tasks.reject_too, count = move || open)}
                    }
                    .into_any()
                } else {
                    view! {
                        <Icon name=IconName::Check />
                        {t!(i18n, sub_tasks.complete_too, count = move || open)}
                    }
                    .into_any()
                }}
            </button>
            <button type="button" class="action is-quiet" on:click=move |_| on_cancel.run(())>
                {t!(i18n, sub_tasks.cancel)}
            </button>
        </div>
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
            .scope(id)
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
