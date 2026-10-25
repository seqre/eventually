use leptos::prelude::*;

use crate::api;
use crate::components::PageHead;

/// A placeholder page that proves the stack end to end: it reads today's date from the API.
#[component]
pub(crate) fn HelloPage() -> impl IntoView {
    let hello = LocalResource::new(api::hello);

    view! {
        <PageHead title="Hello">
            {move || match hello.get() {
                None => view! { "Asking the server what day it is…" }.into_any(),
                Some(Ok(hello)) => {
                    let date = hello.today.strftime("%A %-d %B").to_string();
                    view! {
                        <span data-testid="hello-date">{date}"."</span>
                        " "
                        <b>"Nothing to do yet."</b>
                        " Enjoy it while it lasts."
                    }
                        .into_any()
                }
                Some(Err(_)) => {
                    view! { <b>"The server didn’t answer."</b>" Try again in a moment." }
                        .into_any()
                }
            }}
        </PageHead>
    }
}
