//! The public API under `/api` (A2). Request and response types come from `eventually-api`.

pub(crate) mod categories;
mod check_ins;
pub(crate) mod error;
mod free_time;
mod history;
mod invitations;
pub(crate) mod lists;
mod members;
mod notifications;
pub(crate) mod pacing;
mod responses;
mod search;
mod session;
mod statistics;
pub(crate) mod tasks;
mod timer;
mod users;
mod webhooks;

use std::sync::Arc;

use cot::aide::openapi::Tag;
use cot::auth::{Auth, UserId};
use cot::json::Json;
use cot::request::extractors::{State, UrlQuery};
use cot::request::{Request, RequestExt};
use cot::response::{IntoResponse, Response};
use cot::router::method::openapi::{api_delete, api_get, api_patch, api_post};
use cot::router::{Route, Router};
use cot::{App, StatusCode};
use eventually_api::{HealthResponse, HelloQuery, HelloResponse};
use eventually_core::{Clock, Days};
use jiff::tz::TimeZone;

use crate::api::error::ApiError;

pub(crate) struct ApiApp;

impl App for ApiApp {
    fn name(&self) -> &'static str {
        "eventually_api"
    }

    #[expect(clippy::too_many_lines, reason = "every route of the API, in one list")]
    fn router(&self) -> Router {
        Router::with_urls([
            area(
                ACCOUNTS,
                [
                    Route::with_api_handler(
                        "/v1/session",
                        api_post(session::login).delete(session::logout),
                    ),
                    Route::with_api_handler(
                        "/v1/session/auto",
                        api_get(session::auto_login_check).post(session::auto_login),
                    ),
                    Route::with_api_handler(
                        "/v1/me",
                        api_get(session::me).patch(session::update_me),
                    ),
                    Route::with_api_handler(
                        "/v1/tokens",
                        api_get(session::tokens).post(session::create_token),
                    ),
                    Route::with_api_handler("/v1/tokens/{id}", api_delete(session::delete_token)),
                    Route::with_api_handler(
                        "/v1/join/{token}",
                        api_get(invitations::check).post(invitations::join),
                    ),
                    Route::with_api_handler(
                        "/v1/password-reset/{token}",
                        api_get(invitations::check_reset).post(invitations::reset),
                    ),
                ],
            ),
            area(
                CATEGORIES,
                [
                    Route::with_api_handler(
                        "/v1/categories",
                        api_get(categories::list).post(categories::create),
                    ),
                    Route::with_api_handler(
                        "/v1/categories/{id}",
                        api_get(categories::get)
                            .patch(categories::update)
                            .delete(categories::delete),
                    ),
                    Route::with_api_handler(
                        "/v1/categories/{id}/members",
                        api_get(members::list).post(members::add),
                    ),
                    Route::with_api_handler(
                        "/v1/categories/{id}/members/{user_id}",
                        api_delete(members::remove),
                    ),
                    Route::with_api_handler(
                        "/v1/categories/{id}/owner",
                        api_post(members::hand_over_to),
                    ),
                    Route::with_api_handler("/v1/people", api_get(members::people)),
                ],
            ),
            area(
                TASKS,
                [
                    Route::with_api_handler("/v1/categories/{id}/tasks", api_get(tasks::list)),
                    Route::with_api_handler("/v1/tasks", api_post(tasks::create)),
                    Route::with_api_handler("/v1/tasks/parse", api_post(tasks::parse)),
                    Route::with_api_handler(
                        "/v1/schedules/preview",
                        api_post(tasks::preview_schedule),
                    ),
                    Route::with_api_handler(
                        "/v1/tasks/{id}",
                        api_get(tasks::get)
                            .patch(tasks::update)
                            .delete(tasks::delete),
                    ),
                    Route::with_api_handler("/v1/tasks/{id}/complete", api_post(tasks::complete)),
                    Route::with_api_handler("/v1/tasks/{id}/reject", api_post(tasks::reject)),
                    Route::with_api_handler("/v1/tasks/{id}/skip", api_post(tasks::skip)),
                    Route::with_api_handler("/v1/tasks/{id}/reopen", api_post(tasks::reopen)),
                    Route::with_api_handler("/v1/tasks/{id}/closed-on", api_post(tasks::closed_on)),
                    Route::with_api_handler("/v1/tasks/{id}/claim", api_post(tasks::claim)),
                    Route::with_api_handler("/v1/tasks/{id}/place", api_post(tasks::place)),
                    Route::with_api_handler("/v1/tasks/{id}/sub-tasks", api_get(tasks::sub_tasks)),
                    Route::with_api_handler(
                        "/v1/tasks/{id}/check-ins",
                        api_get(check_ins::list).post(check_ins::create),
                    ),
                    Route::with_api_handler(
                        "/v1/tasks/{id}/check-ins/{check_in_id}",
                        api_delete(check_ins::delete),
                    ),
                    Route::with_api_handler(
                        "/v1/me/timer",
                        api_get(timer::get)
                            .put(timer::start)
                            .patch(timer::update)
                            .delete(timer::discard),
                    ),
                    Route::with_api_handler("/v1/search", api_get(search::search)),
                ],
            ),
            area(
                LISTS,
                [
                    Route::with_api_handler("/v1/next-up", api_get(lists::next_up)),
                    Route::with_api_handler("/v1/whenever", api_get(lists::whenever)),
                    Route::with_api_handler("/v1/quick-wins", api_get(lists::quick_wins)),
                    Route::with_api_handler("/v1/up-for-grabs", api_get(lists::up_for_grabs)),
                    Route::with_api_handler(
                        "/v1/ranking-weights",
                        api_get(lists::weights).put(lists::set_weights),
                    ),
                    Route::with_api_handler(
                        "/v1/me/free-time",
                        api_get(free_time::get).put(free_time::put),
                    ),
                    Route::with_api_handler(
                        "/v1/me/margin",
                        api_get(pacing::margin).put(pacing::set_margin),
                    ),
                    Route::with_api_handler("/v1/me/pacing", api_get(pacing::summary)),
                    Route::with_api_handler("/v1/me/pacing/days", api_get(pacing::days)),
                ],
            ),
            area(
                STATISTICS,
                [Route::with_api_handler(
                    "/v1/me/statistics",
                    api_get(statistics::summary),
                )],
            ),
            area(
                HISTORY,
                [
                    Route::with_api_handler("/v1/history", api_get(history::all)),
                    Route::with_api_handler("/v1/me/history", api_get(history::mine)),
                    Route::with_api_handler(
                        "/v1/categories/{id}/history",
                        api_get(history::category),
                    ),
                    Route::with_api_handler("/v1/tasks/{id}/history", api_get(history::task)),
                ],
            ),
            area(
                NOTIFICATIONS,
                [
                    Route::with_api_handler("/v1/me/notifications", api_get(notifications::feed)),
                    Route::with_api_handler(
                        "/v1/me/notifications/read",
                        api_post(notifications::mark_read),
                    ),
                    Route::with_api_handler(
                        "/v1/me/notifications/settings",
                        api_get(notifications::settings).put(notifications::set_settings),
                    ),
                    Route::with_api_handler(
                        "/v1/categories/{id}/notifications",
                        api_get(notifications::category)
                            .put(notifications::set_category)
                            .delete(notifications::reset_category),
                    ),
                    Route::with_api_handler(
                        "/v1/me/push-devices",
                        api_get(notifications::devices).post(notifications::register),
                    ),
                    Route::with_api_handler(
                        "/v1/me/push-devices/test",
                        api_post(notifications::test_push),
                    ),
                    Route::with_api_handler(
                        "/v1/me/push-devices/{id}",
                        api_patch(notifications::rename_device)
                            .delete(notifications::remove_device),
                    ),
                    Route::with_api_handler("/v1/push/key", api_get(notifications::push_key)),
                ],
            ),
            area(
                WEBHOOKS,
                [
                    Route::with_api_handler(
                        "/v1/webhooks",
                        api_get(webhooks::list).post(webhooks::create),
                    ),
                    Route::with_api_handler(
                        "/v1/webhooks/{id}",
                        api_get(webhooks::get)
                            .patch(webhooks::update)
                            .delete(webhooks::delete),
                    ),
                    Route::with_api_handler(
                        "/v1/webhooks/{id}/secret",
                        api_post(webhooks::new_secret),
                    ),
                    Route::with_api_handler("/v1/webhooks/{id}/test", api_post(webhooks::test)),
                    Route::with_api_handler(
                        "/v1/webhooks/{id}/deliveries",
                        api_get(webhooks::deliveries),
                    ),
                ],
            ),
            area(
                ADMIN,
                [
                    Route::with_api_handler("/v1/users", api_get(users::list).post(users::create)),
                    Route::with_api_handler(
                        "/v1/users/{id}",
                        api_patch(users::update).delete(users::delete),
                    ),
                    Route::with_api_handler(
                        "/v1/users/{id}/password-reset",
                        api_post(invitations::create_reset),
                    ),
                    Route::with_api_handler(
                        "/v1/invitations",
                        api_get(invitations::list).post(invitations::create),
                    ),
                    Route::with_api_handler(
                        "/v1/invitations/{id}",
                        api_delete(invitations::revoke),
                    ),
                ],
            ),
            area(
                SYSTEM,
                [
                    Route::with_api_handler("/v1/health", api_get(health)),
                    Route::with_api_handler("/v1/hello", api_get(hello)),
                ],
            ),
            Route::with_handler("/openapi.json", openapi),
        ])
    }
}

/// An area of the API: a tag in the OpenAPI spec, under which Swagger UI groups its routes.
#[derive(Clone, Copy)]
struct Area {
    name: &'static str,
    description: &'static str,
}

const ACCOUNTS: Area = Area {
    name: "Accounts",
    description: "Logging in, your own account and API tokens, joining by invitation and resetting a password.",
};
const CATEGORIES: Area = Area {
    name: "Categories",
    description: "Categories, the people they're shared with and handing one over to a new owner.",
};
const TASKS: Area = Area {
    name: "Tasks",
    description: "Tasks with their sub-tasks, check-ins and the timer: adding, changing, closing and reopening them, and search.",
};
const LISTS: Area = Area {
    name: "Lists",
    description: "Next up, Whenever, Quick wins and Up for grabs, with the free time, safety margin and pacing behind them.",
};
const STATISTICS: Area = Area {
    name: "Statistics",
    description: "How the work went over time: tasks created and closed, and how many stayed open, by the week or the month.",
};
const HISTORY: Area = Area {
    name: "History",
    description: "What happened to tasks, categories and settings, and who did it.",
};
const NOTIFICATIONS: Area = Area {
    name: "Notifications",
    description: "The notification feed, what to be notified about and the devices push notifications go to.",
};
const WEBHOOKS: Area = Area {
    name: "Webhooks",
    description: "Addresses that are sent each change as it happens.",
};
const ADMIN: Area = Area {
    name: "Admin",
    description: "Accounts and invitations, managed by an admin.",
};
const SYSTEM: Area = Area {
    name: "System",
    description: "Whether the server is up, and its date in a given time zone.",
};

/// Every area, in the order Swagger UI lists them.
const AREAS: [Area; 10] = [
    ACCOUNTS,
    CATEGORIES,
    TASKS,
    LISTS,
    STATISTICS,
    HISTORY,
    NOTIFICATIONS,
    WEBHOOKS,
    ADMIN,
    SYSTEM,
];

/// The routes of one area, tagged with its name.
fn area<const N: usize>(area: Area, routes: [Route; N]) -> Route {
    Route::with_router("", Router::with_urls(routes).api_tags([area.name]))
}

/// Returns the ID of the logged-in user, whether they logged in with a session or a token.
fn user_id(auth: &Auth) -> Result<i64, ApiError> {
    let user = auth.user();
    match user.id() {
        Some(UserId::Int(id)) if user.is_authenticated() => Ok(id),
        _ => Err(ApiError::Unauthenticated),
    }
}

/// The project's clock, given to handlers through Cot's app state.
type ClockState = State<Arc<dyn Clock>>;

async fn health() -> Json<HealthResponse> {
    Json(HealthResponse {
        status: "ok".to_owned(),
    })
}

async fn hello(
    State(clock): ClockState,
    UrlQuery(query): UrlQuery<HelloQuery>,
) -> cot::Result<Json<HelloResponse>> {
    let tz = TimeZone::get(&query.tz).map_err(|_| UnknownTimeZone(query.tz.clone()))?;

    Ok(Json(HelloResponse {
        message: "Hello from eventually".to_owned(),
        today: Days::at_midnight(tz).today(clock.as_ref()),
    }))
}

/// The OpenAPI spec of every API route, generated from the handlers.
async fn openapi(request: Request) -> cot::Result<Response> {
    let mut spec = request.router().as_api();
    "eventually".clone_into(&mut spec.info.title);
    env!("CARGO_PKG_VERSION").clone_into(&mut spec.info.version);
    spec.tags = AREAS
        .iter()
        .map(|area| Tag {
            name: area.name.to_owned(),
            description: Some(area.description.to_owned()),
            ..Tag::default()
        })
        .collect();
    Json(spec).into_response()
}

#[derive(Debug, thiserror::Error)]
#[error("unknown time zone `{0}`")]
struct UnknownTimeZone(String);

impl From<UnknownTimeZone> for cot::Error {
    fn from(error: UnknownTimeZone) -> Self {
        cot::Error::with_status(error, StatusCode::BAD_REQUEST)
    }
}
