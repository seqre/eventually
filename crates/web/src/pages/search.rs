//! Search (H3), at `/search?q=`: the tasks whose titles have the words typed, in every category
//! the user can see, closed ones included, found as they're typed. Styles:
//! `style/components/search.css`.

use eventually_api::{SearchQuery, Task, TaskState, TaskStateFilter};
use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos_router::NavigateOptions;
use leptos_router::hooks::{use_navigate, use_query_map};

use crate::api::{self, ApiError};
use crate::components::{ErrorLine, Icon, IconName, PageHead, ServerError};
use crate::format;
use crate::i18n::{t, t_string, use_i18n};
use crate::state::{category_name, date_locale, use_app};
use crate::tree;
use crate::words::DeadlineText;

/// What's searched for, kept in the page's query.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Search {
    words: String,
    state: TaskStateFilter,
    category: Option<i64>,
}

impl Search {
    fn href(&self) -> String {
        let mut query = vec![format!("q={}", js_sys::encode_uri_component(&self.words))];
        let state = match self.state {
            TaskStateFilter::All => None,
            TaskStateFilter::Open => Some("open"),
            TaskStateFilter::Upcoming => Some("upcoming"),
            TaskStateFilter::Closed => Some("closed"),
        };
        if let Some(state) = state {
            query.push(format!("state={state}"));
        }
        if let Some(category) = self.category {
            query.push(format!("category={category}"));
        }
        format!("/search?{}", query.join("&"))
    }

    fn query(&self, offset: u32) -> SearchQuery {
        SearchQuery {
            q: self.words.clone(),
            category: self.category,
            state: Some(self.state),
            limit: None,
            offset: (offset > 0).then_some(offset),
        }
    }
}

/// Where a search stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Found {
    Nothing,
    Loading,
    Shown,
    Failed,
}

#[component]
pub(crate) fn SearchPage() -> impl IntoView {
    let i18n = use_i18n();
    let query = use_query_map();
    let navigate = use_navigate();
    let search = Memo::new(move |_| {
        let query = query.read();
        Search {
            words: query.get("q").unwrap_or_default(),
            state: match query.get("state").as_deref() {
                Some("open") => TaskStateFilter::Open,
                Some("upcoming") => TaskStateFilter::Upcoming,
                Some("closed") => TaskStateFilter::Closed,
                _ => TaskStateFilter::All,
            },
            category: query.get("category").and_then(|id| id.parse().ok()),
        }
    });
    let go = Callback::new(move |next: Search| {
        navigate(
            &next.href(),
            NavigateOptions {
                replace: true,
                scroll: false,
                ..NavigateOptions::default()
            },
        );
    });

    let tasks = RwSignal::new(Vec::<Task>::new());
    let more = RwSignal::new(false);
    let found = RwSignal::new(Found::Nothing);
    let error = RwSignal::new(None::<ApiError>);
    // what's typed next wins over an answer to what was typed before it
    let asked = StoredValue::new(0_u64);
    Effect::new(move || {
        let search = search.get();
        asked.update_value(|asked| *asked += 1);
        let this = asked.get_value();
        if search.words.trim().is_empty() {
            tasks.set(Vec::new());
            found.set(Found::Nothing);
            return;
        }
        found.set(Found::Loading);
        spawn_local(async move {
            let results = api::search(&search.query(0)).await;
            if asked.get_value() != this {
                return;
            }
            match results {
                Ok(results) => {
                    more.set(results.more);
                    tasks.set(results.tasks);
                    found.set(Found::Shown);
                }
                Err(_) => found.set(Found::Failed),
            }
        });
    });
    let next_page = move |_| {
        let search = search.get_untracked();
        let offset = u32::try_from(tasks.with_untracked(Vec::len)).unwrap_or(u32::MAX);
        let this = asked.get_value();
        spawn_local(async move {
            let results = api::search(&search.query(offset)).await;
            if asked.get_value() != this {
                return;
            }
            match results {
                Ok(results) => {
                    error.set(None);
                    more.set(results.more);
                    tasks.update(|tasks| tasks.extend(results.tasks));
                }
                Err(failure) => error.set(Some(failure)),
            }
        });
    };

    view! {
        <div class="search-page">
            <PageHead title=Signal::derive(move || t_string!(i18n, search.title).to_owned())>
                {move || {
                    (found.get() == Found::Failed).then(|| view! { <ServerError /> })
                }}
            </PageHead>
            <SearchBox search go />
            <StateFilter search go />
            <Results search tasks more found />
            <ErrorLine error />
            <Show when=move || more.get() && found.get() == Found::Shown>
                <p class="search-more">
                    <button type="button" class="action" on:click=next_page>
                        {t!(i18n, search.more)}
                    </button>
                </p>
            </Show>
        </div>
    }
}

/// The field the words are typed in; each keystroke searches again.
#[component]
fn SearchBox(search: Memo<Search>, go: Callback<Search>) -> impl IntoView {
    let i18n = use_i18n();
    view! {
    <form role="search" on:submit=|event| event.prevent_default()>
        <label class="search-box">
            <Icon name=IconName::Search />
            <span class="sr-only">{t!(i18n, search.label)}</span>
            <input
                id="search-page-input"
                type="search"
                autocomplete="off"
                autofocus
                placeholder=move || t_string!(i18n, search.placeholder)
                prop:value=move || search.get().words
                on:input=move |event| {
                    let words = event_target_value(&event);
                    go.run(Search { words, ..search.get_untracked() });
                }
            />
        </label>
    </form>
    }
}

/// All, open, not started yet or closed, and in which category.
#[component]
fn StateFilter(search: Memo<Search>, go: Callback<Search>) -> impl IntoView {
    let i18n = use_i18n();
    let app = use_app();
    let states = [
        TaskStateFilter::All,
        TaskStateFilter::Open,
        TaskStateFilter::Upcoming,
        TaskStateFilter::Closed,
    ]
    .into_iter()
    .map(|state| {
        let label = match state {
            TaskStateFilter::All => t!(i18n, search.all).into_any(),
            TaskStateFilter::Open => t!(i18n, search.open).into_any(),
            TaskStateFilter::Upcoming => t!(i18n, search.upcoming).into_any(),
            TaskStateFilter::Closed => t!(i18n, search.closed).into_any(),
        };
        view! {
            <button
                type="button"
                class="filters-button"
                aria-pressed=move || (search.get().state == state).to_string()
                on:click=move |_| go.run(Search { state, ..search.get_untracked() })
            >
                {label}
            </button>
        }
    })
    .collect_view();
    let options = move || {
        tree::tree(&app.category_list())
            .into_iter()
            .map(|node| {
                let id = node.category.id;
                let indent = "\u{2003}".repeat(node.depth);
                let name = category_name(&node.category);
                view! {
                    <option value=id.to_string() selected=move || search.get().category == Some(id)>
                        {indent}{t!(i18n, search.in_category, name)}
                    </option>
                }
            })
            .collect_view()
    };
    view! {
        <div class="filters" role="group" aria-label=move || t_string!(i18n, search.which)>
            {states}
            <label>
                <span class="sr-only">{t!(i18n, search.category_label)}</span>
                <select
                    class="filters-select"
                    class:is-set=move || search.get().category.is_some()
                    on:change=move |event| {
                        let category = event_target_value(&event).parse().ok();
                        go.run(Search { category, ..search.get_untracked() });
                    }
                >
                    <option value="" selected=move || search.get().category.is_none()>
                        {t!(i18n, search.everywhere)}
                    </option>
                    {options}
                </select>
            </label>
        </div>
    }
}

/// What was found, or a line saying how searching works or that nothing was.
#[component]
fn Results(
    search: Memo<Search>,
    tasks: RwSignal<Vec<Task>>,
    more: RwSignal<bool>,
    found: RwSignal<Found>,
) -> impl IntoView {
    let i18n = use_i18n();
    move || match found.get() {
        Found::Nothing => {
            Some(view! { <p class="search-empty">{t!(i18n, search.start)}</p> }.into_any())
        }
        Found::Loading | Found::Failed => None,
        Found::Shown if tasks.with(Vec::is_empty) => {
            let words = search.get().words;
            Some(
                view! { <p class="search-empty">{t!(i18n, search.nothing, <b> = <b />, words)}</p> }
                    .into_any(),
            )
        }
        Found::Shown => {
            let words = search.get().words;
            let count = tasks.with(Vec::len);
            let line = if more.get() {
                t!(i18n, search.first, <b> = <b />, words, count = move || count).into_any()
            } else {
                t!(i18n, search.count, <b> = <b />, words, count = move || count).into_any()
            };
            let typed = search.get().words;
            let rows = tasks
                .get()
                .into_iter()
                .map(|task| view! { <ResultRow task typed=typed.clone() /> })
                .collect_view();
            Some(
                view! {
                    <p class="search-count" role="status">{line}</p>
                    <ul class="search-results">{rows}</ul>
                }
                .into_any(),
            )
        }
    }
}

/// A task found: its title, the words found in it in bold, its category, and where it stands.
#[component]
fn ResultRow(task: Task, typed: String) -> impl IntoView {
    let i18n = use_i18n();
    let app = use_app();
    let locale = date_locale(i18n.get_locale_untracked());
    let today = app.today();
    let zone = app.time_zone();
    let closed_on = task
        .closed
        .map(|closed| format::date(format::date_in(closed, &zone), today, locale))
        .unwrap_or_default();
    let when = match task.state {
        TaskState::Completed => t!(i18n, search.completed, date = closed_on).into_any(),
        TaskState::Rejected => t!(i18n, search.rejected, date = closed_on).into_any(),
        TaskState::Skipped => t!(i18n, search.skipped, date = closed_on).into_any(),
        TaskState::Open => match (task.start_date, task.deadline) {
            (Some(start), _) if start > today => {
                let date = format::date(start, today, locale);
                t!(i18n, search.starts, date).into_any()
            }
            (_, Some(deadline)) => view! {
                {t!(i18n, search.due)}" "<DeadlineText deadline today />
            }
            .into_any(),
            _ => ().into_any(),
        },
    };
    let category = app
        .category(task.category_id)
        .map(|category| category_name(&category))
        .unwrap_or_default();
    let title = marks(&task.title, &typed)
        .into_iter()
        .map(|(text, found)| {
            if found {
                view! { <b>{text}</b> }.into_any()
            } else {
                text.into_any()
            }
        })
        .collect_view();
    let closed = task.state != TaskState::Open;
    view! {
        <li
            class="search-row"
            class:is-closed=closed
            class:is-rejected=task.state == TaskState::Rejected
        >
            <a class="search-title" href=format!("/tasks/{}", task.id)>{title}</a>
            <span class="search-when">{when}</span>
            <span class="search-meta">{category}</span>
        </li>
    }
}

/// The title cut into runs, each marked when it's the start of a word that begins with one of
/// the words typed, case aside.
fn marks(title: &str, typed: &str) -> Vec<(String, bool)> {
    let words: Vec<String> = typed
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_lowercase)
        .collect();
    let mut runs: Vec<(String, bool)> = Vec::new();
    let mut push = |text: &str, found: bool| match runs.last_mut() {
        Some((last, was)) if *was == found => last.push_str(text),
        _ => runs.push((text.to_owned(), found)),
    };
    let mut rest = title;
    while !rest.is_empty() {
        // a word of the title, and what comes before the next one
        let start = rest.find(char::is_alphanumeric).unwrap_or(rest.len());
        push(&rest[..start], false);
        rest = &rest[start..];
        let end = rest
            .find(|c: char| !c.is_alphanumeric())
            .unwrap_or(rest.len());
        let word = &rest[..end];
        let lower = word.to_lowercase();
        let found = words
            .iter()
            .filter(|typed| lower.starts_with(typed.as_str()))
            .map(|typed| typed.chars().count())
            .max();
        match found {
            Some(chars) => {
                let split = word
                    .char_indices()
                    .nth(chars)
                    .map_or(word.len(), |(index, _)| index);
                push(&word[..split], true);
                push(&word[split..], false);
            }
            None => push(word, false),
        }
        rest = &rest[end..];
    }
    runs.retain(|(text, _)| !text.is_empty());
    runs
}

#[cfg(test)]
mod tests {
    use super::marks;

    fn shown(title: &str, typed: &str) -> String {
        marks(title, typed)
            .into_iter()
            .map(|(text, found)| if found { format!("[{text}]") } else { text })
            .collect()
    }

    #[test]
    fn the_start_of_each_word_typed_is_marked() {
        assert_eq!(shown("Book the dentist", "dent"), "Book the [dent]ist");
        assert_eq!(
            shown("Book the dentist", "BOOK den"),
            "[Book] the [den]tist"
        );
        assert_eq!(shown("Paint the fence!", "the"), "Paint [the] fence!");
        assert_eq!(shown("Book the dentist", ""), "Book the dentist");
        assert_eq!(shown("Ząbki: Łódź", "łó"), "Ząbki: [Łó]dź");
    }
}
