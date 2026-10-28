//! One-time links the admin sends (S2): invitations to set up an account, and password resets.
//! There is no email yet, so the admin copies the link and sends it themselves. A link works once,
//! for [`LINK_DAYS`] days; only the hash of its secret is stored.

use cot::auth::Auth;
use cot::auth::db::DatabaseUserCredentials;
use cot::common_types::Password;
use cot::db::{Auto, Database, DatabaseBackend, ForeignKey, LimitedString, Model, query};
use cot::json::Json;
use cot::request::extractors::{Path, State};
use eventually_api as api;
use jiff::{SignedDuration, Timestamp};

use super::ClockState;
use super::responses::{Created, NoContent};
use super::users::admin;
use crate::access::foreign_key_id;
use crate::accounts::{self, NewAccount};
use crate::api::error::ApiError;
use crate::events::{self, Change};
use crate::models::{AccountLink, HASH_LENGTH};

/// How long a link works.
const LINK_DAYS: i64 = 7;

const INVITATION: &str = "invitation";
const PASSWORD_RESET: &str = "password_reset";

/// A new random secret for a link.
fn secret() -> String {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).expect("the OS gives random bytes");
    hex::encode(bytes)
}

/// The hash a link's secret is stored as. The secret is random, so a plain cryptographic hash is
/// enough.
fn hash(secret: &str) -> LimitedString<HASH_LENGTH> {
    LimitedString::new(blake3::hash(secret.as_bytes()).to_hex().as_str())
        .expect("a BLAKE3 hash in hex has 64 characters")
}

fn state(link: &AccountLink, now: Timestamp) -> api::LinkState {
    match link.used {
        Some(_) => api::LinkState::Used,
        None if link.expires <= now => api::LinkState::Expired,
        None => api::LinkState::Pending,
    }
}

fn invitation_view(link: &AccountLink, now: Timestamp) -> api::Invitation {
    api::Invitation {
        id: link.id.expect("stored links have an ID"),
        note: link.note.clone(),
        created: link.created,
        expires: link.expires,
        state: state(link, now),
        user_id: link.user.as_ref().map(foreign_key_id),
    }
}

/// Stores a new link and returns it with its secret.
async fn new_link<DB: DatabaseBackend>(
    db: DB,
    kind: &str,
    user_id: Option<i64>,
    note: Option<String>,
    admin_id: i64,
    now: Timestamp,
) -> cot::Result<(AccountLink, String)> {
    let secret = secret();
    let mut link = AccountLink {
        id: Auto::auto(),
        kind: LimitedString::new(kind).expect("link kinds are short"),
        token_hash: hash(&secret),
        user: user_id.map(|id| ForeignKey::PrimaryKey(Auto::fixed(id))),
        note,
        created_by: admin_id,
        created: now,
        expires: now + SignedDuration::from_hours(24 * LINK_DAYS),
        used: None,
    };
    link.insert(db).await?;
    Ok((link, secret))
}

/// Invites someone to set up an account. Only an admin can do this.
pub(super) async fn create(
    auth: Auth,
    db: Database,
    State(clock): ClockState,
    Json(request): Json<api::NewInvitation>,
) -> cot::Result<Created<api::CreatedInvitation>> {
    let now = clock.now();
    let mut transaction = db.begin().await?;
    let admin_id = admin(&mut transaction, &auth).await?;
    let note = request
        .note
        .map(|note| note.trim().to_owned())
        .filter(|note| !note.is_empty());
    let (link, token) = new_link(&mut transaction, INVITATION, None, note, admin_id, now).await?;
    let invitation = invitation_view(&link, now);
    events::record(
        &mut transaction,
        Some(admin_id),
        now,
        Change::created(
            "invitation.created",
            "invitation",
            invitation.id,
            &invitation,
        ),
    )
    .await?;
    transaction.commit().await?;
    Ok(Created(api::CreatedInvitation { invitation, token }))
}

/// Lists the invitations, the newest first. Only an admin can do this.
pub(super) async fn list(
    auth: Auth,
    db: Database,
    State(clock): ClockState,
) -> cot::Result<Json<Vec<api::Invitation>>> {
    admin(&db, &auth).await?;
    let now = clock.now();
    let kind = LimitedString::new(INVITATION).expect("link kinds are short");
    let mut links = query!(AccountLink, $kind == kind).all(&db).await?;
    links.sort_by_key(|link| std::cmp::Reverse(link.id));
    Ok(Json(
        links
            .iter()
            .map(|link| invitation_view(link, now))
            .collect(),
    ))
}

/// Takes back an invitation that wasn't used yet. Only an admin can do this.
pub(super) async fn revoke(
    auth: Auth,
    db: Database,
    State(clock): ClockState,
    Path(invitation_id): Path<i64>,
) -> cot::Result<NoContent> {
    let now = clock.now();
    let mut transaction = db.begin().await?;
    let admin_id = admin(&mut transaction, &auth).await?;
    let link = query!(AccountLink, $id == invitation_id)
        .get(&mut transaction)
        .await?
        .filter(|link| link.kind.as_str() == INVITATION)
        .ok_or(ApiError::NotFound("invitation"))?;
    if link.used.is_some() {
        return Err(ApiError::conflict("the invitation was already used").into());
    }
    let view = invitation_view(&link, now);
    query!(AccountLink, $id == invitation_id)
        .delete(&mut transaction)
        .await?;
    events::record(
        &mut transaction,
        Some(admin_id),
        now,
        Change::deleted("invitation.revoked", "invitation", invitation_id, &view),
    )
    .await?;
    transaction.commit().await?;
    Ok(NoContent)
}

/// The link of `kind` with this secret, if it still works.
async fn usable<DB: DatabaseBackend>(
    db: DB,
    kind: &str,
    token: &str,
    now: Timestamp,
) -> cot::Result<AccountLink> {
    let what = if kind == INVITATION {
        "invitation"
    } else {
        "password reset"
    };
    let token_hash = hash(token);
    let link = query!(AccountLink, $token_hash == token_hash)
        .get(db)
        .await?
        .filter(|link| link.kind.as_str() == kind)
        .ok_or(ApiError::NotFound(what))?;
    match state(&link, now) {
        api::LinkState::Pending => Ok(link),
        api::LinkState::Used => {
            Err(ApiError::conflict(format!("this {what} was already used")).into())
        }
        api::LinkState::Expired => {
            Err(ApiError::conflict(format!("this {what} has expired")).into())
        }
    }
}

/// Says whether an invitation still works, for the page that sets up the account. Anyone with
/// the link can ask.
pub(super) async fn check(
    db: Database,
    State(clock): ClockState,
    Path(token): Path<String>,
) -> cot::Result<Json<api::InvitationCheck>> {
    let link = usable(&db, INVITATION, &token, clock.now()).await?;
    Ok(Json(api::InvitationCheck {
        expires: link.expires,
    }))
}

/// Sets up an account with an invitation, and logs in as it.
pub(super) async fn join(
    auth: Auth,
    db: Database,
    State(clock): ClockState,
    Path(token): Path<String>,
    Json(request): Json<api::Join>,
) -> cot::Result<Created<api::User>> {
    let now = clock.now();
    let mut transaction = db.begin().await?;
    let mut link = usable(&mut transaction, INVITATION, &token, now).await?;
    let before = invitation_view(&link, now);
    let user = accounts::create_in(
        &mut transaction,
        Some(link.created_by),
        now,
        NewAccount {
            username: &request.username,
            password: &request.password,
            display_name: request.display_name.as_deref(),
            time_zone: request.time_zone.as_deref().unwrap_or("UTC"),
            is_admin: false,
        },
    )
    .await?;
    link.used = Some(now);
    link.user = Some(ForeignKey::PrimaryKey(Auto::fixed(user.id)));
    link.update(&mut transaction).await?;
    events::record(
        &mut transaction,
        Some(user.id),
        now,
        Change::updated(
            "invitation.used",
            "invitation",
            before.id,
            &before,
            &invitation_view(&link, now),
        ),
    )
    .await?;
    transaction.commit().await?;

    log_in(&auth, &request.username, &request.password).await?;
    Ok(Created(user))
}

/// Logs in as the account just set up or given a new password.
async fn log_in(auth: &Auth, username: &str, password: &str) -> cot::Result<()> {
    let credentials =
        DatabaseUserCredentials::new(username.trim().to_owned(), Password::new(password));
    let user = auth
        .authenticate(&credentials)
        .await?
        .ok_or(ApiError::WrongCredentials)?;
    auth.login(user).await?;
    Ok(())
}

/// Makes a link that lets a user set a new password. Only an admin can do this. It replaces any
/// earlier one of the user's that wasn't used.
pub(super) async fn create_reset(
    auth: Auth,
    db: Database,
    State(clock): ClockState,
    Path(user_id): Path<i64>,
) -> cot::Result<Created<api::CreatedPasswordReset>> {
    let now = clock.now();
    let mut transaction = db.begin().await?;
    let admin_id = admin(&mut transaction, &auth).await?;
    accounts::get(&mut transaction, user_id)
        .await
        .map_err(|_| ApiError::NotFound("user"))?;
    let kind = LimitedString::new(PASSWORD_RESET).expect("link kinds are short");
    for earlier in query!(AccountLink, $kind == kind)
        .all(&mut transaction)
        .await?
        .into_iter()
        .filter(|link| {
            link.used.is_none() && link.user.as_ref().map(foreign_key_id) == Some(user_id)
        })
    {
        let id = earlier.id;
        query!(AccountLink, $id == id)
            .delete(&mut transaction)
            .await?;
    }
    let (link, token) = new_link(
        &mut transaction,
        PASSWORD_RESET,
        Some(user_id),
        None,
        admin_id,
        now,
    )
    .await?;
    let reset = api::CreatedPasswordReset {
        user_id,
        expires: link.expires,
        token,
    };
    events::record(
        &mut transaction,
        Some(admin_id),
        now,
        Change::created(
            "user.password_reset_created",
            "user",
            user_id,
            &serde_json::json!({ "user_id": user_id, "expires": link.expires }),
        ),
    )
    .await?;
    transaction.commit().await?;
    Ok(Created(reset))
}

/// Says whose password a reset link is for and whether it still works. Anyone with the link can
/// ask.
pub(super) async fn check_reset(
    db: Database,
    State(clock): ClockState,
    Path(token): Path<String>,
) -> cot::Result<Json<api::PasswordResetCheck>> {
    let link = usable(&db, PASSWORD_RESET, &token, clock.now()).await?;
    let user_id = link
        .user
        .as_ref()
        .map(foreign_key_id)
        .expect("resets have a user");
    let (user, _) = accounts::get(&db, user_id).await?;
    Ok(Json(api::PasswordResetCheck {
        username: user.username().to_owned(),
        expires: link.expires,
    }))
}

/// Sets a new password with a reset link, which logs the user out of every session, and logs in.
pub(super) async fn reset(
    auth: Auth,
    db: Database,
    State(clock): ClockState,
    Path(token): Path<String>,
    Json(request): Json<api::NewPassword>,
) -> cot::Result<Json<api::User>> {
    if request.password.is_empty() {
        return Err(ApiError::invalid("the password can't be empty").into());
    }
    let now = clock.now();
    let mut transaction = db.begin().await?;
    let mut link = usable(&mut transaction, PASSWORD_RESET, &token, now).await?;
    let user_id = link
        .user
        .as_ref()
        .map(foreign_key_id)
        .expect("resets have a user");
    let (mut user, profile) = accounts::get(&mut transaction, user_id).await?;
    if !profile.active {
        return Err(ApiError::conflict("the account is deactivated").into());
    }
    user.set_password(&Password::new(&request.password));
    user.update(&mut transaction).await?;
    link.used = Some(now);
    link.update(&mut transaction).await?;
    events::record(
        &mut transaction,
        Some(user_id),
        now,
        Change::updated(
            "user.password_reset",
            "user",
            user_id,
            &serde_json::json!({ "user_id": user_id }),
            &serde_json::json!({ "user_id": user_id }),
        ),
    )
    .await?;
    let view = accounts::view(&user, &profile);
    transaction.commit().await?;

    log_in(&auth, user.username(), &request.password).await?;
    Ok(Json(view))
}
