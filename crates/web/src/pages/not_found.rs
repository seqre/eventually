use leptos::prelude::*;

use crate::components::PageHead;

/// Shown for any client-side route the app doesn't know.
#[component]
pub(crate) fn NotFoundPage() -> impl IntoView {
    view! {
        <PageHead title="Not found">
            <b>"Nothing lives here."</b>
            " "
            <a href="/">"Back to the start"</a>
            "."
        </PageHead>
    }
}
