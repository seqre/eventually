use leptos::prelude::*;

/// The icons: 18px stroked lines in the current text colour (DESIGN.md, Icons).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum IconName {
    Plus,
    Check,
    Reject,
    Inbox,
    Categories,
    Settings,
    Clock,
    Grip,
    NextUp,
    Whenever,
    /// Points down while what it folds is open.
    Chevron,
    /// Points up: a column sorted from the least.
    SortUp,
    /// Two arrows chasing each other: a task that comes back.
    Repeat,
    /// Play to a bar: on to the next one without doing this one.
    Skip,
    /// A bell: notifications.
    Bell,
    /// A magnifying glass: search.
    Search,
    /// Lines of a paragraph: a task's description.
    Text,
    /// A triangle pointing on: start or resume the timer.
    Play,
    /// Two bars: pause the timer.
    Pause,
    /// A square: stop the timer.
    Stop,
}

/// An inline SVG icon, hidden from screen readers: the text next to it names the action.
#[component]
pub(crate) fn Icon(name: IconName) -> impl IntoView {
    let paths = match name {
        IconName::Plus => view! { <path d="M12 5v14M5 12h14" /> }.into_any(),
        IconName::Search => view! {
            <circle cx="10.5" cy="10.5" r="6" />
            <path d="m15 15 5 5" />
        }
        .into_any(),
        IconName::Chevron => view! { <path d="M6.5 9.5 12 15l5.5-5.5" /> }.into_any(),
        IconName::SortUp => view! { <path d="M12 19V5M6 11l6-6 6 6" /> }.into_any(),
        IconName::Check => view! { <path d="M5 12.5 10 17l9-10" /> }.into_any(),
        IconName::Reject => view! { <path d="M6.5 6.5l11 11M17.5 6.5l-11 11" /> }.into_any(),
        IconName::Inbox => view! {
            <path d="M4 13.5 6.5 5h11l2.5 8.5V19H4z" />
            <path d="M4 13.5h4.5l1 2h5l1-2H20" />
        }
        .into_any(),
        IconName::Categories => view! {
            <path d="M3.5 7.5V18a1 1 0 0 0 1 1h15a1 1 0 0 0 1-1V9a1 1 0 0 0-1-1h-8l-2-2.5h-5a1 1 0 0 0-1 1z" />
        }
        .into_any(),
        IconName::Clock => view! {
            <circle cx="12" cy="12" r="8.25" />
            <path d="M12 7.5V12l3 2" />
        }
        .into_any(),
        // two columns of three dots: something to pick up
        IconName::Grip => view! {
            <circle cx="9" cy="6" r="1.1" />
            <circle cx="15" cy="6" r="1.1" />
            <circle cx="9" cy="12" r="1.1" />
            <circle cx="15" cy="12" r="1.1" />
            <circle cx="9" cy="18" r="1.1" />
            <circle cx="15" cy="18" r="1.1" />
        }
        .into_any(),
        // up to the top of the list
        IconName::NextUp => view! { <path d="M5 4.5h14M12 20V9M7.5 13.5 12 9l4.5 4.5" /> }.into_any(),
        // lines loosely stacked: one day, any order
        IconName::Whenever => view! { <path d="M4 7h9M8 12h12M4 17h7" /> }.into_any(),
        IconName::Repeat => view! {
            <path d="M16.5 3.5 19.5 6.5 16.5 9.5" />
            <path d="M4.5 12v-1.5a4 4 0 0 1 4-4h11" />
            <path d="M7.5 20.5 4.5 17.5 7.5 14.5" />
            <path d="M19.5 12v1.5a4 4 0 0 1-4 4h-11" />
        }
        .into_any(),
        IconName::Text => view! { <path d="M5 6h14M5 10h14M5 14h14M5 18h8" /> }.into_any(),
        IconName::Skip => view! { <path d="M5.5 6.5 13 12l-7.5 5.5zM17.5 6v12" /> }.into_any(),
        IconName::Play => view! { <path d="M8 5.5v13l10-6.5z" /> }.into_any(),
        IconName::Pause => view! { <path d="M9 6v12M15 6v12" /> }.into_any(),
        IconName::Stop => view! { <rect x="6.5" y="6.5" width="11" height="11" /> }.into_any(),
        IconName::Bell => view! {
            <path d="M6 16.5V11a6 6 0 0 1 12 0v5.5l1.5 2h-15z" />
            <path d="M10 20.5a2 2 0 0 0 4 0" />
        }
        .into_any(),
        IconName::Settings => view! {
            <circle cx="12" cy="8" r="3.75" />
            <path d="M4.5 20c.9-3.9 3.9-6 7.5-6s6.6 2.1 7.5 6" />
        }
        .into_any(),
    };
    view! {
        <svg class="icon" viewBox="0 0 24 24" aria-hidden="true" focusable="false">
            {paths}
        </svg>
    }
}
