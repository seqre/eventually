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
use crate::access::{self, Sharing};
use crate::api::error::ApiError;
use crate::events::{self, Change};
use crate::models::{Category, CategoryNotification, PushSubscription};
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

/// Returns where the user's digests are pushed to.
pub(super) async fn subscription(
    auth: Auth,
    db: Database,
) -> cot::Result<Json<api::PushSubscription>> {
    let user_id = user_id(&auth)?;
    let stored = query!(PushSubscription, $user == user_key(user_id))
        .get(&db)
        .await?
        .ok_or(ApiError::NotFound("push subscription"))?;
    Ok(Json(push::view(&stored)))
}

/// Pushes the user's digests to this subscription from now on, replacing the one they had.
pub(super) async fn subscribe(
    auth: Auth,
    db: Database,
    State(clock): ClockState,
    Json(request): Json<api::PushSubscription>,
) -> cot::Result<Json<api::PushSubscription>> {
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
    let mut transaction = db.begin().await?;
    let existing = query!(PushSubscription, $user == user_key(user_id))
        .get(&mut transaction)
        .await?;
    let mut stored = push::stored(user_id, existing.as_ref(), &request, clock.now());
    stored.save(&mut transaction).await?;
    let id = stored.id.expect("saved subscriptions have an ID");
    let view = push::view(&stored);
    // the keys stay out of the history
    let endpoint = |subscription: &api::PushSubscription| serde_json::json!({ "endpoint": subscription.endpoint });
    let change = match &existing {
        Some(existing) => Change::updated(
            "push_subscription.updated",
            "push_subscription",
            id,
            &endpoint(&push::view(existing)),
            &endpoint(&view),
        ),
        None => Change::created(
            "push_subscription.created",
            "push_subscription",
            id,
            &endpoint(&view),
        ),
    };
    events::record(&mut transaction, Some(user_id), clock.now(), change).await?;
    transaction.commit().await?;
    Ok(Json(view))
}

/// Stops pushing the user's digests.
pub(super) async fn unsubscribe(
    auth: Auth,
    db: Database,
    State(clock): ClockState,
) -> cot::Result<NoContent> {
    let user_id = user_id(&auth)?;
    let mut transaction = db.begin().await?;
    let stored = query!(PushSubscription, $user == user_key(user_id))
        .get(&mut transaction)
        .await?
        .ok_or(ApiError::NotFound("push subscription"))?;
    query!(PushSubscription, $id == stored.id)
        .delete(&mut transaction)
        .await?;
    events::record(
        &mut transaction,
        Some(user_id),
        clock.now(),
        Change::deleted(
            "push_subscription.deleted",
            "push_subscription",
            stored.id.expect("stored subscriptions have an ID"),
            &serde_json::json!({ "endpoint": stored.endpoint }),
        ),
    )
    .await?;
    transaction.commit().await?;
    Ok(NoContent)
}
