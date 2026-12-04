//! Calls to the eventually API (`/api/v1`).
//!
//! A request that comes back 401 sends the browser to the login page, since the session has
//! ended; logging in itself is the exception.

use eventually_api::{
    Account, AutoLogin, Category, CategoryNotifications, CheckIn, ClosedOn, CreatedInvitation,
    CreatedPasswordReset, CreatedWebhook, DeleteCategoryQuery, FreeTime, Handover, HistoryFilter,
    HistoryPage, Invitation, InvitationCheck, Join, LoginRequest, Margin, MarkRead, Member,
    NewCategory, NewCheckIn, NewInvitation, NewMember, NewPassword, NewPushDevice, NewTask,
    NewWebhook, NotificationChoices, NotificationFeed, NotificationSettings, PacingDays,
    PacingSummary, PasswordResetCheck, Person, Place, Problem, PushDevice, PushKey, QuickAdd,
    RankedListQuery, RankingWeights, ScheduleDates, SchedulePreview, SearchQuery, SearchResults,
    StartTimer, Statistics, StatisticsBy, StatisticsPeriod, StatisticsQuery, StatisticsWhose, Task,
    TaskStateFilter, TestPush, Timer, UnreadCount, UpdateAccount, UpdateCategory, UpdateProfile,
    UpdatePushDevice, UpdateTask, UpdateTimer, UpdateWebhook, User, Webhook, WebhookDelivery,
    WebhookSecret,
};
use std::fmt::Write as _;

use gloo_net::http::{Request, Response};
use jiff::civil::Date;
use leptos::prelude::window;
use serde::Serialize;
use serde::de::DeserializeOwned;

/// A failed call: the status code and the problem's detail, or status 0 when the server couldn't
/// be reached.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ApiError {
    pub(crate) status: u16,
    pub(crate) detail: Option<String>,
}

impl ApiError {
    fn unreachable(_error: gloo_net::Error) -> Self {
        Self {
            status: 0,
            detail: None,
        }
    }
}

pub(crate) type ApiResult<T> = Result<T, ApiError>;

/// Logs in and starts a session.
pub(crate) async fn log_in(request: &LoginRequest) -> ApiResult<User> {
    let response = send(Request::post("/api/v1/session").json(request), false).await?;
    json(response).await
}

/// Who the server logs browsers in as without the login screen (S9); a 404 when it doesn't.
pub(crate) async fn auto_login_check() -> ApiResult<AutoLogin> {
    let response = send(Request::get("/api/v1/session/auto").build(), false).await?;
    json(response).await
}

/// Logs in as the user the server logs browsers in as without the login screen (S9).
pub(crate) async fn auto_log_in() -> ApiResult<User> {
    let response = send(Request::post("/api/v1/session/auto").build(), false).await?;
    json(response).await
}

/// Ends the session.
pub(crate) async fn log_out() -> ApiResult<()> {
    send(Request::delete("/api/v1/session").build(), true).await?;
    Ok(())
}

/// The logged-in user.
pub(crate) async fn me() -> ApiResult<User> {
    get("/api/v1/me").await
}

/// Changes the logged-in user's settings.
pub(crate) async fn update_me(update: &UpdateProfile) -> ApiResult<User> {
    let response = send(Request::patch("/api/v1/me").json(update), true).await?;
    json(response).await
}

/// The user and everyone they share a category with (S6).
pub(crate) async fn people() -> ApiResult<Vec<Person>> {
    get("/api/v1/people").await
}

/// Whether an invitation still works; anyone with the link can ask (S2).
pub(crate) async fn check_invitation(token: &str) -> ApiResult<InvitationCheck> {
    let url = format!("/api/v1/join/{}", js_sys::encode_uri_component(token));
    json(send(Request::get(&url).build(), false).await?).await
}

/// Sets up an account with an invitation, and logs in as it.
pub(crate) async fn join(token: &str, request: &Join) -> ApiResult<User> {
    let url = format!("/api/v1/join/{}", js_sys::encode_uri_component(token));
    json(send(Request::post(&url).json(request), false).await?).await
}

/// Whose password a reset link is for, and whether it still works.
pub(crate) async fn check_password_reset(token: &str) -> ApiResult<PasswordResetCheck> {
    let url = format!(
        "/api/v1/password-reset/{}",
        js_sys::encode_uri_component(token)
    );
    json(send(Request::get(&url).build(), false).await?).await
}

/// Sets a new password with a reset link, and logs in.
pub(crate) async fn reset_password(token: &str, request: &NewPassword) -> ApiResult<User> {
    let url = format!(
        "/api/v1/password-reset/{}",
        js_sys::encode_uri_component(token)
    );
    json(send(Request::post(&url).json(request), false).await?).await
}

/// Every account on the server; only an admin can ask (S2).
pub(crate) async fn accounts() -> ApiResult<Vec<Account>> {
    get("/api/v1/users").await
}

/// Makes a user an admin or not, or deactivates or reactivates their account.
pub(crate) async fn update_account(id: i64, update: &UpdateAccount) -> ApiResult<Account> {
    let url = format!("/api/v1/users/{id}");
    json(send(Request::patch(&url).json(update), true).await?).await
}

/// Deletes an account (S7).
pub(crate) async fn delete_account(id: i64) -> ApiResult<()> {
    send(
        Request::delete(&format!("/api/v1/users/{id}")).build(),
        true,
    )
    .await?;
    Ok(())
}

/// Makes a link that lets a user set a new password.
pub(crate) async fn create_password_reset(id: i64) -> ApiResult<CreatedPasswordReset> {
    let url = format!("/api/v1/users/{id}/password-reset");
    json(send(Request::post(&url).build(), true).await?).await
}

/// The invitations, the newest first.
pub(crate) async fn invitations() -> ApiResult<Vec<Invitation>> {
    get("/api/v1/invitations").await
}

pub(crate) async fn create_invitation(request: &NewInvitation) -> ApiResult<CreatedInvitation> {
    json(send(Request::post("/api/v1/invitations").json(request), true).await?).await
}

/// Takes back an invitation that wasn't used yet.
pub(crate) async fn revoke_invitation(id: i64) -> ApiResult<()> {
    send(
        Request::delete(&format!("/api/v1/invitations/{id}")).build(),
        true,
    )
    .await?;
    Ok(())
}

/// The members of a category: its owner first, then the others, the longest-standing first.
pub(crate) async fn members(category_id: i64) -> ApiResult<Vec<Member>> {
    get(&format!("/api/v1/categories/{category_id}/members")).await
}

/// Shares a category with another user (S4).
pub(crate) async fn add_member(category_id: i64, request: &NewMember) -> ApiResult<Member> {
    let url = format!("/api/v1/categories/{category_id}/members");
    json(send(Request::post(&url).json(request), true).await?).await
}

/// Removes a member, or leaves the category when it is the user (S7).
pub(crate) async fn remove_member(category_id: i64, user_id: i64) -> ApiResult<()> {
    let url = format!("/api/v1/categories/{category_id}/members/{user_id}");
    send(Request::delete(&url).build(), true).await?;
    Ok(())
}

/// Hands the category over to one of its members (S5).
pub(crate) async fn hand_over(category_id: i64, request: &Handover) -> ApiResult<Vec<Member>> {
    let url = format!("/api/v1/categories/{category_id}/owner");
    json(send(Request::post(&url).json(request), true).await?).await
}

/// All categories: the Inbox first, then the others in the order they were created.
pub(crate) async fn categories() -> ApiResult<Vec<Category>> {
    get("/api/v1/categories").await
}

pub(crate) async fn create_category(category: &NewCategory) -> ApiResult<Category> {
    let response = send(Request::post("/api/v1/categories").json(category), true).await?;
    json(response).await
}

pub(crate) async fn update_category(id: i64, update: &UpdateCategory) -> ApiResult<Category> {
    let url = format!("/api/v1/categories/{id}");
    json(send(Request::patch(&url).json(update), true).await?).await
}

/// Deletes a category with its sub-categories; `query` says what happens to their tasks (K7).
pub(crate) async fn delete_category(id: i64, query: &DeleteCategoryQuery) -> ApiResult<()> {
    let mut pairs = Vec::new();
    if let Some(tasks) = query.tasks {
        pairs.push(("tasks", query_value(&tasks)));
    }
    if let Some(move_to) = query.move_to {
        pairs.push(("move_to", move_to.to_string()));
    }
    let url = format!("/api/v1/categories/{id}");
    send(Request::delete(&url).query(pairs).build(), true).await?;
    Ok(())
}

/// The tasks of one category; with `subtree`, of its sub-categories too, merged (C5).
pub(crate) async fn category_tasks(
    id: i64,
    state: TaskStateFilter,
    subtree: bool,
    upcoming: bool,
) -> ApiResult<Vec<Task>> {
    let url = format!("/api/v1/categories/{id}/tasks");
    let mut query = vec![("state", query_value(&state))];
    if subtree {
        query.push(("subtree", "true".to_owned()));
    }
    // the table and the Gantt chart show the tasks that haven't started yet too (T8)
    if upcoming {
        query.push(("upcoming", "true".to_owned()));
    }
    json(send(Request::get(&url).query(query).build(), true).await?).await
}

/// A list across categories.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RankedList {
    /// Tasks with a deadline, ranked by deadline pressure (P7).
    NextUp,
    /// Tasks without a deadline, the categories' orders merged (P8).
    Whenever,
    /// Tasks with a small original estimate (P12).
    QuickWins,
    /// The unassigned tasks of shared categories (P11).
    UpForGrabs,
}

/// The user's tasks in a list across categories, filtered by available time and category (P13).
pub(crate) async fn ranked_list(list: RankedList, query: &RankedListQuery) -> ApiResult<Vec<Task>> {
    let url = match list {
        RankedList::NextUp => "/api/v1/next-up",
        RankedList::Whenever => "/api/v1/whenever",
        RankedList::QuickWins => "/api/v1/quick-wins",
        RankedList::UpForGrabs => "/api/v1/up-for-grabs",
    };
    let mut pairs = Vec::new();
    if let Some(available) = query.available {
        pairs.push(("available", available.to_string()));
    }
    if let Some(category_id) = query.category_id {
        pairs.push(("category_id", category_id.to_string()));
    }
    if query.upcoming {
        pairs.push(("upcoming", "true".to_owned()));
    }
    if query.later && list == RankedList::NextUp {
        pairs.push(("later", "true".to_owned()));
    }
    json(send(Request::get(url).query(pairs).build(), true).await?).await
}

/// The user's free time (F1, F2).
pub(crate) async fn free_time() -> ApiResult<FreeTime> {
    get("/api/v1/me/free-time").await
}

/// Replaces the user's free time.
pub(crate) async fn set_free_time(free_time: &FreeTime) -> ApiResult<FreeTime> {
    let response = send(Request::put("/api/v1/me/free-time").json(free_time), true).await?;
    json(response).await
}

/// How the user's tasks with a deadline are paced together, the nudges, and the next 14 days
/// (F4, F5).
pub(crate) async fn pacing() -> ApiResult<PacingSummary> {
    get("/api/v1/me/pacing").await
}

/// The user's days in a range, as far as there is anything to show (F4, F10).
pub(crate) async fn pacing_days(from: Date, to: Date) -> ApiResult<PacingDays> {
    get(&format!("/api/v1/me/pacing/days?from={from}&to={to}")).await
}

/// What happened to the tasks the user can see in each week or month of a period (R1–R4).
pub(crate) async fn statistics(query: &StatisticsQuery) -> ApiResult<Statistics> {
    let period = match query.period {
        StatisticsPeriod::Weeks4 => "4w",
        StatisticsPeriod::Months3 => "3m",
        StatisticsPeriod::Year => "1y",
        StatisticsPeriod::All => "all",
    };
    let by = match query.by {
        StatisticsBy::Week => "week",
        StatisticsBy::Month => "month",
    };
    let whose = match query.whose {
        StatisticsWhose::Everyone => "everyone",
        StatisticsWhose::Mine => "mine",
    };
    let mut url = format!("/api/v1/me/statistics?period={period}&by={by}&whose={whose}");
    if let Some(category_id) = query.category_id {
        let _ = write!(url, "&category_id={category_id}");
    }
    get(&url).await
}

/// The user's safety margin (M2, M5, M6).
pub(crate) async fn margin() -> ApiResult<Margin> {
    get("/api/v1/me/margin").await
}

/// Replaces the user's safety margin: the table, the soft-deadline switch and the categories.
pub(crate) async fn set_margin(margin: &Margin) -> ApiResult<Margin> {
    let response = send(Request::put("/api/v1/me/margin").json(margin), true).await?;
    json(response).await
}

/// The ranking weights of the server (P4, P5).
pub(crate) async fn ranking_weights() -> ApiResult<RankingWeights> {
    get("/api/v1/ranking-weights").await
}

/// Changes the ranking weights; only an admin can (S2).
pub(crate) async fn set_ranking_weights(weights: &RankingWeights) -> ApiResult<RankingWeights> {
    let response = send(Request::put("/api/v1/ranking-weights").json(weights), true).await?;
    json(response).await
}

pub(crate) async fn task(id: i64) -> ApiResult<Task> {
    get(&format!("/api/v1/tasks/{id}")).await
}

pub(crate) async fn create_task(task: &NewTask) -> ApiResult<Task> {
    json(send(Request::post("/api/v1/tasks").json(task), true).await?).await
}

/// What a line of quick-add text means, without creating anything (A5).
pub(crate) async fn parse_task(text: &QuickAdd) -> ApiResult<NewTask> {
    json(send(Request::post("/api/v1/tasks/parse").json(text), true).await?).await
}

pub(crate) async fn update_task(id: i64, update: &UpdateTask) -> ApiResult<Task> {
    let url = format!("/api/v1/tasks/{id}");
    json(send(Request::patch(&url).json(update), true).await?).await
}

/// Assigns an unclaimed task of a shared category to the user (P11).
pub(crate) async fn claim_task(id: i64) -> ApiResult<Task> {
    let url = format!("/api/v1/tasks/{id}/claim");
    json(send(Request::post(&url).build(), true).await?).await
}

/// Deletes a task, and its sub-tasks with it when `with_sub_tasks`; the server refuses to delete
/// a task with sub-tasks otherwise.
pub(crate) async fn delete_task(id: i64, with_sub_tasks: bool) -> ApiResult<()> {
    let url = format!("/api/v1/tasks/{id}");
    send(
        Request::delete(&url)
            .query(sub_tasks_query(with_sub_tasks))
            .build(),
        true,
    )
    .await?;
    Ok(())
}

/// Completes a task, and its open sub-tasks with it when `with_sub_tasks` (K2, K3).
pub(crate) async fn complete_task(id: i64, with_sub_tasks: bool) -> ApiResult<Task> {
    let url = format!("/api/v1/tasks/{id}/complete");
    let request = Request::post(&url).query(sub_tasks_query(with_sub_tasks));
    json(send(request.build(), true).await?).await
}

/// Rejects a task, and its open sub-tasks with it when `with_sub_tasks` (K3).
pub(crate) async fn reject_task(id: i64, with_sub_tasks: bool) -> ApiResult<Task> {
    let url = format!("/api/v1/tasks/{id}/reject");
    let request = Request::post(&url).query(sub_tasks_query(with_sub_tasks));
    json(send(request.build(), true).await?).await
}

/// Skips the open occurrence of a recurring task with its open sub-tasks, which brings the next
/// one (T12).
pub(crate) async fn skip_task(id: i64) -> ApiResult<Task> {
    let url = format!("/api/v1/tasks/{id}/skip");
    json(send(Request::post(&url).build(), true).await?).await
}

/// Takes back closing a task, with what closing it brought along (K8).
pub(crate) async fn reopen_task(id: i64) -> ApiResult<Task> {
    let url = format!("/api/v1/tasks/{id}/reopen");
    json(send(Request::post(&url).build(), true).await?).await
}

/// Moves the day a closed task was closed, with what closed together with it (K9).
pub(crate) async fn move_closed_day(id: i64, closed_on: &ClosedOn) -> ApiResult<Task> {
    let url = format!("/api/v1/tasks/{id}/closed-on");
    json(send(Request::post(&url).json(closed_on), true).await?).await
}

/// When a schedule's occurrences would land, before it is saved (T12, T14).
pub(crate) async fn preview_schedule(preview: &SchedulePreview) -> ApiResult<ScheduleDates> {
    json(
        send(
            Request::post("/api/v1/schedules/preview").json(preview),
            true,
        )
        .await?,
    )
    .await
}

fn sub_tasks_query(with_sub_tasks: bool) -> Vec<(&'static str, &'static str)> {
    if with_sub_tasks {
        vec![("with_sub_tasks", "true")]
    } else {
        Vec::new()
    }
}

/// A task's sub-tasks at any depth, each followed by its own (T7).
pub(crate) async fn sub_tasks(id: i64, state: TaskStateFilter) -> ApiResult<Vec<Task>> {
    let url = format!("/api/v1/tasks/{id}/sub-tasks");
    let query = [("state", query_value(&state))];
    json(send(Request::get(&url).query(query).build(), true).await?).await
}

/// Puts a task without a deadline into its category's order, or back in Unranked (O2, O4).
pub(crate) async fn place_task(id: i64, place: &Place) -> ApiResult<Task> {
    let url = format!("/api/v1/tasks/{id}/place");
    json(send(Request::post(&url).json(place), true).await?).await
}

/// A task's check-ins, newest first.
pub(crate) async fn check_ins(task_id: i64) -> ApiResult<Vec<CheckIn>> {
    get(&format!("/api/v1/tasks/{task_id}/check-ins")).await
}

/// Logs work on a task (T5).
pub(crate) async fn check_in(task_id: i64, check_in: &NewCheckIn) -> ApiResult<CheckIn> {
    let url = format!("/api/v1/tasks/{task_id}/check-ins");
    json(send(Request::post(&url).json(check_in), true).await?).await
}

/// Undoes a task's latest check-in.
pub(crate) async fn undo_check_in(task_id: i64, id: i64) -> ApiResult<()> {
    let url = format!("/api/v1/tasks/{task_id}/check-ins/{id}");
    send(Request::delete(&url).build(), true).await?;
    Ok(())
}

/// The user's timer, if one is on (T5).
pub(crate) async fn timer() -> ApiResult<Option<Timer>> {
    get("/api/v1/me/timer").await
}

/// Starts the user's timer on a task.
pub(crate) async fn start_timer(task_id: i64) -> ApiResult<Timer> {
    let request = Request::put("/api/v1/me/timer").json(&StartTimer { task_id });
    json(send(request, true).await?).await
}

/// Pauses the user's timer, or resumes it.
pub(crate) async fn set_timer_running(running: bool) -> ApiResult<Timer> {
    let request = Request::patch("/api/v1/me/timer").json(&UpdateTimer { running });
    json(send(request, true).await?).await
}

/// Discards the user's timer without logging it.
pub(crate) async fn discard_timer() -> ApiResult<()> {
    send(Request::delete("/api/v1/me/timer").build(), true).await?;
    Ok(())
}

/// The user's digests, newest first, 20 at a time: those older than `before`, or the latest.
pub(crate) async fn notifications(before: Option<i64>) -> ApiResult<NotificationFeed> {
    let url = match before {
        Some(id) => format!("/api/v1/me/notifications?before={id}"),
        None => "/api/v1/me/notifications".to_owned(),
    };
    get(&url).await
}

/// Marks the user's digests read, up to and including one, or all of them.
pub(crate) async fn mark_read(mark: &MarkRead) -> ApiResult<UnreadCount> {
    let request = Request::post("/api/v1/me/notifications/read").json(mark);
    json(send(request, true).await?).await
}

/// When the user's digests go out and how often reminders come back (N2, N3).
pub(crate) async fn notification_settings() -> ApiResult<NotificationSettings> {
    get("/api/v1/me/notifications/settings").await
}

/// Changes when the user's digests go out and how often reminders come back.
pub(crate) async fn set_notification_settings(
    settings: &NotificationSettings,
) -> ApiResult<NotificationSettings> {
    let request = Request::put("/api/v1/me/notifications/settings").json(settings);
    json(send(request, true).await?).await
}

/// What notifies the user about a shared category (N5).
pub(crate) async fn category_notifications(id: i64) -> ApiResult<CategoryNotifications> {
    get(&format!("/api/v1/categories/{id}/notifications")).await
}

/// Sets the user's own choices for a shared category.
pub(crate) async fn set_category_notifications(
    id: i64,
    choices: &NotificationChoices,
) -> ApiResult<CategoryNotifications> {
    let url = format!("/api/v1/categories/{id}/notifications");
    json(send(Request::put(&url).json(choices), true).await?).await
}

/// Drops the user's own choices for a shared category, so it follows the one above it again.
pub(crate) async fn reset_category_notifications(id: i64) -> ApiResult<CategoryNotifications> {
    let url = format!("/api/v1/categories/{id}/notifications");
    json(send(Request::delete(&url).build(), true).await?).await
}

/// The server's public key, for subscribing to push.
pub(crate) async fn push_key() -> ApiResult<PushKey> {
    get("/api/v1/push/key").await
}

/// The devices the user's notifications are pushed to, oldest first.
pub(crate) async fn push_devices() -> ApiResult<Vec<PushDevice>> {
    get("/api/v1/me/push-devices").await
}

/// Pushes the user's notifications to this browser too.
pub(crate) async fn register_push_device(device: &NewPushDevice) -> ApiResult<PushDevice> {
    let request = Request::post("/api/v1/me/push-devices").json(device);
    json(send(request, true).await?).await
}

/// Gives one of the user's devices another name.
pub(crate) async fn rename_push_device(
    id: i64,
    update: &UpdatePushDevice,
) -> ApiResult<PushDevice> {
    let url = format!("/api/v1/me/push-devices/{id}");
    json(send(Request::patch(&url).json(update), true).await?).await
}

/// Pushes a test notification to each of the user's devices.
pub(crate) async fn test_push() -> ApiResult<TestPush> {
    json(send(Request::post("/api/v1/me/push-devices/test").build(), true).await?).await
}

/// Stops pushing the user's notifications to one of their devices.
pub(crate) async fn delete_push_device(id: i64) -> ApiResult<()> {
    let url = format!("/api/v1/me/push-devices/{id}");
    send(Request::delete(&url).build(), true).await?;
    Ok(())
}

/// Whose history is read (H2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum History {
    /// A category's and the categories nested in it.
    Category(i64),
    /// A task's, while it was in categories the user can see.
    Task(i64),
    /// The user's own settings and account.
    Mine,
    /// Everything the user can read, narrowed down; for an admin, everything on the server.
    All(HistoryFilter),
}

/// A page of a history, newest first: the changes older than `before`, or the latest.
pub(crate) async fn history(history: &History, before: Option<i64>) -> ApiResult<HistoryPage> {
    let (url, mut query) = match history {
        History::Category(id) => (format!("/api/v1/categories/{id}/history"), Vec::new()),
        History::Task(id) => (format!("/api/v1/tasks/{id}/history"), Vec::new()),
        History::Mine => ("/api/v1/me/history".to_owned(), Vec::new()),
        History::All(filter) => {
            let mut query = Vec::new();
            if let Some(category) = filter.category {
                query.push(("category", category.to_string()));
            }
            if let Some(actor) = filter.actor {
                query.push(("actor", actor.to_string()));
            }
            if let Some(action) = &filter.action {
                query.push(("action", action.clone()));
            }
            ("/api/v1/history".to_owned(), query)
        }
    };
    if let Some(before) = before {
        query.push(("before", before.to_string()));
    }
    json(send(Request::get(&url).query(query).build(), true).await?).await
}

/// The tasks whose titles have the words searched for (H3).
pub(crate) async fn search(search: &SearchQuery) -> ApiResult<SearchResults> {
    let mut query = vec![("q", search.q.clone())];
    if let Some(category) = search.category {
        query.push(("category", category.to_string()));
    }
    if let Some(state) = search.state {
        query.push(("state", query_value(&state)));
    }
    if let Some(offset) = search.offset {
        query.push(("offset", offset.to_string()));
    }
    let request = Request::get("/api/v1/search").query(query).build();
    json(send(request, true).await?).await
}

/// The webhooks the user manages: their own, their categories', and for an admin the server's
/// (A3).
pub(crate) async fn webhooks() -> ApiResult<Vec<Webhook>> {
    get("/api/v1/webhooks").await
}

pub(crate) async fn webhook(id: i64) -> ApiResult<Webhook> {
    get(&format!("/api/v1/webhooks/{id}")).await
}

/// Sets up a webhook; the answer has its secret, which isn't shown again.
pub(crate) async fn create_webhook(webhook: &NewWebhook) -> ApiResult<CreatedWebhook> {
    let response = send(Request::post("/api/v1/webhooks").json(webhook), true).await?;
    json(response).await
}

pub(crate) async fn update_webhook(id: i64, update: &UpdateWebhook) -> ApiResult<Webhook> {
    let url = format!("/api/v1/webhooks/{id}");
    json(send(Request::patch(&url).json(update), true).await?).await
}

pub(crate) async fn delete_webhook(id: i64) -> ApiResult<()> {
    let url = format!("/api/v1/webhooks/{id}");
    send(Request::delete(&url).build(), true).await?;
    Ok(())
}

/// Gives a webhook a new secret; the old one stops working.
pub(crate) async fn new_webhook_secret(id: i64) -> ApiResult<WebhookSecret> {
    let url = format!("/api/v1/webhooks/{id}/secret");
    json(send(Request::post(&url).build(), true).await?).await
}

/// Sends a webhook a test, and answers with its delivery.
pub(crate) async fn test_webhook(id: i64) -> ApiResult<WebhookDelivery> {
    let url = format!("/api/v1/webhooks/{id}/test");
    json(send(Request::post(&url).build(), true).await?).await
}

/// A webhook's latest deliveries, newest first.
pub(crate) async fn webhook_deliveries(id: i64) -> ApiResult<Vec<WebhookDelivery>> {
    get(&format!("/api/v1/webhooks/{id}/deliveries")).await
}

async fn get<T: DeserializeOwned>(url: &str) -> ApiResult<T> {
    json(send(Request::get(url).build(), true).await?).await
}

async fn json<T: DeserializeOwned>(response: Response) -> ApiResult<T> {
    response.json().await.map_err(ApiError::unreachable)
}

/// Sends a request and turns an error response into an [`ApiError`]. With `log_in_on_401`, a 401
/// sends the browser to the login page.
async fn send(
    request: Result<Request, gloo_net::Error>,
    log_in_on_401: bool,
) -> ApiResult<Response> {
    let response = request
        .map_err(ApiError::unreachable)?
        .send()
        .await
        .map_err(ApiError::unreachable)?;
    if response.ok() {
        return Ok(response);
    }

    let status = response.status();
    if status == 401 && log_in_on_401 {
        log_in_again();
    }
    let detail = response
        .json::<Problem>()
        .await
        .ok()
        .and_then(|problem| problem.detail);
    Err(ApiError { status, detail })
}

/// Sends the browser to the login page, which comes back here after logging in.
fn log_in_again() {
    let location = window().location();
    let here = format!(
        "{}{}",
        location.pathname().unwrap_or_default(),
        location.search().unwrap_or_default()
    );
    let next = js_sys::encode_uri_component(&here);
    // nothing else to do if the browser refuses to navigate
    let _ = location.set_href(&format!("/login?next={next}"));
}

/// Serializes a query value the way the API expects it, such as `"closed"`.
fn query_value(value: &impl Serialize) -> String {
    serde_json::to_value(value)
        .ok()
        .and_then(|value| value.as_str().map(str::to_owned))
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use eventually_api::TaskDisposal;

    use super::*;

    /// The hand-written query values match the API's serde names.
    #[test]
    fn query_values_match_the_api() {
        assert_eq!(query_value(&TaskStateFilter::Closed), "closed");
        assert_eq!(query_value(&TaskStateFilter::All), "all");
        assert_eq!(query_value(&TaskStateFilter::Upcoming), "upcoming");
        assert_eq!(query_value(&TaskDisposal::Move), "move");
        assert_eq!(query_value(&TaskDisposal::Delete), "delete");
    }
}
