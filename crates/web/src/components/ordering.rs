//! The parts of the category list that show and change the order besides dragging: the moves in
//! a selected task's note (WCAG 2.5.7), the sentence saying where a task went, and the ghost of
//! the task in hand. Styles: `style/components/task-list.css`.

use eventually_api::Place;
use leptos::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::HtmlElement;

use crate::components::drag::Drag;
use crate::components::{Icon, IconName};
use crate::i18n::{t, t_string, use_i18n};
use crate::order::{self, Moves, Sections, Spot, Target};
use crate::words;

/// A move in a selected task's note.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Move {
    Up,
    Down,
    TieUp,
    ToUnranked,
    First,
    Last,
}

impl Move {
    /// Its name in the page, so the focus can come back to it once the list is drawn again.
    fn key(self) -> &'static str {
        match self {
            Self::Up => "up",
            Self::Down => "down",
            Self::TieUp => "tie-up",
            Self::ToUnranked => "unranked",
            Self::First => "first",
            Self::Last => "last",
        }
    }
}

/// Moves the focus to a task's `wanted` move, or its first one that goes somewhere, once the
/// page has been drawn.
pub(crate) fn focus_move(id: i64, wanted: Option<Move>) {
    request_animation_frame(move || {
        let row = format!(r#".task-list-row[data-id="{id}"]"#);
        let selectors = [
            wanted.map(|wanted| format!(r#"{row} [data-move="{}"]:not([disabled])"#, wanted.key())),
            Some(format!("{row} [data-move]:not([disabled])")),
        ];
        let button = selectors
            .into_iter()
            .flatten()
            .find_map(|selector| document().query_selector(&selector).ok().flatten());
        if let Some(button) = button.and_then(|button| button.dyn_into::<HtmlElement>().ok()) {
            let _ = button.focus();
        }
    });
}

/// The order line in a selected task's note: each move one place call, disabled where it would
/// go nowhere.
#[component]
pub(crate) fn OrderActions(moves: Moves, on_move: Callback<(Move, Place)>) -> impl IntoView {
    let i18n = use_i18n();
    let actions = match moves {
        Moves::Ordered { up, down, tie_up } => vec![
            (Move::Up, up),
            (Move::Down, down),
            (Move::TieUp, tie_up),
            (Move::ToUnranked, Some(Place::Unranked)),
        ],
        Moves::Unranked { last } => {
            vec![(Move::First, Some(Place::First)), (Move::Last, Some(last))]
        }
    };
    let label = move |kind: Move| match kind {
        Move::Up => t_string!(i18n, order.move_up),
        Move::Down => t_string!(i18n, order.move_down),
        Move::TieUp => t_string!(i18n, order.tie_up),
        Move::ToUnranked => t_string!(i18n, order.to_unranked),
        Move::First => t_string!(i18n, order.put_first),
        Move::Last => t_string!(i18n, order.put_last),
    };
    let buttons = actions
        .into_iter()
        .map(|(kind, place)| {
            view! {
                <button
                    type="button"
                    class="action"
                    data-move=kind.key()
                    disabled=place.is_none()
                    on:click=move |_| {
                        if let Some(place) = place {
                            on_move.run((kind, place));
                        }
                    }
                >
                    {move || label(kind)}
                </button>
            }
        })
        .collect_view();
    view! {
        <p class="task-list-order">
            <span class="task-list-order-label">{t!(i18n, order.label)}</span>
            {buttons}
        </p>
    }
}

/// Where a task is after it moved: in its note in place of its facts, and read out by the list's
/// live region.
#[component]
pub(crate) fn Moved(id: i64, #[prop(into)] sections: Signal<Sections>) -> impl IntoView {
    let i18n = use_i18n();
    let sentence = move || {
        sections.with(|sections| {
            let title = sections
                .task(id)
                .map(|task| task.title.clone())
                .unwrap_or_default();
            let names = |group: &[i64]| {
                let titles = sections.titles(group);
                move || words::names(i18n, &titles)
            };
            match order::spot(&sections.groups(), id) {
                Spot::Tied(group) => {
                    let names = names(&group);
                    t!(i18n, order.now_tied, <b> = <b />, title, names).into_any()
                }
                Spot::First(None) => t!(i18n, order.now_first, <b> = <b />, title).into_any(),
                Spot::First(Some(group)) => {
                    let names = names(&group);
                    t!(i18n, order.now_first_ahead, <b> = <b />, title, names).into_any()
                }
                Spot::After(group) => {
                    let names = names(&group);
                    t!(i18n, order.now_after, <b> = <b />, title, names).into_any()
                }
                Spot::Unranked => t!(i18n, order.now_unranked, <b> = <b />, title).into_any(),
            }
        })
    };
    view! { {sentence} }
}

/// The task in hand, lifted off the list between two ink rules, saying what dropping it would do.
#[component]
pub(crate) fn Ghost(drag: Drag, sections: Memo<Sections>) -> impl IntoView {
    let i18n = use_i18n();
    let hint = move || {
        let names = |group: &[i64]| {
            let titles = sections.with_untracked(|sections| sections.titles(group));
            move || words::names(i18n, &titles)
        };
        match drag.target.get() {
            Target::Before(group) => {
                let names = names(&group);
                t!(i18n, order.drop_before, names).into_any()
            }
            Target::After(group) => {
                let names = names(&group);
                t!(i18n, order.drop_after, names).into_any()
            }
            Target::TieWith(group) => {
                let names = names(&group);
                t!(i18n, order.drop_tie, names).into_any()
            }
            Target::First => t!(i18n, order.drop_first).into_any(),
            Target::Unranked => t!(i18n, order.drop_unranked).into_any(),
            Target::Deadline => t!(i18n, order.drop_deadline).into_any(),
            Target::Stay => t!(i18n, order.drop_stay).into_any(),
        }
    };
    let ghost = move || {
        let id = drag.lifted.get()?;
        let task = sections.with_untracked(|sections| sections.task(id).cloned())?;
        let left = task
            .remaining_effort
            .map_or_else(|| "—".to_owned(), |left| words::rounded(i18n, left));
        Some(view! {
            <div
                class="task-list-ghost"
                style:top=move || format!("{}px", drag.ghost.get().0)
                style:left=move || format!("{}px", drag.ghost.get().1)
                style:width=move || format!("{}px", drag.ghost.get().2)
            >
                <Icon name=IconName::Grip />
                <span class="task-list-title" aria-hidden="true">{task.title}</span>
                <span class="task-list-left" aria-hidden="true">{left}</span>
                <span class="task-list-ghost-hint" aria-live="polite">{hint}</span>
            </div>
        })
    };
    view! { {ghost} }
}
