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
    /// Figures beside the title, such as Next up's hours needed and free.
    #[prop(default = None)]
    figures: Option<ViewFn>,
    /// Whether the title is someone's own words, such as a task's title, set as written rather
    /// than in capitals.
    #[prop(optional)]
    as_written: bool,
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

    let has_figures = figures.is_some();
    view! {
        <div class="page-head" class:has-figures=has_figures>
            <div class="page-head-text">
                // focusable from script, so the shell can take the focus to it after a navigation
                <h1 class="page-head-title" class:is-as-written=as_written tabindex="-1">
                    {title}
                </h1>
                <p class="page-head-lede">{children()}</p>
            </div>
            {figures.map(|figures| figures.run())}
        </div>
    }
}
