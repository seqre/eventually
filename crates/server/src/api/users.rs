//! Accounts, created by the admin (S2).

use cot::auth::Auth;
use cot::db::Database;
use cot::json::Json;
use cot::request::extractors::State;
use eventually_api as api;

use super::responses::Created;
use super::{ClockState, user_id};
use crate::accounts::{self, NewAccount};
use crate::api::error::ApiError;

/// Creates an account. Only the admin can do this.
pub(super) async fn create(
    auth: Auth,
    db: Database,
    State(clock): ClockState,
    Json(request): Json<api::NewUser>,
) -> cot::Result<Created<api::User>> {
    let admin_id = user_id(&auth)?;
    let (_, profile) = accounts::get(&db, admin_id).await?;
    if !profile.is_admin {
        return Err(ApiError::AdminOnly.into());
    }

    let user = accounts::create(
        &db,
        Some(admin_id),
        clock.now(),
        NewAccount {
            username: &request.username,
            password: &request.password,
            time_zone: request.time_zone.as_deref().unwrap_or("UTC"),
            is_admin: false,
        },
    )
    .await?;
    Ok(Created(user))
}
