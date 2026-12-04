//! User accounts: creating them with their profile and Inbox, and the first admin (S1, S2).

use std::any::Any;

use async_trait::async_trait;
use cot::auth::db::{DatabaseUser, DatabaseUserBackend};
use cot::auth::{AuthBackend, AuthError, BearerToken, User, UserId};
use cot::db::{Auto, Database, DatabaseBackend, ForeignKey, LimitedString, Model, query};
use eventually_api as api;
use eventually_core::effort::hours_from_minutes;
use eventually_core::pacing::Limits;
use eventually_core::{Clock, Days};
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
    /// The name others see; the username when `None` or empty.
    pub(crate) display_name: Option<&'a str>,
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
    let mut transaction = db.begin().await?;
    let user = create_in(&mut transaction, actor, now, account).await?;
    transaction.commit().await?;
    Ok(user)
}

/// Creates a user like [`create`], as part of a larger change.
///
/// # Errors
///
/// As [`create`].
pub(crate) async fn create_in<DB: DatabaseBackend>(
    mut transaction: DB,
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
    let display_name = account.display_name.map_or("", str::trim).to_owned();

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
        day_end: 0,
        is_admin: account.is_admin,
        display_name,
        active: true,
        quick_wins: false,
        quick_win_limit: 30,
        margin_soft_deadlines: false,
        margin_recurring: false,
        pacing_tight_percent: 80,
        stalled_minutes: 480,
        stalled_days: 7,
        recurring_pacing_minutes: 240,
        pacing_min_part_minutes: 30,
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
    crate::notifications::settings::start(&mut transaction, user.id(), now).await?;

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
            &crate::api::categories::private_view(&inbox),
        ),
    )
    .await?;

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

/// Today's date for the user, in their time zone and with the hour their day ends (S8).
pub(crate) fn today(profile: &Profile, clock: &dyn Clock) -> Date {
    days_of(profile).today(clock)
}

/// The moment something the user did on `day` is stamped with: now for today, and the same time
/// of day on an earlier day, so it counts for that day (S8). A day still to come is refused.
pub(crate) fn moment_on(
    profile: &Profile,
    clock: &dyn Clock,
    day: Date,
) -> Result<Timestamp, ApiError> {
    days_of(profile)
        .moment_on(day, clock.now())
        .ok_or_else(|| ApiError::invalid("the day can't be in the future"))
}

/// The name others see: the one the user chose, or else their username.
pub(crate) fn display_name(user: &DatabaseUser, profile: &Profile) -> String {
    if profile.display_name.is_empty() {
        user.username().to_owned()
    } else {
        profile.display_name.clone()
    }
}

/// The API representation of an account, as the admin manages it.
pub(crate) fn account_view(user: &DatabaseUser, profile: &Profile) -> api::Account {
    api::Account {
        id: user.id(),
        username: user.username().to_owned(),
        display_name: display_name(user, profile),
        is_admin: profile.is_admin,
        active: profile.active,
    }
}

/// The API representation of a user.
pub(crate) fn view(user: &DatabaseUser, profile: &Profile) -> api::User {
    api::User {
        id: user.id(),
        username: user.username().to_owned(),
        display_name: display_name(user, profile),
        time_zone: profile.time_zone.to_string(),
        day_end: u8::try_from(profile.day_end).unwrap_or(0),
        is_admin: profile.is_admin,
        quick_wins: profile.quick_wins,
        quick_win_limit: hours_from_minutes(profile.quick_win_limit),
        pacing_limits: api::PacingLimits {
            tight_percent: u32::try_from(profile.pacing_tight_percent).unwrap_or(80),
            stalled_effort: hours_from_minutes(profile.stalled_minutes),
            stalled_days: u32::try_from(profile.stalled_days).unwrap_or(7),
            recurring_effort: hours_from_minutes(profile.recurring_pacing_minutes),
            min_part: hours_from_minutes(profile.pacing_min_part_minutes),
        },
    }
}

/// The user's limits for pacing nudges and how small a plan splits a task (F5, F9).
pub(crate) fn pacing_limits(profile: &Profile) -> Limits {
    Limits {
        tight_percent: u32::try_from(profile.pacing_tight_percent).unwrap_or(80),
        stalled_effort: profile.stalled_minutes,
        stalled_days: profile.stalled_days,
        recurring_effort: profile.recurring_pacing_minutes,
        min_part: profile.pacing_min_part_minutes,
    }
}

/// The user's time zone (S8).
pub(crate) fn time_zone_of(profile: &Profile) -> TimeZone {
    TimeZone::get(profile.time_zone.as_str()).unwrap_or(TimeZone::UTC)
}

/// How the user's time divides into days: their time zone and the hour their day ends (S8).
pub(crate) fn days_of(profile: &Profile) -> Days {
    Days::new(
        time_zone_of(profile),
        i8::try_from(profile.day_end).unwrap_or(0),
    )
}

/// Checks that `hour` is one a day can end at: from 0 for midnight to 6.
///
/// # Errors
///
/// Returns a "bad request" error if it isn't.
pub(crate) fn day_end(hour: u8) -> Result<i64, ApiError> {
    if i8::try_from(hour).is_ok_and(|hour| hour <= Days::LATEST_END) {
        Ok(i64::from(hour))
    } else {
        Err(ApiError::invalid(format!(
            "a day ends at an hour from 0 (midnight) to {}",
            Days::LATEST_END
        )))
    }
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
            display_name: None,
            time_zone: "UTC",
            is_admin: true,
        },
    )
    .await?;
    info!(username = credentials.username, "created the admin account");
    Ok(true)
}

/// The username of the user browsers log in as without the login screen, when the server is set
/// up that way (S9); kept in the app state.
#[derive(Debug, Clone)]
pub(crate) struct AutoLogin(pub(crate) Option<String>);

impl AutoLogin {
    /// The user browsers log in as automatically, with their profile: `None` when automatic
    /// login is off, or their account is gone or deactivated.
    ///
    /// # Errors
    ///
    /// Returns an error if the account can't be read.
    pub(crate) async fn account(
        &self,
        db: &Database,
    ) -> cot::Result<Option<(DatabaseUser, Profile)>> {
        let account = self.any_account(db).await?;
        Ok(account.filter(|(_, profile)| profile.active))
    }

    /// The account like [`Self::account`], deactivated or not.
    async fn any_account(&self, db: &Database) -> cot::Result<Option<(DatabaseUser, Profile)>> {
        let Some(username) = &self.0 else {
            return Ok(None);
        };
        let Some(user) = DatabaseUser::get_by_username(db, username).await? else {
            return Ok(None);
        };
        Ok(Some(get(db, user.id()).await?))
    }
}

/// Checks on startup that the user browsers log in as automatically has an account (S9), and says
/// in the log that anyone who reaches the server is logged in as them.
///
/// # Errors
///
/// Returns an error if there is no user with that username.
pub(crate) async fn check_auto_login(db: &Database, username: &str) -> cot::Result<()> {
    let Some((_, profile)) = AutoLogin(Some(username.to_owned())).any_account(db).await? else {
        return Err(cot::Error::internal(UnknownAutoLoginUser(
            username.to_owned(),
        )));
    };
    if profile.active {
        warn!(
            username,
            "automatic login is on: browsers that reach the server are logged in as this user"
        );
    } else {
        warn!(
            username,
            "automatic login is off while this user's account is deactivated"
        );
    }
    Ok(())
}

#[derive(Debug, thiserror::Error)]
#[error("EVENTUALLY_AUTO_LOGIN_USER names `{0}`, but there is no user with that username")]
struct UnknownAutoLoginUser(String);

/// Cot's database users, without the deactivated ones (S2): a deactivated user can't log in, and
/// their sessions and API tokens stop working until their account is reactivated.
pub(crate) struct ActiveUsers {
    users: DatabaseUserBackend,
    db: Database,
}

impl ActiveUsers {
    pub(crate) fn new(db: Database) -> Self {
        Self {
            users: DatabaseUserBackend::new(db.clone()),
            db,
        }
    }

    async fn active(
        &self,
        user: Option<Box<dyn User + Send + Sync>>,
    ) -> Result<Option<Box<dyn User + Send + Sync>>, AuthError> {
        let Some(user) = user else {
            return Ok(None);
        };
        let Some(UserId::Int(id)) = user.id() else {
            return Ok(None);
        };
        let key = ForeignKey::<DatabaseUser>::PrimaryKey(Auto::fixed(id));
        let active = query!(Profile, $user == key)
            .get(&self.db)
            .await
            .map_err(AuthError::backend_error)?
            .is_some_and(|profile| profile.active);
        Ok(active.then_some(user))
    }
}

#[async_trait]
impl AuthBackend for ActiveUsers {
    async fn authenticate(
        &self,
        credentials: &(dyn Any + Send + Sync),
    ) -> Result<Option<Box<dyn User + Send + Sync>>, AuthError> {
        let user = self.users.authenticate(credentials).await?;
        self.active(user).await
    }

    async fn get_by_id(
        &self,
        id: UserId,
    ) -> Result<Option<Box<dyn User + Send + Sync>>, AuthError> {
        let user = self.users.get_by_id(id).await?;
        self.active(user).await
    }

    async fn get_by_token(
        &self,
        token: &BearerToken,
    ) -> Result<Option<Box<dyn User + Send + Sync>>, AuthError> {
        let user = self.users.get_by_token(token).await?;
        self.active(user).await
    }
}
