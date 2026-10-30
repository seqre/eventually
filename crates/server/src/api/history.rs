//! The history of changes (H2): of a category, of a task, of the user's own settings, and
//! everything the user can read. Who reads what is in `crate::history`.

use cot::auth::Auth;
use cot::db::{Database, query};
use cot::json::Json;
use cot::request::extractors::{Path, UrlQuery};
use eventually_api as api;

use super::user_id;
use crate::access::{self, Sharing};
use crate::api::error::ApiError;
use crate::history::{self, Reader, Scope};
use crate::models::Category;

/// The history of a category and the categories nested in it, newest first: the changes to
/// them, to their members and to their tasks while the tasks were in them. Anyone who can see
/// the category reads all of it, from before they could too; an admin reads any category's.
pub(super) async fn category(
    auth: Auth,
    db: Database,
    Path(category_id): Path<i64>,
    UrlQuery(query): UrlQuery<api::HistoryQuery>,
) -> cot::Result<Json<api::HistoryPage>> {
    let user_id = user_id(&auth)?;
    let reader = Reader::of(&db, user_id).await?;
    let categories = subtree(&db, &reader, user_id, category_id).await?;
    let scope = Scope {
        categories: Some(categories),
        ..Scope::default()
    };
    Ok(Json(
        history::page(&db, &reader, &scope, query.before, query.limit).await?,
    ))
}

/// The category and the categories nested in it, if the reader can see it: an admin even once
/// it's deleted.
async fn subtree(
    db: &Database,
    reader: &Reader,
    user_id: i64,
    category_id: i64,
) -> cot::Result<Vec<i64>> {
    let everything = matches!(reader, Reader::Everything);
    match query!(Category, $id == category_id).get(db).await? {
        Some(category) => {
            let sharing = Sharing::around(db, &category).await?;
            if everything || sharing.role(user_id, category_id).is_some() {
                Ok(sharing.subtree(category_id))
            } else {
                Err(ApiError::NotFound("category").into())
            }
        }
        None if everything => Ok(vec![category_id]),
        None => Err(ApiError::NotFound("category").into()),
    }
}

/// The history of a task, newest first: the changes made to it while it was in a category the
/// reader can see. An admin reads the whole history of any task, a deleted one too.
pub(super) async fn task(
    auth: Auth,
    db: Database,
    Path(task_id): Path<i64>,
    UrlQuery(query): UrlQuery<api::HistoryQuery>,
) -> cot::Result<Json<api::HistoryPage>> {
    let user_id = user_id(&auth)?;
    let reader = Reader::of(&db, user_id).await?;
    if !matches!(reader, Reader::Everything) {
        access::task(&db, user_id, task_id).await?;
    }
    let scope = Scope {
        task: Some(task_id),
        ..Scope::default()
    };
    Ok(Json(
        history::page(&db, &reader, &scope, query.before, query.limit).await?,
    ))
}

/// The history of the user's own settings and account, newest first.
pub(super) async fn mine(
    auth: Auth,
    db: Database,
    UrlQuery(query): UrlQuery<api::HistoryQuery>,
) -> cot::Result<Json<api::HistoryPage>> {
    let user_id = user_id(&auth)?;
    let reader = Reader::user(&db, user_id).await?;
    let scope = Scope {
        subject: Some(user_id),
        ..Scope::default()
    };
    Ok(Json(
        history::page(&db, &reader, &scope, query.before, query.limit).await?,
    ))
}

/// Everything the user can read, newest first: the changes in the categories they can see and
/// to their own settings. An admin reads every change on the server.
pub(super) async fn all(
    auth: Auth,
    db: Database,
    UrlQuery(filter): UrlQuery<api::HistoryFilter>,
) -> cot::Result<Json<api::HistoryPage>> {
    let user_id = user_id(&auth)?;
    let reader = Reader::of(&db, user_id).await?;
    let categories = match filter.category {
        Some(category_id) => Some(subtree(&db, &reader, user_id, category_id).await?),
        None => None,
    };
    let scope = Scope {
        categories,
        actor: filter.actor,
        action: filter.action.filter(|action| !action.is_empty()),
        ..Scope::default()
    };
    Ok(Json(
        history::page(&db, &reader, &scope, filter.before, filter.limit).await?,
    ))
}
