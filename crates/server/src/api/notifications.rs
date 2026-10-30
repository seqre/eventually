//! Notification settings, the choices for each shared category, the notification feed and browser
//! push (N1–N5).

use cot::auth::Auth;
use cot::db::{Auto, Database, DatabaseBackend, ForeignKey, Model, query};
use cot::json::Json;
use cot::request::extractors::{Path, State, UrlQuery};
use eventually_api as api;
use jiff::Timestamp;

use super::responses::NoContent;
use super::{ClockState, user_id};
use crate::access::{self, Sharing, foreign_key_id};
use crate::api::error::ApiError;
use crate::events::{self, Change};
use crate::models::{Category, CategoryNotification, PushDevice};
use crate::notifications::settings::{self, Choices, Settings};
use crate::notifications::{digest, push, user_key};

/// Returns the user's notification settings (N2, N3).
pub(super) async fn settings(
    auth: Auth,
    db: Database,
) -> cot::Result<Json<api::NotificationSettings>> {
    let user_id = user_id(&auth)?;
    let (_, settings) = settings::load(&db, user_id).await?;
    Ok(Json(settings.view()))
}

/// Replaces the user's notification settings.
pub(super) async fn set_settings(
    auth: Auth,
    db: Database,
    State(clock): ClockState,
    Json(request): Json<api::NotificationSettings>,
) -> cot::Result<Json<api::NotificationSettings>> {
    let user_id = user_id(&auth)?;
    let new = Settings::of_view(&request)?;

    let mut transaction = db.begin().await?;
    let (stored, old) = settings::load(&mut transaction, user_id).await?;
    let mut updated = new.to_stored(user_id, stored.as_ref());
    if stored.is_none() {
        updated.last_digest = Some(clock.now());
    }
    updated.save(&mut transaction).await?;
    if new != old {
        events::record(
            &mut transaction,
            Some(user_id),
            clock.now(),
            Change::updated(
                "notification_settings.updated",
                "notification_settings",
                user_id,
                &old.view(),
                &new.view(),
            ),
        )
        .await?;
    }
    transaction.commit().await?;
    Ok(Json(new.view()))
}

/// Returns what notifies the user about a shared category (N5).
pub(super) async fn category(
    auth: Auth,
    db: Database,
    Path(category_id): Path<i64>,
) -> cot::Result<Json<api::CategoryNotifications>> {
    let user_id = user_id(&auth)?;
    let category = access::category(&db, user_id, category_id).await?;
    let sharing = shared(&db, &category, category_id).await?;
    let choices = Choices::load(&db, user_id).await?;
    Ok(Json(category_view(&choices, &sharing, category_id)))
}

/// Sets what notifies the user about a shared category and the categories in it without choices
/// of their own.
pub(super) async fn set_category(
    auth: Auth,
    db: Database,
    State(clock): ClockState,
    Path(category_id): Path<i64>,
    Json(request): Json<api::NotificationChoices>,
) -> cot::Result<Json<api::CategoryNotifications>> {
    let user_id = user_id(&auth)?;
    let mut transaction = db.begin().await?;
    let category = access::category(&mut transaction, user_id, category_id).await?;
    let sharing = shared(&mut transaction, &category, category_id).await?;
    let choices = Choices::load(&mut transaction, user_id).await?;
    let before = category_view(&choices, &sharing, category_id);
    let mut stored = CategoryNotification {
        id: choices
            .own(category_id)
            .map_or_else(Auto::auto, |stored| stored.id),
        user: user_key(user_id),
        category: ForeignKey::PrimaryKey(Auto::fixed(category_id)),
        muted: request.muted,
        new_task: request.new_task,
        assigned: request.assigned,
        completed: request.completed,
        up_for_grabs: request.up_for_grabs,
    };
    stored.save(&mut transaction).await?;
    let after = category_view(
        &Choices::load(&mut transaction, user_id).await?,
        &sharing,
        category_id,
    );
    record_choices(&mut transaction, user_id, clock.now(), &before, &after).await?;
    transaction.commit().await?;
    Ok(Json(after))
}

/// Removes the user's choices from a shared category, so those of the category it is in, or the
/// defaults, apply again.
pub(super) async fn reset_category(
    auth: Auth,
    db: Database,
    State(clock): ClockState,
    Path(category_id): Path<i64>,
) -> cot::Result<Json<api::CategoryNotifications>> {
    let user_id = user_id(&auth)?;
    let mut transaction = db.begin().await?;
    let category = access::category(&mut transaction, user_id, category_id).await?;
    let sharing = shared(&mut transaction, &category, category_id).await?;
    let choices = Choices::load(&mut transaction, user_id).await?;
    let before = category_view(&choices, &sharing, category_id);
    if let Some(stored) = choices.own(category_id) {
        query!(CategoryNotification, $id == stored.id)
            .delete(&mut transaction)
            .await?;
    }
    let after = category_view(
        &Choices::load(&mut transaction, user_id).await?,
        &sharing,
        category_id,
    );
    record_choices(&mut transaction, user_id, clock.now(), &before, &after).await?;
    transaction.commit().await?;
    Ok(Json(after))
}

/// The sharing around a category, which must be shared: a private category notifies no one but
/// its owner, about their own tasks.
async fn shared<DB: DatabaseBackend>(
    db: DB,
    category: &Category,
    category_id: i64,
) -> cot::Result<Sharing> {
    let sharing = Sharing::around(db, category).await?;
    if !sharing.is_shared(category_id) {
        return Err(ApiError::invalid("only shared categories have notification choices").into());
    }
    Ok(sharing)
}

fn category_view(
    choices: &Choices,
    sharing: &Sharing,
    category_id: i64,
) -> api::CategoryNotifications {
    let (choices, inherited) = choices.of(sharing, category_id);
    api::CategoryNotifications {
        category_id,
        choices,
        inherited,
    }
}

async fn record_choices<DB: DatabaseBackend>(
    db: DB,
    user_id: i64,
    now: Timestamp,
    before: &api::CategoryNotifications,
    after: &api::CategoryNotifications,
) -> cot::Result<()> {
    if before == after {
        return Ok(());
    }
    events::record(
        db,
        Some(user_id),
        now,
        Change::updated(
            "category_notifications.updated",
            "category_notifications",
            before.category_id,
            before,
            after,
        ),
    )
    .await
}

/// Returns the user's digests, newest first, a page at a time (N3).
pub(super) async fn feed(
    auth: Auth,
    db: Database,
    UrlQuery(query): UrlQuery<api::NotificationFeedQuery>,
) -> cot::Result<Json<api::NotificationFeed>> {
    let user_id = user_id(&auth)?;
    let digests = digest::of_user(&db, user_id).await?;
    let unread = digests.iter().filter(|digest| !digest.read).count();
    let mut page = Vec::new();
    for stored in digests
        .iter()
        .filter(|digest| {
            query
                .before
                .is_none_or(|before| digest.id.expect("stored digests have an ID") < before)
        })
        .take(digest::PAGE)
    {
        page.push(digest::view(&db, stored).await?);
    }
    Ok(Json(api::NotificationFeed {
        unread: u32::try_from(unread).unwrap_or(u32::MAX),
        digests: page,
    }))
}

/// Marks digests read: one and those before it, or all of them.
pub(super) async fn mark_read(
    auth: Auth,
    db: Database,
    State(clock): ClockState,
    Json(request): Json<api::MarkRead>,
) -> cot::Result<Json<api::UnreadCount>> {
    let user_id = user_id(&auth)?;
    let mut transaction = db.begin().await?;
    let mut read = Vec::new();
    let mut unread = 0_u32;
    for mut stored in digest::of_user(&mut transaction, user_id).await? {
        let id = stored.id.expect("stored digests have an ID");
        if stored.read {
            continue;
        }
        if request.up_to.is_some_and(|up_to| id > up_to) {
            unread += 1;
            continue;
        }
        stored.read = true;
        stored.update(&mut transaction).await?;
        read.push(id);
    }
    if !read.is_empty() {
        events::record(
            &mut transaction,
            Some(user_id),
            clock.now(),
            Change::updated(
                "digests.read",
                "digests",
                user_id,
                &serde_json::json!({ "unread": read }),
                &serde_json::json!({ "read": read }),
            ),
        )
        .await?;
    }
    transaction.commit().await?;
    Ok(Json(api::UnreadCount { unread }))
}

/// Returns the server's public key for browser push.
pub(super) async fn push_key(auth: Auth, db: Database) -> cot::Result<Json<api::PushKey>> {
    user_id(&auth)?;
    let key_pair = push::key_pair(&db).await?;
    Ok(Json(api::PushKey {
        public_key: push::public_key(&key_pair),
    }))
}

/// Returns the devices the user's notifications are pushed to, oldest first.
pub(super) async fn devices(auth: Auth, db: Database) -> cot::Result<Json<Vec<api::PushDevice>>> {
    let user_id = user_id(&auth)?;
    let mut devices = query!(PushDevice, $user == user_key(user_id))
        .all(&db)
        .await?;
    devices.sort_by_key(|device| device.id.expect("stored devices have an ID"));
    Ok(Json(devices.iter().map(push::view).collect()))
}

/// Pushes the user's notifications to a device from now on, along with their other devices. A
/// device that is registered already only gets its new keys; a browser that was another user's
/// device becomes this user's.
pub(super) async fn register(
    auth: Auth,
    db: Database,
    State(clock): ClockState,
    Json(request): Json<api::NewPushDevice>,
) -> cot::Result<Json<api::PushDevice>> {
    let user_id = user_id(&auth)?;
    if !push::is_endpoint(&request.endpoint) {
        return Err(ApiError::invalid("the endpoint is an https:// URL").into());
    }
    if push::keys(&request.keys).is_none() {
        return Err(ApiError::invalid(
            "the keys are a P-256 public key and a 16-byte secret in URL-safe base64",
        )
        .into());
    }
    let name = push::device_name(&request.name).ok_or_else(name_error)?;

    let mut transaction = db.begin().await?;
    let existing = query!(PushDevice, $endpoint == request.endpoint.clone())
        .get(&mut transaction)
        .await?;
    if let Some(mut device) = existing.clone()
        && foreign_key_id(&device.user) == user_id
    {
        device.p256dh = request.keys.p256dh;
        device.auth = request.keys.auth;
        device.update(&mut transaction).await?;
        transaction.commit().await?;
        return Ok(Json(push::view(&device)));
    }
    if let Some(theirs) = existing {
        // a browser pushes to whoever turned push on in it last
        query!(PushDevice, $id == theirs.id)
            .delete(&mut transaction)
            .await?;
        events::record(
            &mut transaction,
            Some(user_id),
            clock.now(),
            Change::deleted(
                "push_device.deleted",
                "push_device",
                theirs.id.expect("stored devices have an ID"),
                &history(&theirs),
            ),
        )
        .await?;
    }
    let mut device = PushDevice {
        id: Auto::auto(),
        user: user_key(user_id),
        name,
        endpoint: request.endpoint,
        p256dh: request.keys.p256dh,
        auth: request.keys.auth,
        created: clock.now(),
    };
    device.insert(&mut transaction).await?;
    events::record(
        &mut transaction,
        Some(user_id),
        clock.now(),
        Change::created(
            "push_device.created",
            "push_device",
            device.id.expect("saved devices have an ID"),
            &history(&device),
        ),
    )
    .await?;
    transaction.commit().await?;
    Ok(Json(push::view(&device)))
}

/// Renames one of the user's devices.
pub(super) async fn rename_device(
    auth: Auth,
    db: Database,
    State(clock): ClockState,
    Path(device_id): Path<i64>,
    Json(request): Json<api::UpdatePushDevice>,
) -> cot::Result<Json<api::PushDevice>> {
    let user_id = user_id(&auth)?;
    let name = push::device_name(&request.name).ok_or_else(name_error)?;
    let mut transaction = db.begin().await?;
    let mut device = own_device(&mut transaction, user_id, device_id).await?;
    if device.name != name {
        let before = history(&device);
        device.name = name;
        device.update(&mut transaction).await?;
        events::record(
            &mut transaction,
            Some(user_id),
            clock.now(),
            Change::updated(
                "push_device.updated",
                "push_device",
                device_id,
                &before,
                &history(&device),
            ),
        )
        .await?;
    }
    transaction.commit().await?;
    Ok(Json(push::view(&device)))
}

/// Stops pushing the user's notifications to one of their devices.
pub(super) async fn remove_device(
    auth: Auth,
    db: Database,
    State(clock): ClockState,
    Path(device_id): Path<i64>,
) -> cot::Result<NoContent> {
    let user_id = user_id(&auth)?;
    let mut transaction = db.begin().await?;
    let device = own_device(&mut transaction, user_id, device_id).await?;
    query!(PushDevice, $id == device.id)
        .delete(&mut transaction)
        .await?;
    events::record(
        &mut transaction,
        Some(user_id),
        clock.now(),
        Change::deleted(
            "push_device.deleted",
            "push_device",
            device_id,
            &history(&device),
        ),
    )
    .await?;
    transaction.commit().await?;
    Ok(NoContent)
}

/// Pushes a test notification to each of the user's devices, whatever their quiet hours.
pub(super) async fn test_push(
    auth: Auth,
    db: Database,
    State(clock): ClockState,
) -> cot::Result<Json<api::TestPush>> {
    let user_id = user_id(&auth)?;
    let mut transaction = db.begin().await?;
    let devices = push::queue(&mut transaction, user_id, None, clock.now()).await?;
    transaction.commit().await?;
    Ok(Json(api::TestPush { devices }))
}

async fn own_device<DB: DatabaseBackend>(
    db: DB,
    user_id: i64,
    device_id: i64,
) -> cot::Result<PushDevice> {
    query!(PushDevice, $id == device_id && $user == user_key(user_id))
        .get(db)
        .await?
        .ok_or_else(|| ApiError::NotFound("push device").into())
}

fn name_error() -> cot::Error {
    ApiError::invalid(format!(
        "the name must have 1 to {} characters",
        api::MAX_DEVICE_NAME_LENGTH
    ))
    .into()
}

/// A device as the history keeps it: without its keys.
fn history(device: &PushDevice) -> serde_json::Value {
    serde_json::json!({ "name": device.name.as_str(), "endpoint": device.endpoint })
}
