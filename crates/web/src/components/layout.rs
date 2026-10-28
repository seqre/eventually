//! How a list is shown: as a list, a table or a Gantt chart (V1, V2). The choice is kept in the
//! page's address as `?view=table` or `?view=gantt`, so a link keeps it, and each browser
//! remembers the last one used on each page. Styles: `style/components/views.css`.

use leptos::prelude::*;
use leptos_router::NavigateOptions;
use leptos_router::hooks::{use_location, use_navigate, use_query_map};

use crate::i18n::{t, t_string, use_i18n};

/// How a list is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum Layout {
    /// The list with its sections (C4).
    #[default]
    List,
    /// A table, sortable by any column.
    Table,
    /// A Gantt chart, with the tasks without a deadline listed beside it (V3).
    Gantt,
}

impl Layout {
    const ALL: [Self; 3] = [Self::List, Self::Table, Self::Gantt];

    fn key(self) -> &'static str {
        match self {
            Self::List => "list",
            Self::Table => "table",
            Self::Gantt => "gantt",
        }
    }

    fn parse(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|layout| layout.key() == key)
    }

    /// Whether it shows the tasks that haven't started yet too, as the table and the Gantt
    /// chart do (T8).
    pub(crate) fn with_upcoming(self) -> bool {
        self != Self::List
    }
}

/// Where this browser remembers the last layout used on the page at `path`.
fn remembered_key(path: &str) -> String {
    format!("eventually.view:{path}")
}

fn storage() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok().flatten()
}

/// The layout the page's address asks for, or else the one last used on the page.
pub(crate) fn use_layout() -> Signal<Layout> {
    let query = use_query_map();
    let location = use_location();
    Signal::derive(move || {
        if let Some(layout) = query.with(|query| query.get_str("view").and_then(Layout::parse)) {
            return layout;
        }
        let path = location.pathname.get();
        storage()
            .and_then(|storage| storage.get_item(&remembered_key(&path)).ok().flatten())
            .and_then(|key| Layout::parse(&key))
            .unwrap_or_default()
    })
}

/// "List, Table, Gantt" as text tabs: picking one puts it in the page's address, keeping the
/// rest of it, and remembers it for the page.
#[component]
pub(crate) fn LayoutSwitch(layout: Signal<Layout>) -> impl IntoView {
    let i18n = use_i18n();
    let query = use_query_map();
    let location = use_location();
    let navigate = use_navigate();
    let pick = move |next: Layout| {
        let path = location.pathname.get_untracked();
        if let Some(storage) = storage() {
            // a browser that won't store it still shows the layout through the address
            let _ = storage.set_item(&remembered_key(&path), next.key());
        }
        let mut query = query.get_untracked();
        query.remove("view");
        if next != Layout::List {
            query.insert("view", next.key().to_owned());
        }
        navigate(
            &format!("{path}{}", query.to_query_string()),
            NavigateOptions {
                replace: true,
                scroll: false,
                ..NavigateOptions::default()
            },
        );
    };
    let tabs = Layout::ALL
        .into_iter()
        .map(|option| {
            let pick = pick.clone();
            let label = move || match option {
                Layout::List => t!(i18n, views.list).into_any(),
                Layout::Table => t!(i18n, views.table).into_any(),
                Layout::Gantt => t!(i18n, views.gantt).into_any(),
            };
            view! {
                <button
                    type="button"
                    class="filters-button"
                    aria-pressed=move || (layout.get() == option).to_string()
                    on:click=move |_| pick(option)
                >
                    {label}
                </button>
            }
        })
        .collect_view();
    view! {
        <div class="views filters" role="group" aria-label=move || t_string!(i18n, views.label)>
            {tabs}
        </div>
    }
}

/// What a click on a table's or a chart's row does: opens the task at `href`, as the title's link
/// in it does, unless the click was on that link or another control.
pub(crate) fn opens(href: String) -> impl Fn(leptos::ev::MouseEvent) + 'static {
    use wasm_bindgen::JsCast as _;
    let navigate = use_navigate();
    move |event| {
        let on_control = event
            .target()
            .and_then(|target| target.dyn_into::<web_sys::Element>().ok())
            .and_then(|element| element.closest("a, button").ok().flatten())
            .is_some();
        if !on_control {
            navigate(&href, NavigateOptions::default());
        }
    }
}
