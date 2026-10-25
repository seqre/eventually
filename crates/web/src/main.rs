//! The eventually web app.
//!
//! It is rendered in the browser and talks to the server only through the public API
//! (docs/STACK.md 3.1).
#![expect(
    unreachable_pub,
    reason = "Leptos' #[component] makes the generated props structs pub"
)]

mod api;
mod components;
mod pages;

use leptos::prelude::*;
use leptos_router::components::{Route, Router, Routes};
use leptos_router::path;

use crate::pages::{HelloPage, NotFoundPage};

fn main() {
    console_error_panic_hook::set_once();
    mount_to_body(App);
}

#[component]
fn App() -> impl IntoView {
    view! {
        <Router>
            <div class="app">
                <header class="app-bar">
                    <a class="app-mark" href="/">"eventually"</a>
                </header>
                <main class="app-main">
                    <Routes fallback=NotFoundPage>
                        <Route path=path!("/") view=HelloPage />
                    </Routes>
                </main>
            </div>
        </Router>
    }
}
