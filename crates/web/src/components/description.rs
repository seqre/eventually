//! A task's description (T17): the mark on its row, the section of its page where it's read and
//! written, and the field of the forms that add a task. Styles:
//! `style/components/description.css`.

use eventually_api::{Task, Update, UpdateTask};
use leptos::ev::{MouseEvent, PointerEvent};
use leptos::html::{Button, Textarea};
use leptos::prelude::*;
use wasm_bindgen::JsCast as _;

use crate::api::{self, ApiError};
use crate::autosave::{Autosave, AutosaveForm};
use crate::components::{ErrorLine, Icon, IconName};
use crate::i18n::{t, use_i18n};
use crate::markdown;

/// The most characters of a description its row shows on hover.
const EXCERPT_LENGTH: usize = 200;
/// How long the excerpt stays after the pointer leaves the mark, so it can cross the gap onto
/// the excerpt itself.
const EXCERPT_GRACE: std::time::Duration = std::time::Duration::from_millis(300);

/// After a task's title on a row: it has a description, whose start shows beside it while a mouse
/// or pen is over it. A click on it is the row's.
///
/// The excerpt follows WCAG 1.4.13: the pointer can move onto it (it is inside the mark, and stays
/// a moment after the pointer leaves, to cross the gap), and Escape closes it without moving the
/// pointer.
#[component]
pub(crate) fn DescriptionMark(text: String) -> impl IntoView {
    let i18n = use_i18n();
    let text = StoredValue::new(text);
    // where the excerpt goes, as the style that puts it there
    let shown = RwSignal::new(None::<String>);
    // counts the pointer's comings and goings, so a hide that's waiting knows it was called off
    let visits = StoredValue::new(0_u32);
    let hide_soon = move |_| {
        let visit = visits.get_value() + 1;
        visits.set_value(visit);
        set_timeout(
            move || {
                if visits.try_get_value() == Some(visit) {
                    shown.set(None);
                }
            },
            EXCERPT_GRACE,
        );
    };
    close_on_escape(shown);
    let show = move |event: PointerEvent| {
        visits.update_value(|visit| *visit += 1);
        if event.pointer_type() == "touch" || shown.with_untracked(Option::is_some) {
            return;
        }
        let Some(mark) = event
            .current_target()
            .and_then(|target| target.dyn_into::<web_sys::Element>().ok())
        else {
            return;
        };
        shown.set(Some(place_beside(&mark.get_bounding_client_rect())));
    };
    // the row's radio lies under the mark, so the click goes on to it
    let click = move |event: MouseEvent| {
        let radio = event
            .current_target()
            .and_then(|target| target.dyn_into::<web_sys::Element>().ok())
            .and_then(|mark| mark.closest(".task-list-row").ok().flatten())
            .and_then(|row| row.query_selector(":scope > input").ok().flatten())
            .and_then(|radio| radio.dyn_into::<web_sys::HtmlElement>().ok());
        if let Some(radio) = radio {
            radio.click();
        }
    };
    view! {
        <span
            class="description-mark"
            on:pointerenter=show
            on:pointerleave=hide_soon
            on:click=click
        >
            <Icon name=IconName::Text />
            <span class="sr-only">{t!(i18n, description.mark)}</span>
            {move || {
                shown
                    .get()
                    .map(|style| {
                        let excerpt = text.with_value(|text| markdown::excerpt(text, EXCERPT_LENGTH));
                        // a click here is for selecting the text, not the row
                        view! {
                            <span
                                class="description-peek"
                                aria-hidden="true"
                                style=style
                                on:click=|event: MouseEvent| event.stop_propagation()
                            >
                                {excerpt}
                            </span>
                        }
                    })
            }}
        </span>
    }
}

/// While the excerpt is shown, Escape closes it. The listener is there only then, since a list
/// has a mark on many rows.
fn close_on_escape(shown: RwSignal<Option<String>>) {
    let listener = StoredValue::new_local(None::<WindowListenerHandle>);
    let stop = move || {
        if let Some(handle) = listener.try_update_value(Option::take).flatten() {
            handle.remove();
        }
    };
    Effect::new(move || {
        stop();
        if shown.with(Option::is_some) {
            let handle = window_event_listener(leptos::ev::keydown, move |event| {
                if event.key() == "Escape" {
                    shown.set(None);
                }
            });
            listener.set_value(Some(handle));
        }
    });
    on_cleanup(stop);
}

/// The excerpt's place for a mark at `rect`: under it, or over it near the foot of the window,
/// and kept inside the window's sides.
fn place_beside(rect: &web_sys::DomRect) -> String {
    /// The widest the excerpt gets, and the room it keeps from the window's sides and the mark.
    const WIDTH: f64 = 320.0;
    const MARGIN: f64 = 16.0;
    const GAP: f64 = 6.0;
    /// About as tall as an excerpt gets.
    const ROOM: f64 = 180.0;
    let window = window();
    let size = |value: Result<wasm_bindgen::JsValue, _>| {
        value.ok().and_then(|value| value.as_f64()).unwrap_or(0.0)
    };
    let (width, height) = (size(window.inner_width()), size(window.inner_height()));
    let left = rect.left().min(width - WIDTH - MARGIN).max(MARGIN);
    if rect.bottom() + ROOM > height {
        format!("left: {left}px; bottom: {}px", height - rect.top() + GAP)
    } else {
        format!("left: {left}px; top: {}px", rect.bottom() + GAP)
    }
}

/// The description as the server keeps it: without the blank lines around it, or `None` for a
/// blank one.
pub(crate) fn tidy(text: &str) -> Option<String> {
    let text = text.trim_end();
    let blank_lines: usize = text
        .split_inclusive('\n')
        .take_while(|line| line.trim().is_empty())
        .map(str::len)
        .sum();
    let text = &text[blank_lines..];
    (!text.is_empty()).then(|| text.to_owned())
}

/// On the task page: the description read as Markdown, and Edit to write it in a box that saves
/// itself; "Add a description" while there is none.
#[component]
pub(crate) fn DescriptionSection(
    /// The task as the server has it now.
    live: RwSignal<Task>,
    /// Called with the task after the description is saved.
    saved_task: Callback<Task>,
) -> impl IntoView {
    let i18n = use_i18n();
    let editing = RwSignal::new(false);
    let text =
        RwSignal::new(live.with_untracked(|task| task.description.clone().unwrap_or_default()));
    // the description as last saved, which the box is compared with
    let stored = StoredValue::new(live.with_untracked(|task| task.description.clone()));
    let saved = RwSignal::new(false);
    let error = RwSignal::new(None::<ApiError>);
    let edit_button = NodeRef::<Button>::new();

    // a change made elsewhere shows here, unless it's being written
    Effect::new(move || {
        let description = live.with(|task| task.description.clone());
        if !editing.get_untracked() && description != stored.get_value() {
            stored.set_value(description.clone());
            text.set(description.unwrap_or_default());
        }
    });
    let saving = Saving {
        id: live.with_untracked(|task| task.id),
        text,
        stored,
        saved,
        error,
        saved_task,
    };
    let autosave = saving.autosave();

    let start = move |_| {
        saved.set(false);
        editing.set(true);
    };
    let done = Callback::new(move |()| {
        autosave.commit();
        editing.set(false);
        // once Edit is back in its place
        request_animation_frame(move || {
            if let Some(button) = edit_button.get_untracked() {
                let _ = button.focus();
            }
        });
    });
    let html = Memo::new(move |_| markdown::to_html(&text.get()));
    // a memo, so typing doesn't make the box again
    let adding = Memo::new(move |_| !editing.get() && text.with(|text| text.trim().is_empty()));

    move || {
        if adding.get() {
            return view! {
                <p class="description-add">
                    <button type="button" class="action" node_ref=edit_button on:click=start>
                        <Icon name=IconName::Plus />
                        {t!(i18n, description.add)}
                    </button>
                </p>
            }
            .into_any();
        }
        let (body, action) = if editing.get() {
            (
                view! { <DescriptionBox autosave saving done /> }.into_any(),
                view! {
                    <button type="button" class="action" on:click=move |_| done.run(())>
                        {t!(i18n, description.done)}
                    </button>
                }
                .into_any(),
            )
        } else {
            (
                view! { <div class="description-text" inner_html=html></div> }.into_any(),
                view! {
                    <button type="button" class="action" node_ref=edit_button on:click=start>
                        {t!(i18n, description.edit)}
                    </button>
                }
                .into_any(),
            )
        };
        view! {
            <section class="description" aria-labelledby="description-heading">
                <div class="description-head">
                    <h2 id="description-heading">{t!(i18n, description.heading)}</h2>
                    {action}
                </div>
                {body}
            </section>
        }
        .into_any()
    }
}

/// Where the description being written is, and what saving it says.
#[derive(Clone, Copy)]
struct Saving {
    /// The task's ID.
    id: i64,
    /// What the box holds.
    text: RwSignal<String>,
    /// The description as last saved.
    stored: StoredValue<Option<String>>,
    saved: RwSignal<bool>,
    error: RwSignal<Option<ApiError>>,
    saved_task: Callback<Task>,
}

impl Saving {
    /// Saves the box whenever it holds something other than what was last saved.
    fn autosave(self) -> Autosave {
        Autosave::new(
            move || {
                let new = tidy(&self.text.get_untracked());
                (new != self.stored.get_value()).then_some(new)
            },
            move |new: Option<String>| async move {
                let update = UpdateTask {
                    description: new.map_or(Update::Clear, Update::Set),
                    ..UpdateTask::default()
                };
                match api::update_task(self.id, &update).await {
                    Ok(task) => {
                        self.error.set(None);
                        self.stored.set_value(task.description.clone());
                        self.saved.set(true);
                        self.saved_task.run(task);
                        true
                    }
                    Err(failure) => {
                        self.error.set(Some(failure));
                        false
                    }
                }
            },
        )
    }
}

/// The box the description is written in, focused as it appears; Escape is Done.
#[component]
fn DescriptionBox(autosave: Autosave, saving: Saving, done: Callback<()>) -> impl IntoView {
    let i18n = use_i18n();
    let input = NodeRef::<Textarea>::new();
    Effect::new(move || {
        if let Some(input) = input.get() {
            let _ = input.focus();
        }
    });
    view! {
        <AutosaveForm autosave on:input=move |_| saving.saved.set(false)>
            <textarea
                class="form-input description-input"
                aria-labelledby="description-heading"
                aria-describedby="description-hint"
                node_ref=input
                bind:value=saving.text
                on:keydown=move |event| {
                    if event.key() == "Escape" {
                        event.prevent_default();
                        done.run(());
                    }
                }
            ></textarea>
            <span class="form-hint" id="description-hint">
                {t!(i18n, description.hint, <code> = <code />)}
            </span>
            <ErrorLine error=saving.error />
            <p class="form-message" role="status">
                {move || saving.saved.get().then(|| t!(i18n, task_page.saved, <b> = <b />))}
            </p>
        </AutosaveForm>
    }
}

/// The Description field of a form that adds a task.
#[component]
pub(crate) fn DescriptionField(
    value: RwSignal<String>,
    /// Whether it goes with the next task added from a quick-add line, rather than with the form.
    #[prop(optional)]
    with_next: bool,
) -> impl IntoView {
    let i18n = use_i18n();
    let hint = if with_next {
        t!(i18n, description.next_hint, <code> = <code />).into_any()
    } else {
        t!(i18n, description.field_hint, <code> = <code />).into_any()
    };
    view! {
        <label class="form-field">
            <span class="form-label">{t!(i18n, description.label)}</span>
            <textarea class="form-input description-input is-short" bind:value=value></textarea>
            <span class="form-hint">{hint}</span>
        </label>
    }
}
