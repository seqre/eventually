//! The notification feed, at `/notifications` (N1–N5): the user's digests, newest first, each
//! with what it told about, and the one offer to get them as browser notifications too. Digests
//! stay unread until "Mark all read". Styles: `style/components/notifications.css`.

use eventually_api::{
    Deadline, Digest, DigestSlot, MarkRead, Notice, NoticeTask, PacingStatus, PacingWarning,
};
use jiff::civil::Date;
use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos_i18n::I18nContext;

use crate::api::{self, ApiError};
use crate::components::{ErrorLine, Icon, IconName, Mark, PaceMark, PageHead, ServerError};
use crate::format;
use crate::i18n::{Locale, t, t_string, use_i18n};
use crate::push::{self, PushFailure, PushState};
use crate::state::{date_locale, use_app};
use crate::words;

/// How many digests a page of the feed has; a full page may have older ones after it.
const PAGE: usize = 20;

/// Where the feed stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Feed {
    Loading,
    Shown,
    Failed,
}

#[component]
pub(crate) fn NotificationsPage() -> impl IntoView {
    let i18n = use_i18n();
    let app = use_app();
    let digests = RwSignal::new(Vec::<Digest>::new());
    let loaded = RwSignal::new(Feed::Loading);
    let more = RwSignal::new(false);
    let error = RwSignal::new(None::<ApiError>);

    // the latest page, again whenever a digest comes in; older pages are fetched on request
    Effect::new(move || {
        app.track_notifications();
        spawn_local(async move {
            match api::notifications(None).await {
                Ok(feed) => {
                    more.set(feed.digests.len() >= PAGE);
                    digests.set(feed.digests);
                    app.unread.set(feed.unread);
                    loaded.set(Feed::Shown);
                    scroll_to_hash();
                }
                Err(_) => loaded.set(Feed::Failed),
            }
        });
    });
    let older = move |_| {
        let before = digests.with_untracked(|digests| digests.last().map(|digest| digest.id));
        spawn_local(async move {
            match api::notifications(before).await {
                Ok(feed) => {
                    error.set(None);
                    more.set(feed.digests.len() >= PAGE);
                    digests.update(|digests| digests.extend(feed.digests));
                }
                Err(failure) => error.set(Some(failure)),
            }
        });
    };
    let mark_read = move |_| {
        // up to the newest one shown, so a digest that came in meanwhile isn't marked unseen
        let Some(newest) = digests.with_untracked(|digests| digests.first().map(|d| d.id)) else {
            return;
        };
        spawn_local(async move {
            match api::mark_read(&MarkRead {
                up_to: Some(newest),
            })
            .await
            {
                Ok(count) => {
                    error.set(None);
                    app.unread.set(count.unread);
                    digests.update(|digests| {
                        for digest in digests.iter_mut().filter(|digest| digest.id <= newest) {
                            digest.read = true;
                        }
                    });
                }
                Err(failure) => error.set(Some(failure)),
            }
        });
    };

    let empty = Signal::derive(move || digests.with(Vec::is_empty));

    view! {
        <PageHead title=Signal::derive(move || t_string!(i18n, notifications.title).to_owned())>
            <Lede feed=loaded empty />
        </PageHead>
        <Show when=move || { app.unread.get() > 0 && loaded.get() == Feed::Shown }>
            <div class="page-head-controls">
                <button type="button" class="action" on:click=mark_read>
                    <Icon name=IconName::Check />
                    {t!(i18n, notifications.mark_read)}
                </button>
            </div>
        </Show>
        <ErrorLine error />
        <PushOffer />
        <Show when=move || { loaded.get() == Feed::Shown && empty.get() }>
            <p class="feed-empty">{t!(i18n, notifications.empty)}</p>
        </Show>
        <div class="feed">
            <For
                each=move || digests.get()
                key=|digest| (digest.id, digest.read)
                children=move |digest| view! { <DigestSection digest /> }
            />
            <Show when=move || more.get()>
                <p class="feed-more">
                    <button type="button" class="action" on:click=older>
                        {t!(i18n, notifications.older)}
                    </button>
                </p>
            </Show>
        </div>
    }
}

/// The line under the title: how many digests are unread.
#[component]
fn Lede(feed: RwSignal<Feed>, empty: Signal<bool>) -> impl IntoView {
    let i18n = use_i18n();
    let unread = use_app().unread;
    move || match feed.get() {
        Feed::Loading => None,
        Feed::Failed => Some(view! { <ServerError /> }.into_any()),
        Feed::Shown if empty.get() => Some(t!(i18n, notifications.none).into_any()),
        Feed::Shown => {
            let count = unread.get();
            Some(if count == 0 {
                t!(i18n, notifications.all_read).into_any()
            } else {
                t!(i18n, notifications.unread, <b> = <b />, count = move || count).into_any()
            })
        }
    }
}

/// Scrolls to the digest a notification opened the feed at (`#digest-12`), once it's there.
fn scroll_to_hash() {
    let Ok(hash) = window().location().hash() else {
        return;
    };
    let Some(id) = hash.strip_prefix('#').filter(|id| !id.is_empty()) else {
        return;
    };
    let id = id.to_owned();
    request_animation_frame(move || {
        if let Some(element) = document().get_element_by_id(&id) {
            element.scroll_into_view();
        }
    });
}

/// A digest: when it went out, and a row for each thing it told about.
#[component]
fn DigestSection(digest: Digest) -> impl IntoView {
    let i18n = use_i18n();
    let app = use_app();
    let locale = date_locale(i18n.get_locale_untracked());
    let time_zone = app.time_zone();
    let today = app.today();
    let day = format::date_in(digest.sent, &time_zone);
    let date = format::date(day, today, locale);
    let time = format::time(digest.sent, &time_zone, locale);
    let count = digest.notices.len();
    let name = match digest.slot {
        DigestSlot::Morning => t_string!(i18n, notifications.morning, date).to_owned(),
        DigestSlot::Evening => t_string!(i18n, notifications.evening, date).to_owned(),
    };
    let heading = format!("digest-{}-heading", digest.id);
    let unread = !digest.read;
    let rows = digest
        .notices
        .into_iter()
        .map(|notice| view! { <NoticeRow notice day /> })
        .collect_view();

    view! {
        <section
            class="digest"
            class:is-unread=unread
            id=format!("digest-{}", digest.id)
            aria-labelledby=heading.clone()
        >
            <h2 class="digest-head" id=heading.clone()>
                <span class="digest-name">
                    {name}
                    {unread.then(|| view! { <span class="sr-only">{t!(i18n, notifications.unread_mark)}</span> })}
                </span>
                <span class="digest-when">
                    {t!(i18n, notifications.when, time, count = move || count)}
                </span>
            </h2>
            <ul class="notices">{rows}</ul>
        </section>
    }
}

/// What a notice is about, in its first column: the status mark of a pacing nudge, or a word.
fn lead(i18n: I18nContext<Locale>, notice: &Notice) -> AnyView {
    let word = |class: &'static str, word: &'static str| {
        view! { <span class=class>{word}</span> }.into_any()
    };
    match notice {
        Notice::Pacing { warning, .. } => {
            let mark = match warning {
                PacingWarning::Overall { status, .. } if *status == PacingStatus::Over => {
                    Mark::Over
                }
                PacingWarning::Task { pacing, .. } if pacing.status == Some(PacingStatus::Over) => {
                    Mark::Over
                }
                PacingWarning::Stalled { .. } => Mark::Stalled,
                _ => Mark::Tight,
            };
            view! { <PaceMark mark /> }.into_any()
        }
        Notice::Overdue { .. } => word(
            "notice-kind is-overdue",
            t_string!(i18n, notifications.kind_overdue),
        ),
        Notice::DueSoon { .. } => word("notice-kind", t_string!(i18n, notifications.kind_due)),
        Notice::DeadlineMoved { .. } => {
            word("notice-kind", t_string!(i18n, notifications.kind_moved))
        }
        Notice::Assigned { .. } => {
            word("notice-kind", t_string!(i18n, notifications.kind_assigned))
        }
        Notice::NewTask { .. } => word("notice-kind", t_string!(i18n, notifications.kind_new)),
        Notice::Completed { .. } => {
            word("notice-kind", t_string!(i18n, notifications.kind_completed))
        }
    }
}

/// The task a notice is about, if it is about one.
fn task_of(notice: &Notice) -> Option<&NoticeTask> {
    match notice {
        Notice::DueSoon { task, .. }
        | Notice::Overdue { task, .. }
        | Notice::DeadlineMoved { task, .. }
        | Notice::Assigned { task, .. }
        | Notice::NewTask { task, .. }
        | Notice::Completed { task, .. } => Some(task),
        Notice::Pacing { task, .. } => task.as_ref(),
    }
}

/// One thing a digest told about, as a sentence, with the way to the task. `day` is the day the
/// digest went out, which "today" and "tomorrow" count from.
#[component]
fn NoticeRow(notice: Notice, day: Date) -> impl IntoView {
    let i18n = use_i18n();
    let locale = date_locale(i18n.get_locale_untracked());
    let lead = lead(i18n, &notice);
    let task = task_of(&notice).cloned();
    let date = move |date: Date| format::date(date, day, locale);
    let nobody = |task: &NoticeTask| {
        task.up_for_grabs
            .then(|| view! { " " {t!(i18n, notifications.nobody_has_it)} })
    };

    let text = match notice {
        Notice::Overdue { task, due } => {
            let (title, date) = (task.title, date(due));
            t!(i18n, notifications.overdue, <b> = <b />, title, date).into_any()
        }
        Notice::DueSoon { task, due } => {
            let claim = nobody(&task);
            let title = task.title;
            let when = match (due - day).get_days() {
                0 => t!(i18n, notifications.due_today, <b> = <b />, title).into_any(),
                1 => t!(i18n, notifications.due_tomorrow, <b> = <b />, title).into_any(),
                _ => {
                    let date = date(due);
                    t!(i18n, notifications.due_on, <b> = <b />, title, date).into_any()
                }
            };
            view! { {when}{claim} }.into_any()
        }
        Notice::Pacing { warning, .. } => match warning {
            PacingWarning::Overall { status, until } => {
                let date = date(until);
                if status == PacingStatus::Over {
                    t!(i18n, notifications.overall_over, <b> = <b />, date).into_any()
                } else {
                    t!(i18n, notifications.overall_tight, <b> = <b />, date).into_any()
                }
            }
            PacingWarning::Task { title, pacing, .. } => {
                let needed = words::per_day(i18n, pacing.needed_per_day);
                let free = pacing
                    .free_per_day
                    .map(|free| words::per_day(i18n, free))
                    .unwrap_or_default();
                let count = pacing.days_left;
                t!(
                    i18n,
                    pacing.attention_pace,
                    <b> = <b />,
                    title,
                    needed,
                    free,
                    count = move || count
                )
                .into_any()
            }
            PacingWarning::Stalled { title, pacing, .. } => {
                let left = words::rounded(i18n, pacing.remaining);
                let count = pacing.idle_days;
                t!(
                    i18n,
                    pacing.attention_stalled,
                    <b> = <b />,
                    title,
                    left,
                    count = move || count
                )
                .into_any()
            }
        },
        Notice::DeadlineMoved {
            task,
            was_due,
            deadline,
        } => {
            let title = task.title;
            let to = match deadline {
                Deadline::Soft { window, start } => words::soft(i18n, window, start, day),
                Deadline::Hard { date: due } => date(due),
            };
            let date = date(was_due);
            t!(i18n, notifications.moved, <b> = <b />, <i> = <i />, title, to, date).into_any()
        }
        Notice::Assigned { task, by } => {
            let title = task.title;
            match by {
                Some(by) => {
                    let name = by.display_name;
                    t!(i18n, notifications.assigned, <b> = <b />, name, title).into_any()
                }
                None => t!(i18n, notifications.assigned_nobody, <b> = <b />, title).into_any(),
            }
        }
        Notice::NewTask { task, by } => {
            let claim = nobody(&task);
            let title = task.title;
            let added = match by {
                Some(by) => {
                    let name = by.display_name;
                    t!(i18n, notifications.added, <b> = <b />, name, title).into_any()
                }
                None => t!(i18n, notifications.added_nobody, <b> = <b />, title).into_any(),
            };
            view! { {added}{claim} }.into_any()
        }
        Notice::Completed { task, by } => {
            let title = task.title;
            match by {
                Some(by) => {
                    let name = by.display_name;
                    t!(i18n, notifications.completed, <b> = <b />, name, title).into_any()
                }
                None => t!(i18n, notifications.completed_nobody, <b> = <b />, title).into_any(),
            }
        }
    };

    let category = task
        .as_ref()
        .map(|task| view! { <span class="notice-cat">{task.category.clone()}</span> });
    let action = match &task {
        Some(task) => view! {
            <a class="action" href=format!("/tasks/{}", task.id)>{t!(i18n, notifications.show_it)}</a>
        }
        .into_any(),
        None => view! { <a class="action" href="/">{t!(i18n, notifications.next_up)}</a> }.into_any(),
    };

    view! {
        <li class="notice">
            {lead}
            <span>{text}{category}</span>
            {action}
        </li>
    }
}

/// The browser storage key that remembers the offer was turned down.
const OFFER_KEY: &str = "eventually.push-offer";

fn offer_dismissed() -> bool {
    window()
        .local_storage()
        .ok()
        .flatten()
        .and_then(|storage| storage.get_item(OFFER_KEY).ok().flatten())
        .is_some()
}

/// Where the offer to turn on browser notifications stands.
#[derive(Debug, Clone, PartialEq)]
enum Offer {
    Hidden,
    Asking,
    On,
    Blocked,
    Failed,
    Refused(ApiError),
}

/// The one offer to get the digests as browser notifications too: while push is off and the
/// offer hasn't been turned down in this browser. Settings has the way to change it later.
#[component]
fn PushOffer() -> impl IntoView {
    let i18n = use_i18n();
    let offer = RwSignal::new(Offer::Hidden);
    if !offer_dismissed() {
        spawn_local(async move {
            if push::state().await == Ok(PushState::Off) {
                offer.set(Offer::Asking);
            }
        });
    }
    let turn_on = move |_| {
        spawn_local(async move {
            offer.set(match push::turn_on().await {
                Ok(()) => Offer::On,
                Err(PushFailure::Blocked) => Offer::Blocked,
                Err(PushFailure::Browser) => Offer::Failed,
                Err(PushFailure::Api(error)) => Offer::Refused(error),
            });
        });
    };
    let not_now = move |_| {
        if let Ok(Some(storage)) = window().local_storage() {
            // without storage it comes back next time, which is all that happens
            let _ = storage.set_item(OFFER_KEY, "dismissed");
        }
        offer.set(Offer::Hidden);
    };

    move || {
        let line = match offer.get() {
            Offer::Hidden => return None,
            Offer::Asking => view! {
                <p>{t!(i18n, notifications.offer)}</p>
                <p class="form-actions">
                    <button type="button" class="action" on:click=turn_on>
                        <Icon name=IconName::Bell />
                        {t!(i18n, push.turn_on)}
                    </button>
                    <button type="button" class="action is-quiet" on:click=not_now>
                        {t!(i18n, notifications.not_now)}
                    </button>
                </p>
            }
            .into_any(),
            Offer::On => view! {
                <p role="status">{t!(i18n, notifications.offer_on, <b> = <b />, <a> = <a href="/settings#notifications" />)}</p>
            }
            .into_any(),
            Offer::Blocked => view! { <p role="status">{t!(i18n, push.blocked_now, <b> = <b />)}</p> }.into_any(),
            Offer::Failed => view! { <p role="status">{t!(i18n, push.failed, <b> = <b />)}</p> }.into_any(),
            Offer::Refused(error) => view! { <ErrorLine error=Signal::stored(Some(error)) /> }.into_any(),
        };
        Some(view! { <div class="push-offer">{line}</div> })
    }
}
