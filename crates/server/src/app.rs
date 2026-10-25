//! The app that holds eventually's models and sets up a new install.

use async_trait::async_trait;
use cot::db::migrations::SyncDynMigration;
use cot::{App, ProjectContext};

use crate::accounts;
use crate::config::AdminAccount;

/// eventually's models and migrations. On startup, it creates the first admin account if there is
/// none yet (S2).
pub(crate) struct EventuallyApp {
    pub(crate) admin: Option<AdminAccount>,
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
        Ok(())
    }
}
