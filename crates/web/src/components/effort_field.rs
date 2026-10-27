use leptos::prelude::*;

use crate::effort::{self, Choice, PRESETS};
use crate::i18n::{t, use_i18n};
use crate::words;

/// An estimate or remaining effort: one of the minute presets, or whole hours typed in (T2).
/// Styles: `style/components/form.css`.
#[component]
pub(crate) fn EffortField(
    /// The radios' name, unique on the page.
    name: &'static str,
    #[prop(into)] label: Signal<String>,
    /// The hours box's accessible name.
    #[prop(into)]
    hours_label: Signal<String>,
    /// In minutes; `None` for no estimate, or for nothing picked.
    value: RwSignal<Option<i64>>,
    /// Set once the person changes the field.
    touched: RwSignal<bool>,
    /// Whether "None" is offered.
    #[prop(optional)]
    allow_none: bool,
    /// Shown under the choices.
    #[prop(into)]
    hint: Signal<Option<String>>,
) -> impl IntoView {
    let i18n = use_i18n();
    let hours_text = RwSignal::new(String::new());
    let choice = move || value.get().map(Choice::of);

    // the hours box follows the value when it changes from outside, such as after a check-in
    Effect::new(move || match choice() {
        Some(Choice::Hours(hours)) => {
            if effort::parse_hours(&hours_text.get_untracked()) != Some(hours) {
                hours_text.set(hours.to_string());
            }
        }
        Some(Choice::Preset(_)) => hours_text.set(String::new()),
        None => {}
    });

    let pick = move |minutes: Option<i64>| {
        move |_| {
            value.set(minutes);
            touched.set(true);
        }
    };
    let none = allow_none.then(|| {
        view! {
            <label class="form-option">
                <input type="radio" name=name prop:checked=move || value.get().is_none() on:change=pick(None) />
                {t!(i18n, task_page.estimate_none)}
            </label>
        }
    });
    let presets = PRESETS
        .into_iter()
        .map(|minutes| {
            view! {
                <label class="form-option">
                    <input
                        type="radio"
                        name=name
                        prop:checked=move || choice() == Some(Choice::Preset(minutes))
                        on:change=pick(Some(minutes))
                    />
                    {words::amount(i18n, effort::Amount::Minutes(minutes))}
                </label>
            }
        })
        .collect_view();

    view! {
        <fieldset class="form-field form-options">
            <legend class="form-label">{label}</legend>
            <div class="form-options-row">
                {none}
                {presets}
                <label class="form-hours" class:is-set=move || matches!(choice(), Some(Choice::Hours(_)))>
                    <input
                        type="number"
                        min="1"
                        step="1"
                        inputmode="numeric"
                        placeholder="–"
                        aria-label=hours_label
                        prop:value=hours_text
                        on:input=move |event| {
                            let text = event_target_value(&event);
                            value.set(effort::parse_hours(&text).map(|hours| hours * 60));
                            hours_text.set(text);
                            touched.set(true);
                        }
                    />
                    <span aria-hidden="true">{t!(i18n, task_page.hours_suffix)}</span>
                </label>
            </div>
            {move || hint.get().map(|hint| view! { <span class="form-hint">{hint}</span> })}
        </fieldset>
    }
}
