//! User accounts: creating them with their profile and Inbox, and the first admin (S1, S2).

use cot::auth::db::DatabaseUser;
use cot::db::{Auto, Database, DatabaseBackend, ForeignKey, LimitedString, Model, query};
use eventually_api as api;
use eventually_core::Clock;
use eventually_core::effort::hours_from_minutes;
use eventually_core::pacing::Limits;
use jiff::Timestamp;
use jiff::civil::Date;
use jiff::tz::TimeZone;
use tracing::{info, warn};

use crate::api::error::ApiError;
use crate::config::AdminAccount;
use crate::events::{self, Change};
use crate::models::{Category, MAX_TIME_ZONE_LENGTH, Profile};

/// The name of every user's Inbox (C2).
pub(crate) const INBOX_NAME: &str = "Inbox";

/// An account to create.
#[derive(Debug)]
pub(crate) struct NewAccount<'a> {
    pub(crate) username: &'a str,
    pub(crate) password: &'a str,
    pub(crate) time_zone: &'a str,
    pub(crate) is_admin: bool,
}

/// Creates a user with their profile and Inbox, in one transaction with the events.
///
/// `actor` is the admin creating the account, or `None` when the server creates the first admin.
///
/// # Errors
///
/// Returns an error if the username is taken or empty, the time zone is unknown, or the account
/// can't be stored.
pub(crate) async fn create(
    db: &Database,
    actor: Option<i64>,
    now: Timestamp,
    account: NewAccount<'_>,
) -> cot::Result<api::User> {
    let username = account.username.trim();
    if username.is_empty() {
        return Err(ApiError::invalid("the username can't be empty").into());
    }
    if account.password.is_empty() {
        return Err(ApiError::invalid("the password can't be empty").into());
    }
    let time_zone = time_zone(account.time_zone)?;

    let mut transaction = db.begin().await?;
    if DatabaseUser::get_by_username(&mut transaction, username)
        .await?
        .is_some()
    {
        return Err(ApiError::conflict(format!("the username `{username}` is taken")).into());
    }

    // Cot reports its errors here as authentication failures (401), but they're server errors
    let user = DatabaseUser::create_user(&mut transaction, username, account.password)
        .await
        .map_err(cot::Error::internal)?;
    let mut profile = Profile {
        id: Auto::auto(),
        user: ForeignKey::from(&user),
        time_zone,
        is_admin: account.is_admin,
        quick_wins: false,
        quick_win_limit: 30,
        margin_soft_deadlines: false,
        pacing_tight_percent: 80,
        stalled_minutes: 480,
        stalled_days: 7,
    };
    profile.insert(&mut transaction).await?;
    let mut inbox = Category {
        id: Auto::auto(),
        owner: ForeignKey::from(&user),
        parent: None,
        name: INBOX_NAME.to_owned(),
        is_inbox: true,
        created: now,
    };
    inbox.insert(&mut transaction).await?;

    let user_view = view(&user, &profile);
    events::record(
        &mut transaction,
        actor,
        now,
        Change::created("user.created", "user", user.id(), &user_view),
    )
    .await?;
    events::record(
        &mut transaction,
        actor,
        now,
        Change::created(
            "category.created",
            "category",
            inbox.id.expect("the Inbox was just stored"),
            &crate::api::categories::view(&inbox),
        ),
    )
    .await?;
    transaction.commit().await?;

    Ok(user_view)
}

/// Returns the user with the given ID and their profile.
///
/// # Errors
///
/// Returns an error if the user doesn't exist or can't be read.
pub(crate) async fn get<DB: DatabaseBackend>(
    mut db: DB,
    user_id: i64,
) -> cot::Result<(DatabaseUser, Profile)> {
    let user = DatabaseUser::get_by_id(&mut db, user_id)
        .await?
        .ok_or(ApiError::Unauthenticated)?;
    let user_key = ForeignKey::<DatabaseUser>::from(&user);
    let profile = query!(Profile, $user == user_key)
        .get(&mut db)
        .await?
        .ok_or(ApiError::Unauthenticated)?;
    Ok((user, profile))
}

/// Today's date in the user's time zone (S8).
pub(crate) fn today(profile: &Profile, clock: &dyn Clock) -> Date {
    eventually_core::today(clock, &time_zone_of(profile))
}

/// The API representation of a user.
pub(crate) fn view(user: &DatabaseUser, profile: &Profile) -> api::User {
    api::User {
        id: user.id(),
        username: user.username().to_owned(),
        time_zone: profile.time_zone.to_string(),
        is_admin: profile.is_admin,
        quick_wins: profile.quick_wins,
        quick_win_limit: hours_from_minutes(profile.quick_win_limit),
        pacing_limits: api::PacingLimits {
            tight_percent: u32::try_from(profile.pacing_tight_percent).unwrap_or(80),
            stalled_effort: hours_from_minutes(profile.stalled_minutes),
            stalled_days: u32::try_from(profile.stalled_days).unwrap_or(7),
        },
    }
}

/// The user's limits for pacing nudges (F5).
pub(crate) fn pacing_limits(profile: &Profile) -> Limits {
    Limits {
        tight_percent: u32::try_from(profile.pacing_tight_percent).unwrap_or(80),
        stalled_effort: profile.stalled_minutes,
        stalled_days: profile.stalled_days,
    }
}

/// The user's time zone (S8).
pub(crate) fn time_zone_of(profile: &Profile) -> TimeZone {
    TimeZone::get(profile.time_zone.as_str()).unwrap_or(TimeZone::UTC)
}

/// Checks that `name` is a known IANA time zone.
///
/// # Errors
///
/// Returns a "bad request" error if it isn't.
pub(crate) fn time_zone(name: &str) -> cot::Result<LimitedString<MAX_TIME_ZONE_LENGTH>> {
    let unknown = || ApiError::invalid(format!("unknown time zone `{name}`"));
    TimeZone::get(name).map_err(|_| unknown())?;
    Ok(LimitedString::new(name).map_err(|_| unknown())?)
}

/// Creates the first admin account on a fresh install (S2), if there is no admin yet.
///
/// Returns whether an account was created.
///
/// # Errors
///
/// Returns an error if the account can't be created.
pub(crate) async fn ensure_admin(
    db: &Database,
    credentials: Option<&AdminAccount>,
    now: Timestamp,
) -> cot::Result<bool> {
    let has_admin = query!(Profile, $is_admin == true).exists(db).await?;
    if has_admin {
        return Ok(false);
    }
    let Some(credentials) = credentials else {
        warn!(
            "there is no admin account yet: set EVENTUALLY_ADMIN_USERNAME and \
             EVENTUALLY_ADMIN_PASSWORD to create one"
        );
        return Ok(false);
    };

    create(
        db,
        None,
        now,
        NewAccount {
            username: &credentials.username,
            password: &credentials.password,
            time_zone: "UTC",
            is_admin: true,
        },
    )
    .await?;
    info!(username = credentials.username, "created the admin account");
    Ok(true)
}
