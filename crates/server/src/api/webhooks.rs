//! Managing webhooks (A3): a user's own, a category's, set up by its owner, and the server's,
//! set up by admins. Sending them is in `crate::webhooks`.

use cot::auth::Auth;
use cot::db::{Auto, Database, DatabaseBackend, ForeignKey, LimitedString, Model, query};
use cot::json::Json;
use cot::request::extractors::{Path, State};
use eventually_api as api;
use serde_json::json;

use super::responses::{Created, NoContent};
use super::{ClockState, user_id};
use crate::access::{self, foreign_key_id};
use crate::accounts;
use crate::api::error::ApiError;
use crate::events::{self, Change};
use crate::models::{Category, MAX_WEBHOOK_NAME_LENGTH, Webhook, WebhookDelivery};
use crate::webhooks;

/// The webhooks the user manages, oldest first: their own, those of the categories they own,
/// and for an admin the server's.
pub(super) async fn list(auth: Auth, db: Database) -> cot::Result<Json<Vec<api::Webhook>>> {
    let user_id = user_id(&auth)?;
    let is_admin = accounts::get(&db, user_id).await?.1.is_admin;
    let mut managed = Vec::new();
    for webhook in Webhook::objects().all(&db).await? {
        if manages(&db, user_id, is_admin, &webhook).await? {
            managed.push(webhook);
        }
    }
    managed.sort_by_key(|webhook| webhook.id.expect("stored webhooks have an ID"));
    let mut views = Vec::with_capacity(managed.len());
    for webhook in &managed {
        views.push(view(&db, webhook).await?);
    }
    Ok(Json(views))
}

/// Whether the user manages the webhook.
async fn manages<DB: DatabaseBackend>(
    db: DB,
    user_id: i64,
    is_admin: bool,
    webhook: &Webhook,
) -> cot::Result<bool> {
    Ok(match webhook.scope.as_str() {
        "server" => is_admin,
        "category" => match &webhook.category {
            Some(key) => {
                let category_id = foreign_key_id(key);
                query!(Category, $id == category_id)
                    .get(db)
                    .await?
                    .is_some_and(|category| foreign_key_id(&category.owner) == user_id)
            }
            None => false,
        },
        _ => webhook.owner.as_ref().map(foreign_key_id) == Some(user_id),
    })
}

/// The webhook with this ID if the user manages it; reported as missing otherwise.
async fn managed<DB: DatabaseBackend>(mut db: DB, user_id: i64, id: i64) -> cot::Result<Webhook> {
    let not_found = || ApiError::NotFound("webhook");
    let webhook = query!(Webhook, $id == id)
        .get(&mut db)
        .await?
        .ok_or_else(not_found)?;
    let is_admin = accounts::get(&mut db, user_id).await?.1.is_admin;
    if manages(&mut db, user_id, is_admin, &webhook).await? {
        Ok(webhook)
    } else {
        Err(not_found().into())
    }
}

/// The webhook as the API shows it, with its latest delivery.
async fn view<DB: DatabaseBackend>(db: DB, webhook: &Webhook) -> cot::Result<api::Webhook> {
    let key = ForeignKey::<Webhook>::from(webhook);
    let last = query!(WebhookDelivery, $webhook == key)
        .all(db)
        .await?
        .into_iter()
        .max_by_key(|delivery| delivery.id.expect("stored deliveries have an ID"));
    Ok(webhooks::view(webhook, last.as_ref()))
}

/// What the history keeps of a webhook: not its URL, which can hold a token of the receiver's.
fn history_view(webhook: &api::Webhook) -> serde_json::Value {
    json!({
        "id": webhook.id,
        "name": webhook.name,
        "scope": webhook.scope,
        "actions": webhook.actions,
        "active": webhook.active,
    })
}

/// Sets up a webhook and returns its signing secret, shown only this once. Anyone can set up
/// their own, a category's owner one for the category, and an admin one for the whole server.
pub(super) async fn create(
    auth: Auth,
    db: Database,
    State(clock): ClockState,
    Json(request): Json<api::NewWebhook>,
) -> cot::Result<Created<api::CreatedWebhook>> {
    let user_id = user_id(&auth)?;
    let name = name(&request.name)?;
    let url = url(&request.url)?;
    let actions = actions(&request.actions)?;
    let mut transaction = db.begin().await?;
    let (scope, owner, category, actor) = match request.scope {
        api::WebhookScope::User { category_id } => {
            if let Some(category_id) = category_id {
                access::category(&mut transaction, user_id, category_id).await?;
            }
            ("user", Some(user_id), category_id, None)
        }
        api::WebhookScope::Category { category_id } => {
            access::owned_category(&mut transaction, user_id, category_id).await?;
            ("category", None, Some(category_id), None)
        }
        api::WebhookScope::Server {
            category_id,
            user_id: actor,
        } => {
            if !accounts::get(&mut transaction, user_id).await?.1.is_admin {
                return Err(ApiError::AdminOnly.into());
            }
            if let Some(category_id) = category_id
                && query!(Category, $id == category_id)
                    .get(&mut transaction)
                    .await?
                    .is_none()
            {
                return Err(ApiError::NotFound("category").into());
            }
            ("server", None, category_id, actor)
        }
    };
    let now = clock.now();
    let secret = webhooks::new_secret();
    let mut webhook = Webhook {
        id: Auto::auto(),
        name,
        url,
        scope: LimitedString::new(scope).expect("scope names are short"),
        owner: owner.map(|owner| ForeignKey::PrimaryKey(Auto::fixed(owner))),
        category: category.map(|category| ForeignKey::PrimaryKey(Auto::fixed(category))),
        actor,
        actions,
        secret: secret.clone(),
        active: true,
        created_by: user_id,
        created: now,
        after_event: events::last_id(&mut transaction).await?,
    };
    webhook.insert(&mut transaction).await?;
    let view = webhooks::view(&webhook, None);
    events::record(
        &mut transaction,
        Some(user_id),
        now,
        Change::created("webhook.created", "webhook", view.id, &history_view(&view)),
    )
    .await?;
    transaction.commit().await?;
    Ok(Created(api::CreatedWebhook {
        webhook: view,
        secret,
    }))
}

/// Returns a webhook the user manages.
pub(super) async fn get(
    auth: Auth,
    db: Database,
    Path(id): Path<i64>,
) -> cot::Result<Json<api::Webhook>> {
    let user_id = user_id(&auth)?;
    let webhook = managed(&db, user_id, id).await?;
    Ok(Json(view(&db, &webhook).await?))
}

/// Renames a webhook, points it elsewhere, changes which kinds of changes it gets, or pauses
/// and resumes it.
pub(super) async fn update(
    auth: Auth,
    db: Database,
    State(clock): ClockState,
    Path(id): Path<i64>,
    Json(request): Json<api::UpdateWebhook>,
) -> cot::Result<Json<api::Webhook>> {
    let user_id = user_id(&auth)?;
    let mut transaction = db.begin().await?;
    let mut webhook = managed(&mut transaction, user_id, id).await?;
    let before = webhooks::view(&webhook, None);
    if let Some(new) = &request.name {
        webhook.name = name(new)?;
    }
    if let Some(new) = &request.url {
        webhook.url = url(new)?;
    }
    if let Some(new) = &request.actions {
        webhook.actions = actions(new)?;
    }
    if let Some(active) = request.active {
        webhook.active = active;
    }
    webhook.update(&mut transaction).await?;
    let after = webhooks::view(&webhook, None);
    if after != before {
        events::record(
            &mut transaction,
            Some(user_id),
            clock.now(),
            Change::updated(
                "webhook.updated",
                "webhook",
                id,
                &history_view(&before),
                &history_view(&after),
            ),
        )
        .await?;
    }
    let view = view(&mut transaction, &webhook).await?;
    transaction.commit().await?;
    Ok(Json(view))
}

/// Removes a webhook, with its deliveries; those still waiting aren't sent.
pub(super) async fn delete(
    auth: Auth,
    db: Database,
    State(clock): ClockState,
    Path(id): Path<i64>,
) -> cot::Result<NoContent> {
    let user_id = user_id(&auth)?;
    let mut transaction = db.begin().await?;
    let webhook = managed(&mut transaction, user_id, id).await?;
    let view = webhooks::view(&webhook, None);
    query!(Webhook, $id == id).delete(&mut transaction).await?;
    events::record(
        &mut transaction,
        Some(user_id),
        clock.now(),
        Change::deleted("webhook.deleted", "webhook", id, &history_view(&view)),
    )
    .await?;
    transaction.commit().await?;
    Ok(NoContent)
}

/// Makes a new signing secret for a webhook, which replaces the old one at once, and returns
/// it, shown only this once.
pub(super) async fn new_secret(
    auth: Auth,
    db: Database,
    State(clock): ClockState,
    Path(id): Path<i64>,
) -> cot::Result<Json<api::WebhookSecret>> {
    let user_id = user_id(&auth)?;
    let mut transaction = db.begin().await?;
    let mut webhook = managed(&mut transaction, user_id, id).await?;
    let secret = webhooks::new_secret();
    webhook.secret.clone_from(&secret);
    webhook.update(&mut transaction).await?;
    let view = history_view(&webhooks::view(&webhook, None));
    events::record(
        &mut transaction,
        Some(user_id),
        clock.now(),
        Change::updated("webhook.secret_changed", "webhook", id, &view, &view),
    )
    .await?;
    transaction.commit().await?;
    Ok(Json(api::WebhookSecret { secret }))
}

/// Sends a test, a `webhook.test` without a change, to see that the receiver gets it, whether
/// or not the webhook is paused.
pub(super) async fn test(
    auth: Auth,
    db: Database,
    State(clock): ClockState,
    Path(id): Path<i64>,
) -> cot::Result<Created<api::WebhookDelivery>> {
    let user_id = user_id(&auth)?;
    let mut transaction = db.begin().await?;
    managed(&mut transaction, user_id, id).await?;
    let now = clock.now();
    let body = api::WebhookEvent {
        kind: webhooks::TEST.to_owned(),
        timestamp: now,
        webhook_id: id,
        data: None,
    };
    let delivery = webhooks::queue(&mut transaction, id, None, &body, now).await?;
    transaction.commit().await?;
    Ok(Created(webhooks::delivery_view(&delivery)))
}

/// The webhook's latest deliveries, newest first: up to the last 100 that have finished, and
/// any still being tried.
pub(super) async fn deliveries(
    auth: Auth,
    db: Database,
    Path(id): Path<i64>,
) -> cot::Result<Json<Vec<api::WebhookDelivery>>> {
    let user_id = user_id(&auth)?;
    let webhook = managed(&db, user_id, id).await?;
    let key = ForeignKey::<Webhook>::from(&webhook);
    let mut deliveries = query!(WebhookDelivery, $webhook == key).all(&db).await?;
    deliveries.sort_by_key(|delivery| std::cmp::Reverse(delivery.id.expect("stored")));
    Ok(Json(
        deliveries.iter().map(webhooks::delivery_view).collect(),
    ))
}

/// A webhook's name without the spaces around it, of 1 to 64 characters.
fn name(name: &str) -> Result<LimitedString<MAX_WEBHOOK_NAME_LENGTH>, ApiError> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > api::MAX_WEBHOOK_NAME_LENGTH {
        return Err(ApiError::Invalid(format!(
            "a webhook's name has 1 to {} characters",
            api::MAX_WEBHOOK_NAME_LENGTH
        )));
    }
    LimitedString::new(name).map_err(|_| ApiError::Invalid("the name is too long".to_owned()))
}

/// A URL a webhook can be sent to: `http://` or `https://` with a host, any host.
fn url(url: &str) -> Result<String, ApiError> {
    let url = url.trim();
    let valid = url.len() <= api::MAX_WEBHOOK_URL_LENGTH
        && url.parse::<cot::http::Uri>().is_ok_and(|uri| {
            matches!(uri.scheme_str(), Some("http" | "https"))
                && uri.host().is_some_and(|host| !host.is_empty())
        });
    if valid {
        Ok(url.to_owned())
    } else {
        Err(ApiError::Invalid(
            "a webhook's URL starts with http:// or https:// and has a host".to_owned(),
        ))
    }
}

/// The actions a webhook takes, as stored: each an action such as `task.completed`, or a kind of
/// thing and `.*`, such as `task.*`.
fn actions(actions: &[String]) -> Result<String, ApiError> {
    let word =
        |part: &str| !part.is_empty() && part.chars().all(|c| c.is_ascii_lowercase() || c == '_');
    let mut checked: Vec<&str> = Vec::with_capacity(actions.len());
    for action in actions {
        let action = action.trim();
        let valid = action
            .split_once('.')
            .is_some_and(|(kind, what)| word(kind) && (what == "*" || word(what)));
        if !valid {
            return Err(ApiError::Invalid(format!(
                "`{action}` isn't an action such as `task.completed` or `task.*`"
            )));
        }
        if !checked.contains(&action) {
            checked.push(action);
        }
    }
    Ok(checked.join(","))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn urls_are_http_or_https_with_a_host() {
        assert!(url("https://example.com/hook").is_ok());
        assert!(url("http://192.168.1.20:8123/api/webhook/abc").is_ok());
        assert!(url("http://localhost/hook").is_ok());
        assert!(url("ftp://example.com").is_err());
        assert!(url("/hook").is_err());
        assert!(url("not a url").is_err());
    }

    #[test]
    fn actions_are_exact_or_a_kind() {
        let actions =
            |list: &[&str]| super::actions(&list.iter().map(|&a| a.to_owned()).collect::<Vec<_>>());
        assert_eq!(actions(&[]).unwrap(), "");
        assert_eq!(
            actions(&["task.created", "category.*", "task.created"]).unwrap(),
            "task.created,category.*"
        );
        assert!(actions(&["task"]).is_err());
        assert!(actions(&["*"]).is_err());
        assert!(actions(&["task.created,task.deleted"]).is_err());
    }
}
