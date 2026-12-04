//! The app that holds eventually's models and sets up a new install.

use async_trait::async_trait;
use cot::db::migrations::SyncDynMigration;
use cot::{App, ProjectContext};

use crate::accounts;
use crate::config::AdminAccount;

/// eventually's models and migrations. On startup, it creates the first admin account if there is
/// none yet (S2), and checks that the user browsers log in as automatically exists (S9).
pub(crate) struct EventuallyApp {
    pub(crate) admin: Option<AdminAccount>,
    pub(crate) auto_login: Option<String>,
}

#[async_trait]
impl App for EventuallyApp {
    fn name(&self) -> &'static str {
        // the app name the migrations are generated with
        "eventually"
    }

    fn migrations(&self) -> Vec<Box<SyncDynMigration>> {
        cot::db::migrations::wrap_migrations(crate::migrations::MIGRATIONS)
    }

    async fn init(&self, context: &mut ProjectContext) -> cot::Result<()> {
        let now = context.tasks().clock().now();
        accounts::ensure_admin(context.database(), self.admin.as_ref(), now).await?;
        if let Some(username) = &self.auto_login {
            accounts::check_auto_login(context.database(), username).await?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use cot::App;
    use cot::auth::db::{DatabaseUser, DatabaseUserApp};
    use cot::common_types::Password;
    use cot::db::migrations::{MigrationEngine, SyncDynMigration, wrap_migrations};
    use cot::db::{Database, Model, query};
    use jiff::Timestamp;

    use crate::models::PushDevice;
    use crate::notifications::user_key;

    fn engine(eventually: &'static [&'static SyncDynMigration]) -> MigrationEngine {
        let mut migrations = DatabaseUserApp::new().migrations();
        migrations.extend(wrap_migrations(eventually));
        MigrationEngine::new(migrations).unwrap()
    }

    #[cot::test]
    async fn push_subscriptions_become_push_devices_and_back() {
        let db = Database::new("sqlite::memory:").await.unwrap();
        let before = &crate::migrations::MIGRATIONS[..9];
        assert_eq!(before.last().unwrap().name(), "m_0009_notifications");
        engine(before).run(&db).await.unwrap();
        let ann = DatabaseUser::create_user(&db, "ann", &Password::new("password"))
            .await
            .unwrap();
        let created: Timestamp = "2026-11-08T11:00:00Z".parse().unwrap();
        let endpoint = "https://updates.push.services.mozilla.com/wpush/v2/abc".to_owned();
        db.raw_with(
            r#"INSERT INTO eventually__push_subscription ("user", endpoint, p256dh, auth, created)
            VALUES (?, ?, 'key', 'secret', ?)"#,
            &[&ann.id(), &endpoint, &created],
        )
        .await
        .unwrap();

        engine(crate::migrations::MIGRATIONS)
            .run(&db)
            .await
            .unwrap();
        let devices = query!(PushDevice, $user == user_key(ann.id()))
            .all(&db)
            .await
            .unwrap();
        assert_eq!(devices.len(), 1);
        let device = &devices[0];
        assert_eq!(device.name.as_str(), "Firefox");
        assert_eq!(device.endpoint, endpoint);
        assert_eq!(
            (device.p256dh.as_str(), device.auth.as_str()),
            ("key", "secret")
        );
        assert_eq!(device.created, created);

        // rolled back, the newest device is the subscription again
        let mut newer = device.clone();
        newer.id = cot::db::Auto::auto();
        newer.endpoint = "https://fcm.googleapis.com/fcm/send/def".to_owned();
        newer.insert(&db).await.unwrap();
        engine(crate::migrations::MIGRATIONS)
            .rollback(&db, "m_0009_notifications", "eventually", &mut Vec::new())
            .await
            .unwrap();
        let kept = db
            .raw_with(
                r#"UPDATE eventually__push_subscription SET auth = auth
                WHERE "user" = ? AND endpoint = ? AND p256dh = 'key'"#,
                &[&ann.id(), &newer.endpoint],
            )
            .await
            .unwrap();
        assert_eq!(kept.rows_affected().0, 1);
        let all = db
            .raw("UPDATE eventually__push_subscription SET auth = auth")
            .await
            .unwrap();
        assert_eq!(all.rows_affected().0, 1);
    }
}
