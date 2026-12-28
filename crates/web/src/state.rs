//! State shared by the pages of the logged-in app.

use eventually_api::{Category, Person, RankedListQuery, Task, User};
use jiff::Timestamp;
use jiff::civil::Date;
use leptos::prelude::*;
use leptos::task::spawn_local;

use crate::api::{self, ApiResult, RankedList};
use crate::components::closed_line::Notices;
use crate::family::Family;
use crate::format;
use crate::i18n::{Locale, td_string, use_i18n};
use crate::timer::{self, Kept};

/// The logged-in user and their categories, provided by the shell to every page.
#[derive(Clone, Copy)]
pub(crate) struct AppState {
    /// `None` until `GET /me` answers.
    pub(crate) user: RwSignal<Option<User>>,
    /// Every category of the user; refetched by [`Self::categories_changed`].
    pub(crate) categories: LocalResource<ApiResult<Vec<Category>>>,
    /// The user and everyone they share a category with, for showing who tasks are assigned to
    /// (S6); refetched with the categories, since sharing changes them.
    pub(crate) people: LocalResource<ApiResult<Vec<Person>>>,
    /// Up for grabs, for its count in the sidebar (P11); refetched with every task list.
    pub(crate) up_for_grabs: LocalResource<ApiResult<Vec<Task>>>,
    categories_version: RwSignal<u64>,
    tasks_version: RwSignal<u64>,
    /// The category the current page shows, where the tab bar's Add puts a new task.
    pub(crate) current_category: RwSignal<Option<i64>>,
    /// How many digests are unread, for the count in the navigation; refetched by
    /// [`Self::notifications_changed`].
    pub(crate) unread: RwSignal<u32>,
    notifications_version: RwSignal<u64>,
    /// A webhook's secret just made, with the webhook's ID, shown once on its page (A3).
    pub(crate) webhook_secret: RwSignal<Option<(i64, String)>>,
    /// The notices after closing a task, while they show: its line (K8) and whether to close the
    /// task it was the last open sub-task of (K10).
    pub(crate) closed: RwSignal<Notices>,
    /// The user's timer (T5), as the server last said; refetched by [`Self::refresh_timer`].
    pub(crate) timer: RwSignal<Option<Kept>>,
    /// The browser's clock in milliseconds, a second at a time, for the timer to count on.
    pub(crate) now_ms: RwSignal<f64>,
}

impl AppState {
    pub(crate) fn new() -> Self {
        let categories_version = RwSignal::new(0);
        let tasks_version = RwSignal::new(0);
        Self {
            user: RwSignal::new(None),
            categories: LocalResource::new(move || {
                categories_version.track();
                api::categories()
            }),
            people: LocalResource::new(move || {
                categories_version.track();
                api::people()
            }),
            up_for_grabs: LocalResource::new(move || {
                categories_version.track();
                tasks_version.track();
                async move {
                    api::ranked_list(RankedList::UpForGrabs, &RankedListQuery::default()).await
                }
            }),
            categories_version,
            tasks_version,
            current_category: RwSignal::new(None),
            unread: RwSignal::new(0),
            notifications_version: RwSignal::new(0),
            webhook_secret: RwSignal::new(None),
            closed: RwSignal::new(Notices::default()),
            timer: RwSignal::new(None),
            now_ms: RwSignal::new(timer::now_ms()),
        }
    }

    /// Keeps what the server said of the user's timer.
    pub(crate) fn set_timer(&self, timer: Option<eventually_api::Timer>) {
        self.timer.set(timer.map(Kept::new));
    }

    /// Asks the server for the user's timer again, as after a change to tasks, which can pause
    /// it or end it, or when the app comes back into view after it was used elsewhere.
    pub(crate) fn refresh_timer(&self) {
        let app = *self;
        spawn_local(async move {
            if let Ok(timer) = api::timer().await {
                app.set_timer(timer);
            }
        });
    }

    /// The user's timer while it is on the task with this ID.
    pub(crate) fn timer_on(&self, task_id: i64) -> Option<Kept> {
        self.timer.with(|timer| {
            timer
                .as_ref()
                .filter(|kept| kept.timer.task_id == task_id)
                .cloned()
        })
    }

    /// The seconds the user's timer has measured, as the clock ticks.
    pub(crate) fn timer_elapsed(&self) -> i64 {
        let now = self.now_ms.get();
        self.timer
            .with(|timer| timer.as_ref().map_or(0, |kept| kept.elapsed(now)))
    }

    /// Reloads the notification feed and the unread count, as after a digest was pushed.
    pub(crate) fn notifications_changed(&self) {
        self.notifications_version.update(|version| *version += 1);
        let unread = self.unread;
        spawn_local(async move {
            if let Ok(feed) = api::notifications(None).await {
                unread.set(feed.unread);
            }
        });
    }

    /// Subscribes to [`Self::notifications_changed`].
    pub(crate) fn track_notifications(&self) {
        self.notifications_version.track();
    }

    /// Reloads the categories after one was created, changed or deleted.
    pub(crate) fn categories_changed(&self) {
        self.categories_version.update(|version| *version += 1);
    }

    /// Reloads every task list after a task was created, changed or deleted, and the timer,
    /// which closing or deleting its task pauses or ends.
    pub(crate) fn tasks_changed(&self) {
        self.tasks_version.update(|version| *version += 1);
        self.refresh_timer();
    }

    /// Subscribes to [`Self::tasks_changed`].
    pub(crate) fn track_tasks(&self) {
        self.tasks_version.track();
    }

    /// The categories, or none while they load.
    pub(crate) fn category_list(&self) -> Vec<Category> {
        self.categories
            .get()
            .and_then(Result::ok)
            .unwrap_or_default()
    }

    pub(crate) fn category(&self, id: i64) -> Option<Category> {
        self.category_list().into_iter().find(|c| c.id == id)
    }

    /// Whether any of the user's categories is shared, so assignees and Up for grabs matter.
    pub(crate) fn shares_any(&self) -> bool {
        self.category_list().iter().any(|category| category.shared)
    }

    /// The name others see for the user with this ID, if they share a category with the user.
    pub(crate) fn person_name(&self, id: i64) -> Option<String> {
        self.people
            .get()
            .and_then(Result::ok)?
            .into_iter()
            .find(|person| person.id == id)
            .map(|person| person.display_name)
    }

    /// The ID of the logged-in user, once loaded.
    pub(crate) fn user_id(&self) -> Option<i64> {
        self.user.with(|user| user.as_ref().map(|user| user.id))
    }

    /// Whether the logged-in user is an admin of the server (S2).
    pub(crate) fn is_admin(&self) -> bool {
        self.user
            .with(|user| user.as_ref().is_some_and(|user| user.is_admin))
    }

    /// How many tasks are up for grabs, once loaded.
    pub(crate) fn up_for_grabs_count(&self) -> usize {
        self.up_for_grabs
            .get()
            .and_then(Result::ok)
            .map_or(0, |tasks| Family::of(tasks).roots.len())
    }

    pub(crate) fn inbox_id(&self) -> Option<i64> {
        self.category_list()
            .into_iter()
            .find(|c| c.is_inbox)
            .map(|c| c.id)
    }

    /// The user's time zone, `UTC` until the user is loaded.
    pub(crate) fn time_zone(&self) -> String {
        self.user
            .with(|user| user.as_ref().map(|user| user.time_zone.clone()))
            .unwrap_or_else(|| "UTC".to_owned())
    }

    /// The hour the user's day ends at, 0 for midnight (S8).
    pub(crate) fn day_end(&self) -> u8 {
        self.user
            .with(|user| user.as_ref().map(|user| user.day_end))
            .unwrap_or(0)
    }

    /// Today for the user: in their time zone, until their day ends.
    pub(crate) fn today(&self) -> Date {
        format::today(&self.time_zone(), self.day_end())
    }

    /// The day `at` counts for: its date in the user's time zone, or the day before until their
    /// day ends.
    pub(crate) fn date_of(&self, at: Timestamp) -> Date {
        format::date_in(at, &self.time_zone(), self.day_end())
    }
}

pub(crate) fn use_app() -> AppState {
    expect_context()
}

/// The name a category is shown with: the Inbox under its name in the current language.
pub(crate) fn category_name(category: &Category) -> String {
    if category.is_inbox {
        let i18n = use_i18n();
        td_string!(i18n.get_locale(), category.inbox).to_owned()
    } else {
        category.name.clone()
    }
}

/// The locale dates are formatted in, such as `en-GB`.
pub(crate) fn date_locale(locale: Locale) -> &'static str {
    td_string!(locale, date_locale)
}

/// The URL of a category's list: the Inbox lives at `/inbox`.
pub(crate) fn category_url(category: &Category) -> String {
    if category.is_inbox {
        "/inbox".to_owned()
    } else {
        format!("/categories/{}", category.id)
    }
}
