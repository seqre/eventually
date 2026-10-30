//! Values the server keeps for itself (`ServerSetting`).

use cot::db::{Auto, DatabaseBackend, LimitedString, Model, query};

use crate::models::{MAX_SETTING_NAME_LENGTH, ServerSetting};

/// The value stored under `name`.
pub(crate) async fn get<DB: DatabaseBackend>(db: DB, name: &str) -> cot::Result<Option<String>> {
    let name: LimitedString<MAX_SETTING_NAME_LENGTH> =
        LimitedString::new(name).expect("setting names are short");
    Ok(query!(ServerSetting, $name == name)
        .get(db)
        .await?
        .map(|setting| setting.value))
}

/// Stores `value` under `name`, replacing what was there.
pub(crate) async fn set<DB: DatabaseBackend>(
    mut db: DB,
    name: &str,
    value: String,
) -> cot::Result<()> {
    let name: LimitedString<MAX_SETTING_NAME_LENGTH> =
        LimitedString::new(name).expect("setting names are short");
    let key = name.clone();
    let existing = query!(ServerSetting, $name == key).get(&mut db).await?;
    let mut setting = ServerSetting {
        id: existing.map_or_else(Auto::auto, |existing| existing.id),
        name,
        value,
    };
    setting.save(&mut db).await?;
    Ok(())
}
