use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos_router::NavigateOptions;
use leptos_router::components::Outlet;
use leptos_router::hooks::{use_location, use_navigate, use_query_map};

use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;

use crate::api;
use crate::components::{ClosedLine, Icon, IconName, PageHead, QuickAdd, ServerError, TimerPanel};
use crate::i18n::{t, t_string, use_i18n};
use crate::push;
use crate::state::{AppState, category_name, category_url, use_app};
use crate::timer;
use crate::tree;

/// The frame of the logged-in app: the sidebar on a desktop, the top bar and tab bar on a phone,
/// and the page in between. Styles: `style/components/{shell,sidebar,topbar,tabbar}.css`.
#[component]
pub(crate) fn Shell() -> impl IntoView {
    let app = AppState::new();
    provide_context(app);
    listen_for_digests(app);
    keep_timer(app);
    search_on_slash();
    focus_on_navigation();
    let i18n = use_i18n();

    // a 401 sends the browser to the login page, so an error here is anything else
    let failed = RwSignal::new(false);
    spawn_local(async move {
        match api::me().await {
            Ok(user) => app.user.set(Some(user)),
            Err(_) => failed.set(true),
        }
    });

    view! {
        <Show
            when=move || app.user.with(Option::is_some)
            fallback=move || {
                failed.get().then(|| view! {
                    <main class="shell-main">
                        <PageHead title=Signal::stored(String::new())>
                            <ServerError />
                        </PageHead>
                    </main>
                })
            }
        >
            // the first stop for the keyboard, shown only once it has the focus: past the
            // navigation, to the page itself
            <a
                class="skip-link"
                href="#main"
                on:click=move |event| {
                    event.prevent_default();
                    focus_page(true);
                }
            >
                {t!(i18n, nav.skip)}
            </a>
            <div class="shell">
                <Sidebar />
                <div class="shell-column">
                    <TopBar />
                    <TimerPanel strip=true />
                    <main class="shell-main" id="main" tabindex="-1">
                        <Outlet />
                    </main>
                    <ClosedLine />
                </div>
            </div>
            <TabBar />
        </Show>
    }
}

/// Takes the focus to the page's title, or to the page while it has none yet. Returns whether
/// there was a page to take it to. `scroll` brings it into view; after a navigation the router
/// has already put the page where it should be, at the top or where it was left.
fn focus_page(scroll: bool) -> bool {
    let target = document()
        .query_selector("main h1")
        .ok()
        .flatten()
        .or_else(|| document().get_element_by_id("main"))
        .and_then(|element| element.dyn_into::<web_sys::HtmlElement>().ok());
    let Some(target) = target else {
        return false;
    };
    let options = web_sys::FocusOptions::new();
    options.set_prevent_scroll(!scroll);
    let _ = target.focus_with_options(&options);
    true
}

/// After a navigation to another page, takes the focus to its title, so a screen reader says
/// where it is and the next Tab starts in the page, not back at the top of the navigation. A
/// page that has put the focus in a field of its own, such as Add's, keeps it there. Only the
/// path counts: a view or filter changed in the address stays on the same page.
fn focus_on_navigation() {
    let location = use_location();
    let previous = StoredValue::new(None::<String>);
    Effect::new(move || {
        let path = location.pathname.get();
        let before = previous.get_value();
        previous.set_value(Some(path.clone()));
        if before.is_none_or(|before| before == path) {
            return;
        }
        // the new page draws its title once its data is in, so look for it a few times
        try_focus_page(&path, 20);
    });
}

fn try_focus_page(path: &str, tries: u32) {
    let path = path.to_owned();
    set_timeout(
        move || {
            // another navigation since, which looks after itself
            if window().location().pathname().ok().as_deref() != Some(path.as_str()) {
                return;
            }
            let active = document().active_element();
            let in_page = active.as_ref().is_some_and(|element| {
                element.closest("main").ok().flatten().is_some() && element.id() != "main"
            });
            if in_page {
                return;
            }
            let has_title = document()
                .query_selector("main h1")
                .ok()
                .flatten()
                .is_some();
            if has_title || tries == 0 {
                focus_page(false);
            } else {
                try_focus_page(&path, tries - 1);
            }
        },
        std::time::Duration::from_millis(50),
    );
}

/// Keeps the unread count current: on start, whenever the app comes back into view, and when the
/// service worker says a digest was pushed.
fn listen_for_digests(app: AppState) {
    push::register();
    app.notifications_changed();
    let on_visible = window_event_listener(leptos::ev::visibilitychange, move |_| {
        if document().visibility_state() == web_sys::VisibilityState::Visible {
            app.notifications_changed();
        }
    });
    on_cleanup(move || on_visible.remove());
    if let Some(workers) = push::container() {
        let on_message = Closure::<dyn Fn(web_sys::MessageEvent)>::new(move |_| {
            app.notifications_changed();
        });
        workers.set_onmessage(Some(on_message.as_ref().unchecked_ref()));
        on_message.forget();
    }
}

/// Keeps the timer current (T5): fetched on start and whenever the app comes back into view, as
/// it may have been stopped on another device, and counting on a second at a time.
fn keep_timer(app: AppState) {
    app.refresh_timer();
    let on_visible = window_event_listener(leptos::ev::visibilitychange, move |_| {
        if document().visibility_state() == web_sys::VisibilityState::Visible {
            app.refresh_timer();
        }
    });
    let tick = set_interval_with_handle(
        move || {
            // only while a timer is running, so nothing else redraws
            if app
                .timer
                .with_untracked(|timer| timer.as_ref().is_some_and(|kept| kept.timer.running))
            {
                app.now_ms.set(timer::now_ms());
            }
        },
        std::time::Duration::from_secs(1),
    )
    .ok();
    on_cleanup(move || {
        on_visible.remove();
        if let Some(tick) = tick {
            tick.clear();
        }
    });
}

/// "/" anywhere but in a field goes to search (H3): the search page's field, the sidebar's, or
/// the search page on a phone.
fn search_on_slash() {
    let navigate = use_navigate();
    let on_key = window_event_listener(leptos::ev::keydown, move |event| {
        if event.key() != "/" || event.ctrl_key() || event.meta_key() || event.alt_key() {
            return;
        }
        let typing = document().active_element().is_some_and(|element| {
            matches!(element.tag_name().as_str(), "INPUT" | "TEXTAREA" | "SELECT")
                || element.has_attribute("contenteditable")
        });
        if typing {
            return;
        }
        event.prevent_default();
        let field = ["search-page-input", "sidebar-search-input"]
            .into_iter()
            .filter_map(|id| document().get_element_by_id(id))
            .filter_map(|element| element.dyn_into::<web_sys::HtmlElement>().ok())
            // the sidebar is hidden on a phone
            .find(|element| element.offset_parent().is_some());
        match field {
            Some(field) => {
                let _ = field.focus();
            }
            None => navigate("/search", NavigateOptions::default()),
        }
    });
    on_cleanup(move || on_key.remove());
}

/// Whether the page at `path` is the one `href` leads to, or one under it.
fn is_current(path: &str, href: &str) -> bool {
    if href == "/" {
        return path == "/";
    }
    path == href
        || path
            .strip_prefix(href)
            .is_some_and(|rest| rest.starts_with('/'))
}

/// `aria-current` for a link: `page` while its page is shown, or with `nested` also a page under
/// it.
fn current(href: &str, nested: bool) -> impl Fn() -> Option<&'static str> + use<> {
    let location = use_location();
    let href = href.to_owned();
    move || {
        let path = location.pathname.get();
        let shown = if nested {
            is_current(&path, &href)
        } else {
            path == href
        };
        shown.then_some("page")
    }
}

#[component]
fn Sidebar() -> impl IntoView {
    let i18n = use_i18n();
    let app = use_app();

    let items = move || {
        tree::tree(&app.category_list())
            .into_iter()
            .map(|node| {
                let href = category_url(&node.category);
                let name = category_name(&node.category);
                let indent = format!("--depth: {}", node.depth);
                let aria_current = current(&href, !node.category.is_inbox);
                let is_sub = node.depth > 0;
                view! {
                    <a
                        class="sidebar-item"
                        class:is-sub=is_sub
                        style=indent
                        href=href
                        aria-current=aria_current
                    >
                        {name}
                    </a>
                }
            })
            .collect_view()
    };

    // Quick wins is in the lists only while it's turned on (P12)
    let quick_wins = move || {
        app.user
            .with(|user| user.as_ref().is_some_and(|user| user.quick_wins))
    };

    view! {
        <nav class="sidebar" aria-label=move || t_string!(i18n, nav.label)>
            <a class="sidebar-mark" href="/">"eventually"</a>
            <QuickAdd
                category=Signal::stored(None)
                label=Signal::derive(move || t_string!(i18n, nav.quick_add).to_owned())
                syntax=false
            />
            <SidebarSearch />
            <TimerPanel />
            <section>
                <h2 class="sidebar-heading">{t!(i18n, nav.lists)}</h2>
                <a class="sidebar-item" href="/" aria-current=current("/", false)>
                    {t!(i18n, nav.next_up)}
                </a>
                <a class="sidebar-item" href="/whenever" aria-current=current("/whenever", false)>
                    {t!(i18n, nav.whenever)}
                </a>
                <Show when=quick_wins>
                    <a
                        class="sidebar-item"
                        href="/quick-wins"
                        aria-current=current("/quick-wins", false)
                    >
                        {t!(i18n, nav.quick_wins)}
                    </a>
                </Show>
                // only once a category is shared, or something is still waiting (P11)
                <Show when=move || { app.shares_any() || app.up_for_grabs_count() > 0 }>
                    <a
                        class="sidebar-item"
                        href="/up-for-grabs"
                        aria-current=current("/up-for-grabs", false)
                    >
                        {t!(i18n, nav.up_for_grabs)}
                        {move || {
                            let count = app.up_for_grabs_count();
                            (count > 0).then(|| view! {
                                <span class="sidebar-count" aria-hidden="true">{count}</span>
                                <span class="sr-only">", "{t!(i18n, nav.up_for_grabs_count, count)}</span>
                            })
                        }}
                    </a>
                </Show>
                <a
                    class="sidebar-item"
                    href="/notifications"
                    aria-current=current("/notifications", false)
                >
                    {t!(i18n, nav.notifications)}
                    {move || {
                        let count = app.unread.get();
                        (count > 0).then(|| view! {
                            <span class="sidebar-count" aria-hidden="true">{count}</span>
                            <span class="sr-only">", "{t!(i18n, nav.unread_count, count)}</span>
                        })
                    }}
                </a>
                <a class="sidebar-item" href="/history" aria-current=current("/history", false)>
                    {t!(i18n, nav.history)}
                </a>
                <a class="sidebar-item" href="/statistics" aria-current=current("/statistics", false)>
                    {t!(i18n, nav.statistics)}
                </a>
            </section>
            <section>
                <h2 class="sidebar-heading">{t!(i18n, nav.categories)}</h2>
                {items}
                <a
                    class="sidebar-item sidebar-manage"
                    href="/categories"
                    aria-current=current("/categories", false)
                >
                    {t!(i18n, nav.manage_categories)}
                </a>
            </section>
            <div class="sidebar-foot">
                <Show when=move || app.is_admin()>
                    <a class="sidebar-item" href="/admin" aria-current=current("/admin", true)>
                        {t!(i18n, nav.admin)}
                    </a>
                </Show>
                <a class="sidebar-item" href="/settings" aria-current=current("/settings", false)>
                    {t!(i18n, nav.settings)}
                </a>
            </div>
        </nav>
    }
}

/// The search field at the top of the sidebar (H3): typing in it goes to the search page and
/// keeps its words up to date there.
#[component]
fn SidebarSearch() -> impl IntoView {
    let i18n = use_i18n();
    let navigate = use_navigate();
    let location = use_location();
    let query = use_query_map();
    let on_search = move || location.pathname.get() == "/search";
    // on the search page it shows the words searched for, elsewhere what's typed
    let typed = RwSignal::new(String::new());
    let shown = move || {
        if on_search() {
            query.read().get("q").unwrap_or_default()
        } else {
            typed.get()
        }
    };
    let go = move |words: &str, replace: bool| {
        let words = js_sys::encode_uri_component(words);
        navigate(
            &format!("/search?q={words}"),
            NavigateOptions {
                replace,
                ..NavigateOptions::default()
            },
        );
    };
    let on_input = {
        let go = go.clone();
        move |event| {
            let words = event_target_value(&event);
            if on_search() {
                go(&words, true);
            } else {
                typed.set(words);
            }
        }
    };
    let on_submit = move |event: leptos::ev::SubmitEvent| {
        event.prevent_default();
        if !on_search() {
            go(&typed.get_untracked(), false);
            typed.set(String::new());
        }
    };
    view! {
        <form class="search-field" role="search" on:submit=on_submit>
            <label class="search-box">
                <Icon name=IconName::Search />
                <span class="sr-only">{t!(i18n, search.label)}</span>
                <input
                    id="sidebar-search-input"
                    type="search"
                    autocomplete="off"
                    placeholder=move || t_string!(i18n, nav.search_placeholder)
                    prop:value=shown
                    on:input=on_input
                />
                <kbd aria-hidden="true">"/"</kbd>
            </label>
        </form>
    }
}

#[component]
fn TopBar() -> impl IntoView {
    let i18n = use_i18n();
    let unread = use_app().unread;
    // the count is a small square on the bell, and in its name
    let bell_label = move || {
        let count = unread.get();
        if count > 0 {
            format!(
                "{}, {}",
                t_string!(i18n, nav.notifications),
                t_string!(i18n, nav.unread_count, count)
            )
        } else {
            t_string!(i18n, nav.notifications).to_owned()
        }
    };
    view! {
        <header class="topbar">
            <a class="topbar-mark" href="/">"eventually"</a>
            <span class="topbar-actions">
                <a
                    class="topbar-button"
                    href="/search"
                    aria-label=move || t_string!(i18n, nav.search)
                    aria-current=current("/search", false)
                >
                    <Icon name=IconName::Search />
                </a>
                <a
                    class=move || {
                        if unread.get() > 0 { "topbar-button has-unread" } else { "topbar-button" }
                    }
                    href="/notifications"
                    aria-label=bell_label
                    aria-current=current("/notifications", false)
                >
                    <Icon name=IconName::Bell />
                </a>
                <a
                    class="topbar-button"
                    href="/settings"
                    aria-label=move || t_string!(i18n, nav.settings)
                    aria-current=current("/settings", false)
                >
                    <Icon name=IconName::Settings />
                </a>
            </span>
        </header>
    }
}

#[component]
fn TabBar() -> impl IntoView {
    let i18n = use_i18n();
    let app = use_app();

    // a task added from a category's page goes into that category
    let add_href = move || match app.current_category.get() {
        Some(id) => format!("/add?category={id}"),
        None => "/add".to_owned(),
    };

    view! {
        <nav class="tabbar" aria-label=move || t_string!(i18n, nav.label)>
            <a class="tabbar-item" href="/" aria-current=current("/", false)>
                <Icon name=IconName::NextUp />
                {t!(i18n, nav.next_up)}
            </a>
            <a class="tabbar-item" href="/whenever" aria-current=current("/whenever", false)>
                <Icon name=IconName::Whenever />
                {t!(i18n, nav.whenever)}
            </a>
            <a
                class="tabbar-item is-add"
                href=add_href
                aria-current=current("/add", false)
            >
                <Icon name=IconName::Plus />
                {t!(i18n, nav.add)}
            </a>
            <a class="tabbar-item" href="/inbox" aria-current=current("/inbox", false)>
                <Icon name=IconName::Inbox />
                {t!(i18n, category.inbox)}
            </a>
            <a class="tabbar-item" href="/categories" aria-current=current("/categories", true)>
                <Icon name=IconName::Categories />
                {t!(i18n, nav.categories)}
            </a>
        </nav>
    }
}

#[cfg(test)]
mod tests {
    use super::is_current;

    #[test]
    fn current_page_matches_whole_segments() {
        assert!(is_current("/", "/"));
        assert!(!is_current("/categories", "/"));
        assert!(is_current("/categories/4", "/categories/4"));
        assert!(is_current("/categories/4/edit", "/categories/4"));
        assert!(!is_current("/categories/45", "/categories/4"));
    }
}
