//! The history of changes (H2): who did what and when, a sentence for each change with the
//! fields it changed underneath, a day at a time. Styles: `style/components/history.css`.

use eventually_api::{Deadline, FieldChange, HistoryEntry, Recurrence, TaskState};
use jiff::Timestamp;
use jiff::civil::Date;
use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos_i18n::I18nContext;
use serde_json::Value;

use crate::api::{self, ApiError};
use crate::components::{ErrorLine, ServerError};
use crate::format;
use crate::i18n::{Locale, t, t_string, use_i18n};
use crate::state::{AppState, category_name, date_locale, use_app};
use crate::words::{self, DeadlineText};

/// Where a history is shown, which decides what each change says about itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Place {
    /// Across categories: each change names the category it happened in.
    Feed,
    /// A category's page, which names it already.
    Category,
    /// A task's page: no day headings, and the task's title isn't a link to where it is.
    Task,
}

/// Where a history stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Loaded {
    Loading,
    Shown,
    Failed,
}

/// A history, newest first, a page at a time, read again whenever `source` changes.
#[component]
pub(crate) fn History(#[prop(into)] source: Signal<api::History>, place: Place) -> impl IntoView {
    let i18n = use_i18n();
    let entries = RwSignal::new(Vec::<HistoryEntry>::new());
    let next = RwSignal::new(None::<i64>);
    let loaded = RwSignal::new(Loaded::Loading);
    let error = RwSignal::new(None::<ApiError>);
    // a later source wins over an answer to an earlier one that comes in after it
    let asked = StoredValue::new(0_u64);

    Effect::new(move || {
        let source = source.get();
        asked.update_value(|asked| *asked += 1);
        let this = asked.get_value();
        spawn_local(async move {
            let page = api::history(&source, None).await;
            if asked.get_value() != this {
                return;
            }
            match page {
                Ok(page) => {
                    next.set(page.next_before);
                    entries.set(page.entries);
                    loaded.set(Loaded::Shown);
                }
                Err(_) => loaded.set(Loaded::Failed),
            }
        });
    });
    let older = move |_| {
        let source = source.get_untracked();
        let before = next.get_untracked();
        let this = asked.get_value();
        spawn_local(async move {
            let page = api::history(&source, before).await;
            if asked.get_value() != this {
                return;
            }
            match page {
                Ok(page) => {
                    error.set(None);
                    next.set(page.next_before);
                    entries.update(|entries| entries.extend(page.entries));
                }
                Err(failure) => error.set(Some(failure)),
            }
        });
    };

    let list = move || {
        let entries = entries.get();
        if place == Place::Task {
            let rows = entries
                .into_iter()
                .map(|entry| view! { <EntryRow entry place /> })
                .collect_view();
            view! { <ul class="history-entries">{rows}</ul> }.into_any()
        } else {
            days(entries)
                .into_iter()
                .map(|(day, entries)| view! { <Day day entries place /> })
                .collect_view()
                .into_any()
        }
    };

    view! {
        <div class="history">
            {move || match loaded.get() {
                Loaded::Loading => None,
                Loaded::Failed => Some(view! { <p class="history-empty"><ServerError /></p> }.into_any()),
                Loaded::Shown if entries.with(Vec::is_empty) => {
                    Some(view! { <p class="history-empty">{t!(i18n, history.empty)}</p> }.into_any())
                }
                Loaded::Shown => Some(list().into_any()),
            }}
            <ErrorLine error />
            <Show when=move || next.get().is_some()>
                <p class="history-more">
                    <button type="button" class="action" on:click=older>
                        {t!(i18n, history.older)}
                    </button>
                </p>
            </Show>
        </div>
    }
}

/// The changes grouped by the day they were made on, in the user's time zone.
fn days(entries: Vec<HistoryEntry>) -> Vec<(Date, Vec<HistoryEntry>)> {
    let time_zone = use_app().time_zone();
    let mut days: Vec<(Date, Vec<HistoryEntry>)> = Vec::new();
    for entry in entries {
        let day = format::date_in(entry.at, &time_zone);
        match days.last_mut() {
            Some((last, entries)) if *last == day => entries.push(entry),
            _ => days.push((day, vec![entry])),
        }
    }
    days
}

/// A day's changes, under a heading that names the day.
#[component]
fn Day(day: Date, entries: Vec<HistoryEntry>, place: Place) -> impl IntoView {
    let i18n = use_i18n();
    let locale = date_locale(i18n.get_locale_untracked());
    let today = use_app().today();
    let date = format::date(day, today, locale);
    let name = match (today - day).get_days() {
        0 => t_string!(i18n, history.today, date).to_string(),
        1 => t_string!(i18n, history.yesterday, date).to_string(),
        _ => date,
    };
    let rows = entries
        .into_iter()
        .map(|entry| view! { <EntryRow entry place /> })
        .collect_view();
    let label = name.clone();
    view! {
        <section class="history-day" aria-label=label>
            <h2 class="history-day-head">{name}</h2>
            <ul class="history-entries">{rows}</ul>
        </section>
    }
}

/// One change: when, the sentence, where in a feed, and the fields it changed.
#[component]
fn EntryRow(entry: HistoryEntry, place: Place) -> impl IntoView {
    let i18n = use_i18n();
    let app = use_app();
    let locale = date_locale(i18n.get_locale_untracked());
    let time_zone = app.time_zone();
    let today = app.today();
    let time = format::time(entry.at, &time_zone, locale);
    // on a task's page the rows aren't grouped by day, so each says its day
    let when = if place == Place::Task {
        let day = format::date(format::date_in(entry.at, &time_zone), today, locale);
        view! { <span class="history-time"><span>{day}</span>" "<span>{time}</span></span> }
            .into_any()
    } else {
        view! { <span class="history-time">{time}</span> }.into_any()
    };
    let category = (place == Place::Feed)
        .then(|| entry.category_id.and_then(|id| app.category(id)))
        .flatten()
        .map(|category| view! { <span class="history-cat">{category_name(&category)}</span> });
    let reader = app.user_id();
    let sentence = sentence(i18n, &entry, place, reader);
    let lines: Vec<FieldChange> = shown(&entry).into_iter().cloned().collect();
    let lines = (!lines.is_empty()).then(|| {
        let entity = entry.entity.clone();
        let lines = lines
            .into_iter()
            .map(|change| view! { <ChangeLine change entity=entity.clone() today /> })
            .collect_view();
        view! { <dl class="history-changes">{lines}</dl> }
    });

    view! {
        <li class="history-entry" class:is-dated=place == Place::Task>
            {when}
            <span class="history-what">{sentence}{category}</span>
            {lines}
        </li>
    }
}

/// Who made a change, as its sentence names them.
fn who(i18n: I18nContext<Locale>, entry: &HistoryEntry, reader: Option<i64>) -> String {
    match (&entry.actor, entry.actor_id) {
        (_, Some(id)) if Some(id) == reader => t_string!(i18n, history.you).to_owned(),
        (Some(person), _) => person.display_name.clone(),
        (None, None) => t_string!(i18n, history.server).to_owned(),
        (None, Some(_)) => t_string!(i18n, history.someone).to_owned(),
    }
}

/// A string field of the thing that changed, as it was after the change or before it.
fn named(entry: &HistoryEntry, field: &str) -> Option<String> {
    let change = entry.changes.iter().find(|change| change.field == field)?;
    change
        .after
        .as_str()
        .or_else(|| change.before.as_str())
        .map(str::to_owned)
}

/// The sentence that says what happened.
fn sentence(
    i18n: I18nContext<Locale>,
    entry: &HistoryEntry,
    place: Place,
    reader: Option<i64>,
) -> AnyView {
    match entry.entity.as_str() {
        "task" => task_sentence(i18n, entry, place, reader),
        "category" => category_sentence(i18n, entry, reader),
        _ => settings_sentence(i18n, entry, reader),
    }
}

fn task_sentence(
    i18n: I18nContext<Locale>,
    entry: &HistoryEntry,
    place: Place,
    reader: Option<i64>,
) -> AnyView {
    let who = who(i18n, entry, reader);
    let title = entry.title.clone().unwrap_or_default();
    // the task's own page doesn't link to itself, and a deleted task has nowhere to go
    let href = (place != Place::Task && entry.action != "task.deleted")
        .then(|| format!("/tasks/{}", entry.entity_id));
    let a = move |children: ChildrenFn| match href.clone() {
        Some(href) => view! { <a href=href>{children()}</a> }.into_any(),
        None => view! { <b>{children()}</b> }.into_any(),
    };
    match entry.action.as_str() {
        "task.created" => {
            t!(i18n, history.task_created, <b> = <b />, <a> = a, who, title).into_any()
        }
        "task.moved" => t!(i18n, history.task_moved, <b> = <b />, <a> = a, who, title).into_any(),
        "task.placed" => t!(i18n, history.task_placed, <b> = <b />, <a> = a, who, title).into_any(),
        "task.completed" => {
            t!(i18n, history.task_completed, <b> = <b />, <a> = a, who, title).into_any()
        }
        "task.rejected" => {
            t!(i18n, history.task_rejected, <b> = <b />, <a> = a, who, title).into_any()
        }
        "task.skipped" => {
            t!(i18n, history.task_skipped, <b> = <b />, <a> = a, who, title).into_any()
        }
        "task.reopened" => {
            t!(i18n, history.task_reopened, <b> = <b />, <a> = a, who, title).into_any()
        }
        "task.deleted" => {
            t!(i18n, history.task_deleted, <b> = <b />, <a> = a, who, title).into_any()
        }
        "task.claimed" => {
            t!(i18n, history.task_claimed, <b> = <b />, <a> = a, who, title).into_any()
        }
        "task.assigned" => {
            t!(i18n, history.task_assigned, <b> = <b />, <a> = a, who, title).into_any()
        }
        "task.unassigned" => {
            t!(i18n, history.task_unassigned, <b> = <b />, <a> = a, who, title).into_any()
        }
        "task.checked_in" => {
            t!(i18n, history.task_checked_in, <b> = <b />, <a> = a, who, title).into_any()
        }
        "task.check_in_undone" => {
            t!(i18n, history.task_check_in_undone, <b> = <b />, <a> = a, who, title).into_any()
        }
        "task.close_moved" => {
            t!(i18n, history.task_close_moved, <b> = <b />, <a> = a, who, title).into_any()
        }
        "task.deadline_moved" => t!(i18n, history.task_deadline_moved, <a> = a, title).into_any(),
        "task.recurred" => t!(i18n, history.task_recurred, <a> = a, title).into_any(),
        _ => t!(i18n, history.task_updated, <b> = <b />, <a> = a, who, title).into_any(),
    }
}

fn category_sentence(
    i18n: I18nContext<Locale>,
    entry: &HistoryEntry,
    reader: Option<i64>,
) -> AnyView {
    let who = who(i18n, entry, reader);
    let title = entry.title.clone().unwrap_or_default();
    // a deleted category, or one the reader no longer sees, has nowhere to go
    let href = (entry.action != "category.deleted"
        && use_app().category(entry.entity_id).is_some())
    .then(|| format!("/categories/{}", entry.entity_id));
    let a = move |children: ChildrenFn| match href.clone() {
        Some(href) => view! { <a href=href>{children()}</a> }.into_any(),
        None => view! { <b>{children()}</b> }.into_any(),
    };
    let member = || named(entry, "display_name").unwrap_or_default();
    let left = entry.actor_id.is_some()
        && entry
            .changes
            .iter()
            .any(|change| change.field == "user_id" && change.before.as_i64() == entry.actor_id);
    match entry.action.as_str() {
        "category.created" => {
            t!(i18n, history.category_created, <b> = <b />, <a> = a, who, title).into_any()
        }
        "category.renamed" => {
            t!(i18n, history.category_renamed, <b> = <b />, <a> = a, who, title).into_any()
        }
        "category.moved" => {
            t!(i18n, history.category_moved, <b> = <b />, <a> = a, who, title).into_any()
        }
        "category.deleted" => {
            t!(i18n, history.category_deleted, <b> = <b />, <a> = a, who, title).into_any()
        }
        "category.member_added" => {
            let name = member();
            t!(i18n, history.member_added, <b> = <b />, <a> = a, who, title, name).into_any()
        }
        "category.member_removed" if left => {
            t!(i18n, history.member_left, <b> = <b />, <a> = a, who, title).into_any()
        }
        "category.member_removed" => {
            let name = member();
            t!(i18n, history.member_removed, <b> = <b />, <a> = a, who, title, name).into_any()
        }
        "category.owner_changed" => {
            t!(i18n, history.owner_changed, <b> = <b />, <a> = a, who, title).into_any()
        }
        _ => t!(i18n, history.category_changed, <b> = <b />, <a> = a, who, title).into_any(),
    }
}

fn settings_sentence(
    i18n: I18nContext<Locale>,
    entry: &HistoryEntry,
    reader: Option<i64>,
) -> AnyView {
    let mine = entry.actor_id.is_some() && entry.actor_id == reader;
    let whose = if mine {
        t_string!(i18n, history.your)
    } else {
        t_string!(i18n, history.their)
    };
    let who = who(i18n, entry, reader);
    // whose account, or which device or webhook
    let name = named(entry, "name")
        .or_else(|| named(entry, "username"))
        .or_else(|| {
            (entry.entity == "user")
                .then(|| use_app().person_name(entry.entity_id))
                .flatten()
        })
        .unwrap_or_default();
    match entry.action.as_str() {
        "free_time.updated" => t!(i18n, history.free_time, <b> = <b />, who, whose).into_any(),
        "margin.updated" => t!(i18n, history.margin, <b> = <b />, who, whose).into_any(),
        "notification_settings.updated" | "category_notifications.updated" => {
            t!(i18n, history.notifications, <b> = <b />, who, whose).into_any()
        }
        "ranking_weights.updated" => t!(i18n, history.ranking, <b> = <b />, who).into_any(),
        "user.created" => t!(i18n, history.user_created, <b> = <b />, who, name).into_any(),
        "user.updated" => t!(i18n, history.user_updated, <b> = <b />, who, name).into_any(),
        "user.deleted" => t!(i18n, history.user_deleted, <b> = <b />, who, name).into_any(),
        "user.password_reset" => {
            t!(i18n, history.password_reset, <b> = <b />, who, name).into_any()
        }
        "user.password_reset_created" => {
            t!(i18n, history.password_link, <b> = <b />, who, name).into_any()
        }
        "token.created" => t!(i18n, history.token_created, <b> = <b />, who).into_any(),
        "token.deleted" => t!(i18n, history.token_deleted, <b> = <b />, who).into_any(),
        "push_device.created" => t!(i18n, history.device_added, <b> = <b />, who, name).into_any(),
        "push_device.updated" => {
            t!(i18n, history.device_renamed, <b> = <b />, who, name).into_any()
        }
        "push_device.deleted" => {
            t!(i18n, history.device_removed, <b> = <b />, who, name).into_any()
        }
        "invitation.created" => t!(i18n, history.invitation_made, <b> = <b />, who).into_any(),
        "invitation.revoked" => t!(i18n, history.invitation_withdrawn, <b> = <b />, who).into_any(),
        "invitation.used" => t!(i18n, history.invitation_used, <b> = <b />, who).into_any(),
        "webhook.created" => t!(i18n, history.webhook_added, <b> = <b />, who, name).into_any(),
        "webhook.updated" => t!(i18n, history.webhook_changed, <b> = <b />, who, name).into_any(),
        "webhook.deleted" => t!(i18n, history.webhook_deleted, <b> = <b />, who, name).into_any(),
        "webhook.secret_changed" => {
            t!(i18n, history.webhook_secret, <b> = <b />, who, name).into_any()
        }
        _ => {
            let action = entry.action.clone();
            t!(i18n, history.other, <b> = <b />, who, action).into_any()
        }
    }
}

/// The fields of a task worth a line under its sentence; the others follow from them or from
/// where it's listed.
const TASK_FIELDS: &[&str] = &[
    "title",
    "description",
    "deadline",
    "start_date",
    "effort",
    "own_effort",
    "remaining_effort",
    "time_spent",
    "assignee_id",
    "category_id",
    "parent_id",
    "state",
    "recurrence",
    "closed",
];

/// Fields no one needs to read: IDs, timestamps, and what a sentence says already.
const HIDDEN_FIELDS: &[&str] = &[
    "id",
    "created",
    "created_by",
    "user_id",
    "endpoint",
    "last_delivery",
    "is_inbox",
    "shared",
    "shared_on",
    "joined",
    "scope",
];

/// Which of a change's fields get a line under its sentence.
fn shown(entry: &HistoryEntry) -> Vec<&FieldChange> {
    let action = entry.action.rsplit('.').next().unwrap_or_default();
    entry
        .changes
        .iter()
        .filter(|change| {
            let field = change.field.as_str();
            match entry.entity.as_str() {
                "task" => {
                    TASK_FIELDS.contains(&field)
                        && match action {
                            // the sentence says what it's called, that it's open and where
                            "created" => !matches!(
                                field,
                                "title"
                                    | "state"
                                    | "category_id"
                                    | "remaining_effort"
                                    | "time_spent"
                                    | "closed"
                            ),
                            "completed" | "rejected" | "skipped" | "reopened" | "deleted"
                            | "recurred" | "claimed" => false,
                            "checked_in" | "check_in_undone" => field == "time_spent",
                            "close_moved" => field == "closed",
                            "assigned" | "unassigned" => field == "assignee_id",
                            _ => field != "time_spent",
                        }
                }
                "category" => match action {
                    "member_added" | "member_removed" => field == "role",
                    "owner_changed" => field == "owner_id",
                    "created" => field == "parent_id",
                    "deleted" => false,
                    _ => matches!(field, "name" | "parent_id"),
                },
                // a new account or webhook is named in its sentence; the rest is defaults
                _ if action == "created" => {
                    matches!(field, "display_name" | "time_zone" | "is_admin" | "url")
                }
                _ => !HIDDEN_FIELDS.contains(&field) && action != "deleted",
            }
        })
        .collect()
}

/// A field that changed: its name, then what it was and what it became, or only what it is for
/// something just made.
#[component]
fn ChangeLine(change: FieldChange, entity: String, today: Date) -> impl IntoView {
    let i18n = use_i18n();
    let app = use_app();
    let label = field_label(i18n, &entity, &change.field);
    // deadlines, schedules and kinds of change read as words; other lists and objects don't
    let readable = matches!(change.field.as_str(), "deadline" | "recurrence" | "actions");
    let complex = |value: &Value| !readable && (value.is_object() || value.is_array());
    let value = |value: &Value| show_value(i18n, app, &entity, &change.field, value, today);
    let detail = if change.field == "description" {
        // the text itself is on the task's page
        let word = match (change.before.is_null(), change.after.is_null()) {
            (true, _) => t_string!(i18n, history.description_added),
            (_, true) => t_string!(i18n, history.description_removed),
            _ => t_string!(i18n, history.changed),
        };
        view! { <span class="none">{word}</span> }.into_any()
    } else if complex(&change.before) || complex(&change.after) {
        // a whole week of free time or a list of ranges reads better on its own page
        view! { <span class="none">{t!(i18n, history.changed)}</span> }.into_any()
    } else if change.before.is_null() {
        value(&change.after)
    } else {
        view! {
            <span class="was">{value(&change.before)}</span>
            <span class="arrow" aria-hidden="true">"→"</span>
            <span class="sr-only">{t!(i18n, history.to)}</span>
            {value(&change.after)}
        }
        .into_any()
    };
    view! {
        <dt>{label}</dt>
        <dd>{detail}</dd>
    }
}

/// What a field is called on a line.
fn field_label(i18n: I18nContext<Locale>, entity: &str, field: &str) -> String {
    let label = match (entity, field) {
        ("task", "title") => t_string!(i18n, history.field_title),
        ("task", "description") => t_string!(i18n, history.field_description),
        ("task", "deadline") => t_string!(i18n, history.field_deadline),
        ("task", "start_date") => t_string!(i18n, history.field_start),
        ("task", "effort") => t_string!(i18n, history.field_effort),
        ("task", "own_effort") => t_string!(i18n, history.field_own_effort),
        ("task", "remaining_effort") => t_string!(i18n, history.field_left),
        ("task", "time_spent") => t_string!(i18n, history.field_spent),
        ("task", "assignee_id") => t_string!(i18n, history.field_assignee),
        ("task", "category_id") => t_string!(i18n, history.field_category),
        ("task", "parent_id") => t_string!(i18n, history.field_part_of),
        ("task", "state") => t_string!(i18n, history.field_state),
        ("task", "recurrence") => t_string!(i18n, history.field_repeats),
        ("task", "closed") => t_string!(i18n, history.field_closed),
        ("category", "parent_id") => t_string!(i18n, history.field_inside),
        ("category", "owner_id") => t_string!(i18n, history.field_owner),
        (_, "role") => t_string!(i18n, history.field_role),
        (_, "name" | "display_name") => t_string!(i18n, history.field_name),
        (_, "username") => t_string!(i18n, history.field_username),
        (_, "time_zone") => t_string!(i18n, history.field_time_zone),
        (_, "is_admin") => t_string!(i18n, history.field_admin),
        (_, "is_active") => t_string!(i18n, history.field_active_account),
        (_, "active") => t_string!(i18n, history.field_active),
        (_, "url") => t_string!(i18n, history.field_url),
        (_, "actions") => t_string!(i18n, history.field_actions),
        (_, "week") => t_string!(i18n, history.field_week),
        (_, "overrides") => t_string!(i18n, history.field_overrides),
        (_, "quick_wins") => t_string!(i18n, history.field_quick_wins),
        (_, "quick_win_limit") => t_string!(i18n, history.field_quick_win_limit),
        (_, "pacing_limits") => t_string!(i18n, history.field_pacing_limits),
        (_, "ranges") => t_string!(i18n, history.field_ranges),
        (_, "soft_deadlines") => t_string!(i18n, history.field_soft_deadlines),
        (_, "recurring") => t_string!(i18n, history.field_recurring),
        (_, "categories") => t_string!(i18n, history.field_categories),
        (_, "morning_digest") => t_string!(i18n, history.field_morning),
        (_, "evening_digest") => t_string!(i18n, history.field_evening),
        (_, "quiet_hours") => t_string!(i18n, history.field_quiet),
        (_, "reminders") => t_string!(i18n, history.field_reminders),
        (_, "choices") => t_string!(i18n, history.field_choices),
        (_, "deadline_pressure") => t_string!(i18n, history.field_pressure),
        (_, "hard_deadline") => t_string!(i18n, history.field_hard),
        (_, "unblocking") => t_string!(i18n, history.field_unblocking),
        _ => return field.replace('_', " "),
    };
    label.to_owned()
}

/// A field's value, readable: dates and deadlines as they appear next to tasks, hours as
/// estimates are written, and people and categories by name.
fn show_value(
    i18n: I18nContext<Locale>,
    app: AppState,
    entity: &str,
    field: &str,
    value: &Value,
    today: Date,
) -> AnyView {
    let text = |text: String| text.into_any();
    let none = |text: &'static str| view! { <span class="none">{text}</span> }.into_any();
    let locale = date_locale(i18n.get_locale_untracked());
    match (entity, field) {
        ("task", "assignee_id") | ("category", "owner_id") => match value.as_i64() {
            None => none(t_string!(i18n, history.nobody)),
            Some(id) if Some(id) == app.user_id() => {
                text(t_string!(i18n, history.you_value).to_owned())
            }
            Some(id) => match app.person_name(id) {
                Some(name) => text(name),
                None => none(t_string!(i18n, history.someone_value)),
            },
        },
        ("task", "category_id") | ("category", "parent_id") => match value.as_i64() {
            None if entity == "category" => none(t_string!(i18n, history.top_level)),
            None => none(t_string!(i18n, history.hidden_category)),
            Some(id) => match app.category(id) {
                Some(category) => text(category_name(&category)),
                None => none(t_string!(i18n, history.hidden_category)),
            },
        },
        ("task", "parent_id") => match value {
            Value::Null => none(t_string!(i18n, history.none)),
            _ => text(t_string!(i18n, history.another_task).to_owned()),
        },
        _ if value.is_null() => none(t_string!(i18n, history.none)),
        ("task", "deadline") => match serde_json::from_value::<Deadline>(value.clone()) {
            Ok(deadline) => view! { <DeadlineText deadline today /> }.into_any(),
            Err(_) => none(t_string!(i18n, history.changed)),
        },
        ("task", "start_date") => match serde_json::from_value::<Date>(value.clone()) {
            Ok(date) => text(format::date(date, today, locale)),
            Err(_) => none(t_string!(i18n, history.changed)),
        },
        ("task", "closed") => match serde_json::from_value::<Timestamp>(value.clone()) {
            Ok(at) => text(format::date(
                format::date_in(at, &app.time_zone()),
                today,
                locale,
            )),
            Err(_) => none(t_string!(i18n, history.changed)),
        },
        ("task", "effort" | "own_effort" | "remaining_effort" | "time_spent") => text(
            value
                .as_f64()
                .map(|hours| words::exact(i18n, hours))
                .unwrap_or_default(),
        ),
        ("task", "state") => match serde_json::from_value::<TaskState>(value.clone()) {
            Ok(TaskState::Open) => text(t_string!(i18n, history.state_open).to_owned()),
            Ok(TaskState::Completed) => text(t_string!(i18n, history.state_completed).to_owned()),
            Ok(TaskState::Rejected) => text(t_string!(i18n, history.state_rejected).to_owned()),
            Ok(TaskState::Skipped) => text(t_string!(i18n, history.state_skipped).to_owned()),
            Err(_) => none(t_string!(i18n, history.changed)),
        },
        ("task", "recurrence") => match serde_json::from_value::<Recurrence>(value.clone()) {
            Ok(recurrence) => text(words::schedule(i18n, &recurrence.schedule)),
            Err(_) => none(t_string!(i18n, history.changed)),
        },
        (_, "actions") => match value.as_array() {
            Some(actions) if !actions.is_empty() => text(
                actions
                    .iter()
                    .filter_map(Value::as_str)
                    .collect::<Vec<_>>()
                    .join(", "),
            ),
            _ => text(t_string!(i18n, history.every_change).to_owned()),
        },
        (_, "role") => match value.as_str() {
            Some("owner") => text(t_string!(i18n, history.role_owner).to_owned()),
            _ => text(t_string!(i18n, history.role_editor).to_owned()),
        },
        (_, "quick_win_limit") => text(
            value
                .as_f64()
                .map(|hours| words::exact(i18n, hours))
                .unwrap_or_default(),
        ),
        _ => match value {
            Value::Bool(true) => text(t_string!(i18n, history.yes).to_owned()),
            Value::Bool(false) => text(t_string!(i18n, history.no).to_owned()),
            Value::String(string) => text(string.clone()),
            other => text(other.to_string()),
        },
    }
}
