//! Logging in and out, also automatically (S9), the user's own settings and their API tokens (A2,
//! S8).

use cot::auth::Auth;
use cot::auth::db::{DatabaseUser, DatabaseUserCredentials, DatabaseUserToken};
use cot::common_types::Password;
use cot::db::{Database, Model};
use cot::http::header;
use cot::json::Json;
use cot::openapi::NoApi;
use cot::request::RequestHead;
use cot::request::extractors::{Path, State};
use eventually_api as api;
use eventually_core::effort::minutes_from_hours;

use super::responses::{Created, NoContent, WithCookie};
use super::{ClockState, user_id};
use crate::accounts::{self, AutoLogin};
use crate::api::error::ApiError;
use crate::events::{self, Change};
use crate::models::Profile;

/// The longest token name Cot stores.
const MAX_TOKEN_NAME_LENGTH: usize = 255;

/// Logs in with a username and password, starting a session.
pub(super) async fn login(
    auth: Auth,
    db: Database,
    Json(request): Json<api::LoginRequest>,
) -> cot::Result<Json<api::User>> {
    let credentials =
        DatabaseUserCredentials::new(request.username, Password::new(request.password));
    let user = auth
        .authenticate(&credentials)
        .await?
        .ok_or(ApiError::WrongCredentials)?;
    let id = user_id_of(&*user)?;
    auth.login(user).await?;

    let (user, profile) = accounts::get(&db, id).await?;
    Ok(Json(accounts::view(&user, &profile)))
}

fn user_id_of(user: &(dyn cot::auth::User + Send + Sync)) -> Result<i64, ApiError> {
    match user.id() {
        Some(cot::auth::UserId::Int(id)) => Ok(id),
        _ => Err(ApiError::WrongCredentials),
    }
}

/// Logs out, ending the session. When the server logs browsers in automatically, this browser
/// stops being logged in that way until it asks for it with `POST /api/v1/session/auto` (S9).
pub(super) async fn logout(
    auth: Auth,
    State(auto_login): State<AutoLogin>,
) -> cot::Result<WithCookie<NoContent>> {
    auth.logout().await?;
    let marker = auto_login.0.is_some().then_some(LOGGED_OUT);
    Ok(WithCookie(NoContent, marker))
}

/// The cookie that keeps a browser on the login screen after someone logged out in it, while the
/// server logs browsers in automatically (S9). It isn't a secret: it only spares the person a
/// login they didn't ask for.
const LOGGED_OUT_COOKIE: &str = "eventually_logged_out";
const LOGGED_OUT: &str =
    "eventually_logged_out=1; Path=/api; Max-Age=31536000; HttpOnly; SameSite=Strict";
const NOT_LOGGED_OUT: &str =
    "eventually_logged_out=; Path=/api; Max-Age=0; HttpOnly; SameSite=Strict";

/// Says who browsers are logged in as without the login screen, and whether someone logged out in
/// this browser (S9). Answers 404 when automatic login is off.
pub(super) async fn auto_login_check(
    db: Database,
    State(auto_login): State<AutoLogin>,
    NoApi(head): NoApi<RequestHead>,
) -> cot::Result<Json<api::AutoLogin>> {
    let (user, profile) = auto_login
        .account(&db)
        .await?
        .ok_or(ApiError::NoAutoLogin)?;
    Ok(Json(api::AutoLogin {
        display_name: accounts::display_name(&user, &profile),
        logged_out: logged_out(&head),
    }))
}

/// Logs in as the user the server logs browsers in as without the login screen (S9), starting a
/// session, and lets this browser log in that way again after someone logged out in it. A browser
/// that is logged in already stays logged in as whoever it is. Answers 404 when automatic login
/// is off, and 403 to a request another site's page sends.
pub(super) async fn auto_login(
    auth: Auth,
    db: Database,
    State(auto_login): State<AutoLogin>,
    NoApi(head): NoApi<RequestHead>,
) -> cot::Result<WithCookie<Json<api::User>>> {
    let (user, _) = auto_login
        .account(&db)
        .await?
        .ok_or(ApiError::NoAutoLogin)?;
    if !same_origin(&head) {
        return Err(ApiError::CrossSite.into());
    }
    let id = if let Ok(id) = user_id(&auth) {
        id
    } else {
        let id = user.id();
        auth.login(Box::new(user)).await?;
        id
    };

    let (user, profile) = accounts::get(&db, id).await?;
    let marker = logged_out(&head).then_some(NOT_LOGGED_OUT);
    Ok(WithCookie(Json(accounts::view(&user, &profile)), marker))
}

/// Whether the browser has the cookie saying someone logged out in it.
fn logged_out(head: &RequestHead) -> bool {
    head.headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(';'))
        .filter_map(|cookie| cookie.trim().split_once('='))
        .any(|(name, value)| name == LOGGED_OUT_COOKIE && !value.is_empty())
}

/// Whether the request comes from this server's own pages, or from a program rather than a
/// browser, so another site can't log a visitor in behind their back. Browsers say where a request
/// comes from in `Sec-Fetch-Site`, and older ones at least in `Origin`, which must then name the
/// host the request went to.
fn same_origin(head: &RequestHead) -> bool {
    if let Some(site) = head.headers.get("sec-fetch-site") {
        return matches!(site.as_bytes(), b"same-origin" | b"none");
    }
    let Some(origin) = head.headers.get(header::ORIGIN) else {
        return true;
    };
    let origin = origin
        .to_str()
        .ok()
        .and_then(|origin| origin.split_once("://"))
        .map(|(_, authority)| authority);
    let host = head
        .headers
        .get(header::HOST)
        .and_then(|host| host.to_str().ok())
        .or_else(|| head.uri.authority().map(cot::http::uri::Authority::as_str));
    origin.is_some_and(|origin| Some(origin) == host)
}

/// Returns the logged-in user.
pub(super) async fn me(auth: Auth, db: Database) -> cot::Result<Json<api::User>> {
    let (user, profile) = accounts::get(&db, user_id(&auth)?).await?;
    Ok(Json(accounts::view(&user, &profile)))
}

/// Changes the logged-in user's settings: the name others see, their time zone and the hour their
/// day ends (S8) and Quick wins (P12).
pub(super) async fn update_me(
    auth: Auth,
    db: Database,
    State(clock): ClockState,
    Json(request): Json<api::UpdateProfile>,
) -> cot::Result<Json<api::User>> {
    let id = user_id(&auth)?;
    let mut transaction = db.begin().await?;
    let (user, mut profile) = accounts::get(&mut transaction, id).await?;
    let before = accounts::view(&user, &profile);

    if let Some(name) = &request.display_name {
        name.trim().clone_into(&mut profile.display_name);
    }
    if let Some(time_zone) = &request.time_zone {
        profile.time_zone = accounts::time_zone(time_zone)?;
    }
    if let Some(hour) = request.day_end {
        profile.day_end = accounts::day_end(hour)?;
    }
    if let Some(quick_wins) = request.quick_wins {
        profile.quick_wins = quick_wins;
    }
    if let Some(limit) = request.quick_win_limit {
        profile.quick_win_limit = match minutes_from_hours(limit) {
            Some(minutes) if minutes > 0 => minutes,
            _ => {
                return Err(ApiError::invalid(
                    "the quick win limit is given in hours, at least a minute",
                )
                .into());
            }
        };
    }
    if let Some(limits) = request.pacing_limits {
        set_pacing_limits(&mut profile, limits)?;
    }
    profile.update(&mut transaction).await?;

    let after = accounts::view(&user, &profile);
    if after != before {
        events::record(
            &mut transaction,
            Some(id),
            clock.now(),
            Change::updated("user.updated", "user", id, &before, &after),
        )
        .await?;
    }
    transaction.commit().await?;
    Ok(Json(after))
}

/// Sets the user's limits for pacing nudges and how small a plan splits a task (F5, F6, F9).
fn set_pacing_limits(profile: &mut Profile, limits: api::PacingLimits) -> Result<(), ApiError> {
    if !(1..=100).contains(&limits.tight_percent) {
        return Err(ApiError::invalid(
            "the tight limit is a percentage of the free time, from 1 to 100",
        ));
    }
    if limits.stalled_days == 0 {
        return Err(ApiError::invalid("a task can stall after 1 day or more"));
    }
    profile.pacing_tight_percent = i64::from(limits.tight_percent);
    profile.stalled_minutes = minutes_from_hours(limits.stalled_effort)
        .ok_or_else(|| ApiError::invalid("the stalled effort is given in hours, from 0"))?;
    profile.stalled_days = i64::from(limits.stalled_days);
    profile.recurring_pacing_minutes = minutes_from_hours(limits.recurring_effort)
        .ok_or_else(|| ApiError::invalid("the recurring effort is given in hours, from 0"))?;
    profile.pacing_min_part_minutes = minutes_from_hours(limits.min_part)
        .ok_or_else(|| ApiError::invalid("the smallest part is given in hours, from 0"))?;
    Ok(())
}

/// Lists the logged-in user's API tokens.
pub(super) async fn tokens(auth: Auth, db: Database) -> cot::Result<Json<Vec<api::Token>>> {
    let user = database_user(&db, &auth).await?;
    let tokens = DatabaseUserToken::get_for_user(&db, &user).await?;
    Ok(Json(tokens.iter().map(token_view).collect()))
}

/// Creates an API token for the logged-in user. The secret is in the response only.
pub(super) async fn create_token(
    auth: Auth,
    db: Database,
    State(clock): ClockState,
    Json(request): Json<api::NewToken>,
) -> cot::Result<Created<api::CreatedToken>> {
    let name = request.name.trim();
    if name.is_empty() || name.chars().count() > MAX_TOKEN_NAME_LENGTH {
        return Err(ApiError::invalid(format!(
            "the token name must have 1 to {MAX_TOKEN_NAME_LENGTH} characters"
        ))
        .into());
    }
    let user = database_user(&db, &auth).await?;

    let mut transaction = db.begin().await?;
    let (token, secret) = DatabaseUserToken::create(&mut transaction, &user, name)
        .await
        .map_err(cot::Error::internal)?;
    let view = token_view(&token);
    events::record(
        &mut transaction,
        Some(user.id()),
        clock.now(),
        Change::created("token.created", "token", token.id(), &view),
    )
    .await?;
    transaction.commit().await?;

    Ok(Created(api::CreatedToken {
        token: view,
        secret: secret.into_string(),
    }))
}

/// Deletes one of the logged-in user's API tokens, so it stops working.
pub(super) async fn delete_token(
    auth: Auth,
    db: Database,
    State(clock): ClockState,
    Path(token_id): Path<i64>,
) -> cot::Result<NoContent> {
    let user = database_user(&db, &auth).await?;

    let mut transaction = db.begin().await?;
    let token = DatabaseUserToken::get_for_user(&mut transaction, &user)
        .await?
        .into_iter()
        .find(|token| token.id() == token_id)
        .ok_or(ApiError::NotFound("token"))?;
    let view = token_view(&token);
    token.delete(&mut transaction).await?;
    events::record(
        &mut transaction,
        Some(user.id()),
        clock.now(),
        Change::deleted("token.deleted", "token", token_id, &view),
    )
    .await?;
    transaction.commit().await?;

    Ok(NoContent)
}

async fn database_user(db: &Database, auth: &Auth) -> cot::Result<DatabaseUser> {
    let (user, _) = accounts::get(db, user_id(auth)?).await?;
    Ok(user)
}

fn token_view(token: &DatabaseUserToken) -> api::Token {
    let created = jiff::Timestamp::from_microsecond(token.created().timestamp_micros())
        .expect("token creation times are within range");
    api::Token {
        id: token.id(),
        name: token.name().to_owned(),
        created,
    }
}
