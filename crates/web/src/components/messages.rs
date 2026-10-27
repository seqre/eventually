use leptos::prelude::*;

use crate::api::ApiError;
use crate::i18n::{t, use_i18n};

/// The line shown when the server can't be reached.
#[component]
pub(crate) fn ServerError() -> impl IntoView {
    let i18n = use_i18n();
    t!(i18n, errors.unreachable, <b> = <b />)
}

/// A failed call, as a line in a form. Server-side rules come back with the server's own words.
/// Styles: `style/components/form.css`.
#[component]
pub(crate) fn ErrorLine(#[prop(into)] error: Signal<Option<ApiError>>) -> impl IntoView {
    let i18n = use_i18n();
    move || {
        error.get().map(|error| {
            let message = match (error.status, error.detail) {
                (0, _) => t!(i18n, errors.unreachable, <b> = <b />).into_any(),
                (_, Some(detail)) => t!(i18n, errors.refused, <b> = <b />, detail).into_any(),
                (_, None) => t!(i18n, errors.failed, <b> = <b />).into_any(),
            };
            view! { <p class="form-message" role="alert">{message}</p> }
        })
    }
}
