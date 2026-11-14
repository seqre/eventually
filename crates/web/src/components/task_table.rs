//! The table view of a list (V1): one row per task, in the list's order with sub-tasks under their
//! parent, or sorted by any column. Read-only: a row opens its task. Styles:
//! `style/components/task-table.css`.

use std::cmp::Ordering;
use std::collections::HashMap;

use eventually_api::{PacingStatus, Task, TaskState};
use jiff::civil::Date;
use leptos::prelude::*;
use leptos_i18n::I18nContext;

use crate::components::{DescriptionMark, DueText, Icon, IconName, PaceMarks, opens};
use crate::family;
use crate::format;
use crate::i18n::{Locale, t, t_string, use_i18n};
use crate::ranking::{self, Place};
use crate::state::{category_name, date_locale, use_app};
use crate::words;

/// A column of the table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Column {
    Task,
    Category,
    Estimate,
    Left,
    Spent,
    Starts,
    Due,
    PerDay,
    Status,
}

impl Column {
    const ALL: [Self; 9] = [
        Self::Task,
        Self::Category,
        Self::Estimate,
        Self::Left,
        Self::Spent,
        Self::Starts,
        Self::Due,
        Self::PerDay,
        Self::Status,
    ];

    fn numeric(self) -> bool {
        matches!(
            self,
            Self::Estimate | Self::Left | Self::Spent | Self::PerDay
        )
    }

    fn heading(self, i18n: I18nContext<Locale>) -> &'static str {
        match self {
            Self::Task => t_string!(i18n, views.task),
            Self::Category => t_string!(i18n, views.category),
            Self::Estimate => t_string!(i18n, views.estimate),
            Self::Left => t_string!(i18n, views.left),
            Self::Spent => t_string!(i18n, views.spent),
            Self::Starts => t_string!(i18n, views.starts),
            Self::Due => t_string!(i18n, views.due),
            Self::PerDay => t_string!(i18n, views.per_day),
            Self::Status => t_string!(i18n, views.status),
        }
    }

    /// How the order reads, such as "earliest first".
    fn order(self, direction: Direction, i18n: I18nContext<Locale>) -> &'static str {
        let up = direction == Direction::Ascending;
        match self {
            Self::Task | Self::Category if up => t_string!(i18n, views.a_to_z),
            Self::Task | Self::Category => t_string!(i18n, views.z_to_a),
            Self::Estimate if up => t_string!(i18n, views.smallest_first),
            Self::Estimate => t_string!(i18n, views.biggest_first),
            Self::Left | Self::Spent | Self::PerDay if up => t_string!(i18n, views.least_first),
            Self::Left | Self::Spent | Self::PerDay => t_string!(i18n, views.most_first),
            Self::Starts | Self::Due if up => t_string!(i18n, views.earliest_first),
            Self::Starts | Self::Due => t_string!(i18n, views.latest_first),
            Self::Status if up => t_string!(i18n, views.over_first),
            Self::Status => t_string!(i18n, views.stalled_first),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Direction {
    Ascending,
    Descending,
}

/// What a task is sorted by in a column.
#[derive(Debug, Clone, PartialEq)]
enum Key {
    Text(String),
    Number(f64),
    Day(Date),
}

impl Key {
    fn compare(&self, other: &Self) -> Ordering {
        match (self, other) {
            (Self::Text(a), Self::Text(b)) => a.cmp(b),
            (Self::Number(a), Self::Number(b)) => a.total_cmp(b),
            (Self::Day(a), Self::Day(b)) => a.cmp(b),
            _ => Ordering::Equal,
        }
    }
}

/// The task's value in `column`, or nothing to sort it by.
fn key(task: &Task, column: Column, category: &str) -> Option<Key> {
    match column {
        Column::Task => Some(Key::Text(task.title.to_lowercase())),
        Column::Category => Some(Key::Text(category.to_lowercase())),
        Column::Estimate => task.effort.map(Key::Number),
        Column::Left => task.remaining_effort.map(Key::Number),
        Column::Spent => (task.time_spent > 0.0).then_some(Key::Number(task.time_spent)),
        Column::Starts => task.start_date.map(Key::Day),
        Column::Due => task.effective_due.or(task.due).map(Key::Day),
        Column::PerDay => task
            .pacing
            .as_ref()
            .map(|pacing| Key::Number(pacing.needed_per_day)),
        Column::Status => task.pacing.as_ref().and_then(|pacing| {
            let rank = match pacing.status {
                Some(PacingStatus::Over) => 0.0,
                Some(PacingStatus::Tight) => 1.0,
                _ if pacing.stalled => 2.0,
                _ => return None,
            };
            Some(Key::Number(rank))
        }),
    }
}

/// The tasks in `column`'s order; the ones with nothing in it go last either way.
fn sorted(mut tasks: Vec<Task>, column: Column, direction: Direction) -> Vec<Task> {
    let app = use_app();
    let keys: HashMap<i64, Option<Key>> = tasks
        .iter()
        .map(|task| {
            let category = app
                .category(task.category_id)
                .map(|category| category_name(&category))
                .unwrap_or_default();
            (task.id, key(task, column, &category))
        })
        .collect();
    tasks.sort_by(|a, b| match (&keys[&a.id], &keys[&b.id]) {
        (Some(a), Some(b)) => match direction {
            Direction::Ascending => a.compare(b),
            Direction::Descending => b.compare(a),
        },
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => Ordering::Equal,
    });
    tasks
}

/// How the table is sorted: by a column one way or the other, or in the list's order.
type Sort = Option<(Column, Direction)>;

/// A list's tasks as a table. `ranks` numbers the tasks a list ranks, as Next up and Whenever do;
/// `across` adds a column for the category, for lists of more than one.
#[component]
pub(crate) fn TaskTable(
    #[prop(into)] tasks: Signal<Vec<Task>>,
    #[prop(default = false)] ranks: bool,
    #[prop(default = false)] across: bool,
) -> impl IntoView {
    let i18n = use_i18n();
    let sort = RwSignal::new(None::<(Column, Direction)>);
    let columns: Vec<Column> = Column::ALL
        .into_iter()
        .filter(|&column| column != Column::Category || across)
        .collect();
    let rank_head = ranks.then(|| {
        view! {
            <th scope="col" class="task-table-rank">
                <span class="sr-only">{t!(i18n, views.rank)}</span>
                <span aria-hidden="true">"#"</span>
            </th>
        }
    });
    let heads = heads(&columns, sort);

    let rows = move || {
        let tasks = tasks.get();
        let depths = family::depths(&tasks);
        let titles: HashMap<i64, String> = tasks
            .iter()
            .map(|task| (task.id, task.title.clone()))
            .collect();
        let places = if ranks {
            let roots: Vec<Task> = tasks
                .iter()
                .filter(|task| depths.get(&task.id).copied().unwrap_or(0) == 0)
                .cloned()
                .collect();
            ranking::places(&roots, false)
        } else {
            HashMap::new()
        };
        let cells = Cells {
            columns: columns.clone(),
            ranks,
            flat: sort.get().is_some(),
        };
        let tasks = match sort.get() {
            Some((column, direction)) => sorted(tasks, column, direction),
            None => tasks,
        };
        tasks
            .iter()
            .map(|task| {
                let depth = depths.get(&task.id).copied().unwrap_or(0);
                let place = places.get(&task.id).copied();
                let parent = task
                    .parent_id
                    .and_then(|parent| titles.get(&parent))
                    .map(String::as_str);
                row(task, depth, place, parent, &cells)
            })
            .collect_view()
    };

    view! {
        <div class="task-table-view" hidden=move || tasks.with(Vec::is_empty)>
            <SortedLine sort />
            <div class="task-table-wrap">
                <table class="task-table">
                    <thead>
                        <tr>{rank_head}{heads}</tr>
                    </thead>
                    <tbody>{rows}</tbody>
                </table>
            </div>
        </div>
    }
}

/// The column heads: each sorts the table by its column, ascending, then descending, then back
/// to the list's order.
fn heads(columns: &[Column], sort: RwSignal<Sort>) -> impl IntoView + use<> {
    let i18n = use_i18n();
    columns
        .iter()
        .map(|&column| {
            let aria_sort = move || match sort.get() {
                Some((sorted, Direction::Ascending)) if sorted == column => Some("ascending"),
                Some((sorted, Direction::Descending)) if sorted == column => Some("descending"),
                _ => None,
            };
            let cycle = move |_| {
                sort.update(|sort| {
                    *sort = match *sort {
                        Some((sorted, Direction::Ascending)) if sorted == column => {
                            Some((column, Direction::Descending))
                        }
                        Some((sorted, Direction::Descending)) if sorted == column => None,
                        _ => Some((column, Direction::Ascending)),
                    };
                });
            };
            view! {
                <th
                    scope="col"
                    class:task-table-task=column == Column::Task
                    class:is-num=column.numeric()
                    aria-sort=aria_sort
                >
                    <button type="button" class="task-table-sort" on:click=cycle>
                        {move || column.heading(i18n)}
                        <Icon name=IconName::SortUp />
                    </button>
                </th>
            }
        })
        .collect_view()
}

/// What the table is sorted by, and the way back to the list's order.
#[component]
fn SortedLine(sort: RwSignal<Sort>) -> impl IntoView {
    let i18n = use_i18n();
    move || match sort.get() {
        Some((column, direction)) => {
            let heading = column.heading(i18n);
            let order = column.order(direction, i18n);
            view! {
                <p class="task-table-sorted" role="status">
                    {t!(i18n, views.sorted_by, <b> = <b />, column = heading, order)}
                    <button type="button" class="action" on:click=move |_| sort.set(None)>
                        {t!(i18n, views.list_order)}
                    </button>
                </p>
            }
            .into_any()
        }
        None => view! {
            <p class="task-table-sorted sr-only" role="status">{t!(i18n, views.in_list_order)}</p>
        }
        .into_any(),
    }
}

/// What every row of a table shows.
struct Cells {
    columns: Vec<Column>,
    ranks: bool,
    /// Sorted by a column, so sub-tasks aren't under their parent and say whose they are.
    flat: bool,
}

fn row(
    task: &Task,
    depth: usize,
    place: Option<Place>,
    parent: Option<&str>,
    cells: &Cells,
) -> impl IntoView + use<> {
    let i18n = use_i18n();
    let today = use_app().today();
    let open = task.state == TaskState::Open;
    let upcoming = open && task.start_date.is_some_and(|start| start > today);
    let rank = cells.ranks.then(|| {
        let number = place.map(|place| {
            view! {
                {place.number}
                {place.tied.then(|| view! {
                    "=" <span class="sr-only">" "{t!(i18n, order.tied)}</span>
                })}
            }
        });
        view! { <td class="task-table-rank">{number}</td> }
    });
    let part_of = parent.filter(|_| cells.flat);
    let sub = !cells.flat && depth > 0;
    let row_cells = cells
        .columns
        .iter()
        .map(|&column| cell(column, task, part_of))
        .collect_view();
    view! {
        <tr
            class:is-sub=sub
            class:is-upcoming=upcoming
            class:is-closed=!open
            class:is-rejected=task.state == TaskState::Rejected
            style:--depth=depth.to_string()
            on:click=opens(format!("/tasks/{}", task.id))
        >
            {rank}
            {row_cells}
        </tr>
    }
}

/// A task's cell in `column`; under the title, the parent it's `part_of` when the table is sorted.
fn cell(column: Column, task: &Task, part_of: Option<&str>) -> AnyView {
    let i18n = use_i18n();
    let app = use_app();
    let today = app.today();
    let locale = date_locale(i18n.get_locale_untracked());
    let open = task.state == TaskState::Open;
    let none = || view! { <span class="task-table-none">"—"</span> };
    match column {
        Column::Task => {
            let tag = (open && task.effort.is_none())
                .then(|| view! { <span class="tag">{t!(i18n, effort.no_estimate)}</span> });
            let part_of = part_of.map(|title| {
                let title = title.to_owned();
                view! {
                    <span class="task-table-meta">{t!(i18n, views.part_of, <b> = <b />, title)}</span>
                }
            });
            view! {
                <td class="task-table-task">
                    <a class="task-table-title" href=format!("/tasks/{}", task.id)>{task.title.clone()}</a>
                    {task.description.clone().map(|text| view! { <DescriptionMark text /> })}
                    {tag}
                    {part_of}
                </td>
            }
            .into_any()
        }
        Column::Category => {
            let name = app
                .category(task.category_id)
                .map(|category| category_name(&category))
                .unwrap_or_default();
            view! { <td class="task-table-cat">{name}</td> }.into_any()
        }
        Column::Estimate => number_cell(task.effort.map(|effort| words::rounded(i18n, effort))),
        Column::Left => number_cell(
            task.remaining_effort
                .filter(|_| open)
                .map(|left| words::rounded(i18n, left)),
        ),
        Column::Spent => {
            number_cell((task.time_spent > 0.0).then(|| words::exact(i18n, task.time_spent)))
        }
        Column::Starts => match task.start_date {
            Some(start) => view! { <td>{format::date(start, today, locale)}</td> }.into_any(),
            None => view! { <td>{none()}</td> }.into_any(),
        },
        Column::Due => match task.deadline {
            Some(deadline) => {
                let overdue = open && task.due.is_some_and(|due| due < today);
                view! {
                    <td class="task-table-due" class:is-overdue=overdue>
                        <DueText deadline due=task.due effective=task.effective_due />
                    </td>
                }
                .into_any()
            }
            None => view! { <td>{none()}</td> }.into_any(),
        },
        Column::PerDay => number_cell(
            task.pacing
                .as_ref()
                .map(|pacing| words::per_day(i18n, pacing.needed_per_day)),
        ),
        Column::Status => {
            view! { <td class="task-table-status"><PaceMarks pacing=task.pacing /></td> }.into_any()
        }
    }
}

fn number_cell(text: Option<String>) -> AnyView {
    match text {
        Some(text) => view! { <td class="is-num">{text}</td> }.into_any(),
        None => {
            view! { <td class="is-num"><span class="task-table-none">"—"</span></td> }.into_any()
        }
    }
}
