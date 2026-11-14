//! Forms that save themselves as they change. A choice saves as it is made, and typing saves when
//! the field is left, on Enter, or after a pause. What can't be read isn't sent: the form says
//! why, and it saves once it can. Only one save is on its way at a time, and whatever changed
//! meanwhile follows it. A form's "Saved." line keeps its place, so nothing moves under the
//! pointer, and hides while there's something newer to save. Styles: `style/components/form.css`.

use std::future::Future;
use std::rc::Rc;
use std::time::Duration;

use leptos::ev::{Event, KeyboardEvent, MouseEvent, SubmitEvent};
use leptos::leptos_dom::helpers::{TimeoutHandle, set_timeout_with_handle};
use leptos::prelude::*;
use leptos::task::spawn_local;
use wasm_bindgen::JsCast as _;

/// How long typing has to pause before it is saved.
const TYPING_PAUSE: Duration = Duration::from_millis(1000);

/// How long after a change to look again, since some fields pass their value on through an effect.
const SETTLING: Duration = Duration::from_millis(50);

/// A form's saving, made once for the form with [`Autosave::new`] and given to [`AutosaveForm`].
#[derive(Clone, Copy)]
pub(crate) struct Autosave {
    timer: StoredValue<Option<TimeoutHandle>>,
    /// Whether the form holds something newer than what was last saved.
    unsaved: RwSignal<bool>,
    /// Sends what the form holds, if it has changed.
    save: StoredValue<Rc<dyn Fn()>, LocalStorage>,
    /// Notes what the form holds before anything in it changes.
    settle: StoredValue<Rc<dyn Fn()>, LocalStorage>,
    /// Forgets what was last sent.
    forget: StoredValue<Rc<dyn Fn()>, LocalStorage>,
}

impl Autosave {
    /// `read` gives what the form would send, or `None` while it can't be read or there is
    /// nothing to send, and `send` sends it and says whether that worked.
    pub(crate) fn new<T, Fut>(
        read: impl Fn() -> Option<T> + 'static,
        send: impl Fn(T) -> Fut + 'static,
    ) -> Self
    where
        T: Clone + PartialEq + 'static,
        Fut: Future<Output = bool> + 'static,
    {
        let read = Rc::new(read);
        let send = Rc::new(send);
        let last = StoredValue::new_local(None::<T>);
        let sending = StoredValue::new(false);
        let again = StoredValue::new(false);
        let save = StoredValue::new_local(Rc::new(|| {}) as Rc<dyn Fn()>);
        let timer = StoredValue::new(None::<TimeoutHandle>);
        let unsaved = RwSignal::new(false);
        let settled = move || {
            if timer.with_value(Option::is_none) {
                unsaved.set(false);
            }
        };
        let settle = {
            let read = Rc::clone(&read);
            Rc::new(move || {
                if last.with_value(Option::is_none) {
                    last.set_value(read());
                }
            }) as Rc<dyn Fn()>
        };
        save.set_value(Rc::new(move || {
            if sending.get_value() {
                again.set_value(true);
                return;
            }
            let Some(value) = read() else {
                settled();
                return;
            };
            if last.with_value(|last| last.as_ref() == Some(&value)) {
                settled();
                return;
            }
            last.set_value(Some(value.clone()));
            sending.set_value(true);
            unsaved.set(true);
            let send = Rc::clone(&send);
            spawn_local(async move {
                let worked = send(value).await;
                // the page may have gone meanwhile
                if sending.try_set_value(false).is_some() {
                    return;
                }
                if !worked {
                    last.set_value(None);
                }
                if again.get_value() {
                    again.set_value(false);
                    save.with_value(|save| save());
                } else {
                    settled();
                }
            });
        }));
        Self {
            timer,
            unsaved,
            save,
            settle: StoredValue::new_local(settle),
            forget: StoredValue::new_local(Rc::new(move || last.set_value(None))),
        }
    }

    /// For after the form's values changed some other way: what it held last says nothing now.
    pub(crate) fn forget(self) {
        self.forget.with_value(|forget| forget());
    }

    /// Saves now what the form holds, and looks again once it has settled. Saving right away
    /// matters when the page is about to go, as it is when a click on a link ends the typing.
    pub(crate) fn commit(self) {
        self.clear_timer();
        self.save.with_value(|save| save());
        self.save_after(SETTLING);
    }

    /// Saves what the form holds once typing has paused.
    fn typed(self) {
        self.unsaved.set(true);
        self.save_after(TYPING_PAUSE);
    }

    fn clear_timer(self) {
        if let Some(timer) = self.timer.get_value() {
            timer.clear();
            self.timer.set_value(None);
        }
    }

    fn save_after(self, delay: Duration) {
        self.clear_timer();
        let handle = set_timeout_with_handle(
            move || {
                // the page may have gone meanwhile
                if self.timer.try_set_value(None).is_none()
                    && let Some(save) = self.save.try_with_value(Rc::clone)
                {
                    save();
                }
            },
            delay,
        );
        self.timer.set_value(handle.ok());
    }
}

/// A form that saves itself with `autosave`, with no button to do so.
#[component]
pub(crate) fn AutosaveForm(autosave: Autosave, children: Children) -> impl IntoView {
    let on_control = |event: &MouseEvent| {
        event
            .target()
            .and_then(|target| target.dyn_into::<web_sys::Element>().ok())
            .and_then(|element| element.closest("button").ok().flatten())
            .is_some()
    };
    view! {
        <form
            class="form is-autosave"
            class:is-unsaved=autosave.unsaved
            on:submit=move |event: SubmitEvent| {
                event.prevent_default();
                autosave.commit();
            }
            on:focusin=move |_| autosave.settle.with_value(|settle| settle())
            on:input=move |_: Event| autosave.typed()
            on:change=move |_: Event| autosave.commit()
            // the choices made with a button, such as adding a row or going back to the usual values
            on:click=move |event: MouseEvent| {
                if on_control(&event) {
                    autosave.commit();
                }
            }
            // a form without a submit button doesn't send itself on Enter
            on:keydown=move |event: KeyboardEvent| {
                let in_box = event
                    .target()
                    .and_then(|target| target.dyn_into::<web_sys::HtmlInputElement>().ok())
                    .is_some();
                if event.key() == "Enter" && in_box {
                    event.prevent_default();
                    autosave.commit();
                }
            }
        >
            {children()}
        </form>
    }
}
