//! Dragging tasks into order by their grip, with pointer events, so a mouse, a pen and a finger
//! work the same way (O2). Nothing on the page changes size while a task is in hand, so rows
//! never move under the pointer; the task follows the pointer as a ghost that says what dropping
//! it would do (`TaskList`). Styles: `style/components/task-list.css`.

use std::time::Duration;

use eventually_api::Section;
use leptos::ev::{self, PointerEvent};
use leptos::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::Element;

use crate::components::{Icon, IconName};
use crate::order::{self, Target};

/// The ID of the sentence that tells screen readers how the grip works.
pub(crate) const GRIP_HINT: &str = "task-list-grip-hint";
/// How far the pointer moves before the task is lifted, so a tap on the grip stays a tap.
const LIFT_AFTER: f64 = 4.0;
/// How close to the window's top or bottom edge the page starts scrolling by itself.
const SCROLL_EDGE: f64 = 56.0;

#[derive(Debug, Clone, Copy, Default)]
struct Pointer {
    x: f64,
    y: f64,
    start_y: f64,
    touch: bool,
    pressed: bool,
    /// The last press lifted a task, so the click that ends it isn't a tap.
    dragged: bool,
}

/// The task in hand, shared by the list, its rows and the ghost.
#[derive(Clone, Copy)]
pub(crate) struct Drag {
    /// The task in hand, once the pointer has moved far enough to lift it.
    pub(crate) lifted: RwSignal<Option<i64>>,
    /// What dropping it now would do.
    pub(crate) target: RwSignal<Target>,
    /// The ghost's top, left and width in pixels.
    pub(crate) ghost: RwSignal<(f64, f64, f64)>,
    /// The insertion rule: the section it's in, and how far below the section's top.
    pub(crate) line: RwSignal<Option<(Section, f64)>>,
    groups: Signal<Vec<Vec<i64>>>,
    on_cancel: Callback<()>,
    pointer: StoredValue<Pointer>,
    /// What the row that was pressed does with a drop.
    on_drop: StoredValue<Option<Callback<Target>>>,
    scroll: StoredValue<Option<IntervalHandle>>,
    /// While a task is in hand, the window follows the pointer rather than the grip, which goes
    /// away if the list is drawn again mid-drag.
    listeners: StoredValue<Vec<WindowListenerHandle>, LocalStorage>,
}

impl Drag {
    /// Dragging within an order of these groups of task IDs; `on_cancel` hears when a task is put
    /// back where it was.
    pub(crate) fn new(groups: Signal<Vec<Vec<i64>>>, on_cancel: Callback<()>) -> Self {
        Self {
            lifted: RwSignal::new(None),
            target: RwSignal::new(Target::Stay),
            ghost: RwSignal::new((0.0, 0.0, 0.0)),
            line: RwSignal::new(None),
            groups,
            on_cancel,
            pointer: StoredValue::new(Pointer::default()),
            on_drop: StoredValue::new(None),
            scroll: StoredValue::new(None),
            listeners: StoredValue::new_local(Vec::new()),
        }
    }

    fn press(self, event: &PointerEvent, on_drop: Callback<Target>) {
        if event.button() != 0 {
            return;
        }
        // no text selection, and no scrolling on a touch screen
        event.prevent_default();
        if let Some(grip) = element(event) {
            let _ = grip.set_pointer_capture(event.pointer_id());
        }
        let y = f64::from(event.client_y());
        self.pointer.set_value(Pointer {
            x: f64::from(event.client_x()),
            y,
            start_y: y,
            touch: event.pointer_type() == "touch",
            pressed: true,
            dragged: false,
        });
        self.on_drop.set_value(Some(on_drop));
    }

    /// The pointer moved on the grip: lifts the task once it has moved far enough.
    fn moved(self, id: i64, event: &PointerEvent) {
        let mut pointer = self.pointer.get_value();
        if !pointer.pressed || self.lifted.get_untracked().is_some() {
            return;
        }
        pointer.x = f64::from(event.client_x());
        pointer.y = f64::from(event.client_y());
        self.pointer.set_value(pointer);
        if (pointer.y - pointer.start_y).abs() <= LIFT_AFTER {
            return;
        }
        let Some(row) = element(event).and_then(|grip| closest(&grip, ".task-list-row")) else {
            return;
        };
        self.lift(id, &row);
        self.follow(id);
    }

    /// The pointer moved anywhere while the task is in hand.
    fn track(self, id: i64, event: &PointerEvent) {
        if self.lifted.get_untracked() != Some(id) {
            return;
        }
        self.pointer.update_value(|pointer| {
            pointer.x = f64::from(event.client_x());
            pointer.y = f64::from(event.client_y());
        });
        self.follow(id);
    }

    fn lift(self, id: i64, row: &Element) {
        let rect = row.get_bounding_client_rect();
        self.ghost.set((0.0, rect.left(), rect.width()));
        self.lifted.set(Some(id));
        set_dragging(true);
        let scroll =
            set_interval_with_handle(move || self.edge_scroll(id), Duration::from_millis(16)).ok();
        self.scroll.set_value(scroll);
        let listeners = vec![
            window_event_listener(ev::pointermove, move |event| self.track(id, &event)),
            window_event_listener(ev::pointerup, move |_| self.release()),
            window_event_listener(ev::pointercancel, move |_| self.cancel()),
            window_event_listener(ev::keydown, move |event| {
                if event.key() == "Escape" {
                    self.cancel();
                }
            }),
        ];
        self.listeners.set_value(listeners);
    }

    /// Moves the ghost to the pointer and works out what dropping there would do.
    fn follow(self, id: i64) {
        let pointer = self.pointer.get_value();
        // under a mouse pointer, and above a finger so the finger doesn't hide it; never over the
        // insertion rule it's showing
        let height = document()
            .query_selector(".task-list-ghost")
            .ok()
            .flatten()
            .map_or(64.0, |ghost| ghost.get_bounding_client_rect().height());
        let top = if pointer.touch {
            pointer.y - height - 20.0
        } else {
            pointer.y + 14.0
        };
        self.ghost.update(|ghost| ghost.0 = top);
        let target = self.hit(id, pointer.x, pointer.y);
        if self.target.get_untracked() != target {
            self.line.set(line(&target));
            self.target.set(target);
        }
    }

    /// Scrolls the page while the pointer rests near the window's top or bottom edge.
    fn edge_scroll(self, id: i64) {
        let pointer = self.pointer.get_value();
        let height = window()
            .inner_height()
            .ok()
            .and_then(|height| height.as_f64())
            .unwrap_or_default();
        let speed = if pointer.y < SCROLL_EDGE {
            -((SCROLL_EDGE - pointer.y) / 4.0).ceil()
        } else if pointer.y > height - SCROLL_EDGE {
            ((pointer.y - (height - SCROLL_EDGE)) / 4.0).ceil()
        } else {
            return;
        };
        window().scroll_by_with_x_and_y(0.0, speed);
        self.follow(id);
    }

    /// The pointer let go of the grip before the task was lifted: a tap.
    fn unpress(self) {
        self.pointer.update_value(|pointer| pointer.pressed = false);
    }

    /// Drops the task in hand where the pointer is.
    fn release(self) {
        self.unpress();
        if self.lifted.get_untracked().is_none() {
            return;
        }
        self.pointer.update_value(|pointer| pointer.dragged = true);
        let target = self.target.get_untracked();
        self.finish();
        if let Some(on_drop) = self.on_drop.try_update_value(Option::take).flatten() {
            on_drop.run(target);
        }
    }

    /// Puts the task in hand back where it was.
    fn cancel(self) {
        self.unpress();
        if self.lifted.get_untracked().is_some() {
            self.pointer.update_value(|pointer| pointer.dragged = true);
            self.finish();
            self.on_cancel.run(());
        }
    }

    fn finish(self) {
        self.lifted.set(None);
        self.target.set(Target::Stay);
        self.line.set(None);
        set_dragging(false);
        if let Some(scroll) = self.scroll.try_update_value(Option::take).flatten() {
            scroll.clear();
        }
        for listener in self
            .listeners
            .try_update_value(std::mem::take)
            .unwrap_or_default()
        {
            listener.remove();
        }
    }

    /// Whether a click on the grip ends a drag, rather than being a tap.
    fn take_dragged(self) -> bool {
        self.pointer
            .try_update_value(|pointer| std::mem::take(&mut pointer.dragged))
            .unwrap_or_default()
    }

    /// What dropping task `id` at (`x`, `y`) would do.
    fn hit(self, id: i64, x: f64, y: f64) -> Target {
        #[expect(
            clippy::cast_possible_truncation,
            reason = "pixel coordinates fit in an f32"
        )]
        let Some(element) = document().element_from_point(x as f32, y as f32) else {
            return Target::Stay;
        };
        let Some(section) = closest(&element, "[data-section]") else {
            return Target::Stay;
        };
        let in_order = self
            .groups
            .with_untracked(|groups| groups.iter().flatten().any(|&other| other == id));
        match section.get_attribute("data-section").as_deref() {
            Some("deadline") => Target::Deadline,
            Some("unranked") if in_order => Target::Unranked,
            Some("ordered") => {
                let groups = order::without(&self.groups.get_untracked(), id);
                if groups.is_empty() {
                    return Target::First;
                }
                match closest(&element, ".task-list-row") {
                    // over a sub-task: after the family it is part of
                    Some(row) if row.has_attribute("data-root") => {
                        match row
                            .get_attribute("data-root")
                            .and_then(|root| root.parse().ok())
                        {
                            Some(root) if root != id => order::on_row(&groups, root, 1.0),
                            _ => Target::Stay,
                        }
                    }
                    Some(row) => match row_id(&row) {
                        Some(row_id) if row_id != id => {
                            let rect = row.get_bounding_client_rect();
                            order::on_row(&groups, row_id, (y - rect.top()) / rect.height())
                        }
                        _ => Target::Stay,
                    },
                    None => order::between(&groups, &middles(&groups), y),
                }
            }
            _ => Target::Stay,
        }
    }
}

/// The handle a task is dragged by. A tap or Enter selects the task instead, whose note offers
/// the same moves without dragging (WCAG 2.5.7).
#[component]
pub(crate) fn Grip(
    id: i64,
    label: String,
    drag: Drag,
    on_tap: Callback<()>,
    on_drop: Callback<Target>,
) -> impl IntoView {
    view! {
        <button
            type="button"
            class="task-list-grip"
            aria-label=label
            aria-describedby=GRIP_HINT
            on:pointerdown=move |event| drag.press(&event, on_drop)
            on:pointermove=move |event| drag.moved(id, &event)
            on:pointerup=move |_| drag.unpress()
            on:pointercancel=move |_| drag.unpress()
            on:click=move |_| {
                if !drag.take_dragged() {
                    on_tap.run(());
                }
            }
        >
            <Icon name=IconName::Grip />
        </button>
    }
}

/// Where in `section` the task in hand would go: a rule across the list with end ticks.
#[component]
pub(crate) fn DropLine(section: Section, drag: Drag) -> impl IntoView {
    let top = move || {
        drag.line
            .get()
            .filter(|&(line_section, _)| line_section == section)
            .map(|(_, top)| top)
    };
    view! {
        <div
            class="task-list-drop"
            hidden=move || top().is_none()
            style:top=move || top().map(|top| format!("{top}px")).unwrap_or_default()
        ></div>
    }
}

/// Where the insertion rule goes for `target`: on the edge of the group it's next to, or under
/// the last task in Unranked.
fn line(target: &Target) -> Option<(Section, f64)> {
    let (block, bottom) = match target {
        Target::Before(group) => (group_element(*group.first()?)?, false),
        Target::After(group) => (group_element(*group.last()?)?, true),
        Target::Unranked => (
            find(r#"[data-section="unranked"] .task-list-rows > :last-child"#)?,
            true,
        ),
        _ => return None,
    };
    let section = closest(&block, "[data-section]")?;
    let kind = match section.get_attribute("data-section").as_deref() {
        Some("ordered") => Section::Ordered,
        Some("unranked") => Section::Unranked,
        _ => return None,
    };
    let rect = block.get_bounding_client_rect();
    let edge = if bottom { rect.bottom() } else { rect.top() };
    Some((kind, edge - section.get_bounding_client_rect().top()))
}

/// The middles of the rows of these tasks, top to bottom.
fn middles(groups: &[Vec<i64>]) -> Vec<(i64, f64)> {
    groups
        .iter()
        .flatten()
        .filter_map(|&id| {
            let rect = row(id)?.get_bounding_client_rect();
            Some((id, rect.top() + rect.height() / 2.0))
        })
        .collect()
}

fn row(id: i64) -> Option<Element> {
    find(&format!(r#".task-list-row[data-id="{id}"]"#))
}

/// The row of task `id`, or the tie or family (the task with its sub-tasks) it's part of.
fn group_element(id: i64) -> Option<Element> {
    let row = row(id)?;
    Some(
        closest(&row, ".task-list-tie")
            .or_else(|| closest(&row, ".task-list-family"))
            .unwrap_or(row),
    )
}

fn row_id(row: &Element) -> Option<i64> {
    row.get_attribute("data-id")?.parse().ok()
}

fn find(selector: &str) -> Option<Element> {
    document().query_selector(selector).ok().flatten()
}

fn closest(element: &Element, selector: &str) -> Option<Element> {
    element.closest(selector).ok().flatten()
}

fn element(event: &PointerEvent) -> Option<Element> {
    event.current_target()?.dyn_into().ok()
}

/// Keeps the whole page from selecting text and shows the grabbing hand while a task is in hand.
fn set_dragging(on: bool) {
    if let Some(body) = document().body() {
        let _ = body.class_list().toggle_with_force("is-dragging", on);
    }
}
