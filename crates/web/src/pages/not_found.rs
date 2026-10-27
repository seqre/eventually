use leptos::prelude::*;

use crate::components::PageHead;
use crate::i18n::{t, t_string, use_i18n};

/// Shown for any client-side route the app doesn't know, and for categories and tasks that
/// don't exist.
#[component]
pub(crate) fn NotFoundPage() -> impl IntoView {
    let i18n = use_i18n();
    view! {
        <PageHead title=Signal::derive(move || t_string!(i18n, not_found.title).to_owned())>
            {t!(i18n, not_found.lede, <b> = <b />, <a> = <a href="/" />)}
        </PageHead>
    }
}
