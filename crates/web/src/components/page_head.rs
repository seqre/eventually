use leptos::prelude::*;

/// The page title and the line under it. Styles: `style/components/page-head.css`.
#[component]
pub(crate) fn PageHead(
    /// The page title; also used for the document title.
    title: &'static str,
    /// The line under the title.
    children: Children,
) -> impl IntoView {
    document().set_title(&format!("{title} · eventually"));

    view! {
        <div class="page-head">
            <h1 class="page-head-title">{title}</h1>
            <p class="page-head-lede">{children()}</p>
        </div>
    }
}
