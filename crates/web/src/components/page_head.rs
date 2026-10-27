use leptos::prelude::*;

use crate::i18n::{t_string, use_i18n};

/// The page title and the line under it. Styles: `style/components/page-head.css`.
#[component]
pub(crate) fn PageHead(
    /// The page title; also used for the document title.
    #[prop(into)]
    title: Signal<String>,
    /// The line under the title.
    children: Children,
) -> impl IntoView {
    let i18n = use_i18n();
    Effect::new(move || {
        let title = title.get();
        let document_title = if title.is_empty() {
            "eventually".to_owned()
        } else {
            t_string!(i18n, document_title, page = title)
        };
        document().set_title(&document_title);
    });

    view! {
        <div class="page-head">
            <h1 class="page-head-title">{title}</h1>
            <p class="page-head-lede">{children()}</p>
        </div>
    }
}
