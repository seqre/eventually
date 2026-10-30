//! Reminders and notifications (N1–N5, docs/STACK.md 2.4): every minute, missed soft deadlines
//! move forward, the events become notices for the people they concern, and the digests that are
//! due go out, to the app's notification feed and as a push to the user's browser.

mod deadlines;
pub(crate) mod digest;
mod follow;
pub(crate) mod push;
pub(crate) mod settings;
pub(crate) mod store;

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use cot::auth::db::DatabaseUser;
use cot::db::{Auto, ForeignKey};
use cot::tasks::{QueuedTask, Schedule, ScheduledTask, Task, TaskContext};
use cot::{App, ProjectContext};
use eventually_core::Clock;

/// The key of a user, for queries.
pub(crate) fn user_key(user_id: i64) -> ForeignKey<DatabaseUser> {
    ForeignKey::PrimaryKey(Auto::fixed(user_id))
}

/// The app that sends the reminders and digests.
pub(crate) struct NotificationsApp {
    pub(crate) clock: Arc<dyn Clock>,
    /// Who push services can contact about the server's pushes.
    pub(crate) contact: String,
}

#[async_trait]
impl App for NotificationsApp {
    fn name(&self) -> &'static str {
        "eventually_notifications"
    }

    async fn init(&self, context: &mut ProjectContext) -> cot::Result<()> {
        push::ensure_key(context.database()).await?;
        follow::start(context.database()).await?;
        Ok(())
    }

    fn scheduled_tasks(&self) -> Vec<ScheduledTask> {
        vec![ScheduledTask::new(
            Schedule::every(Duration::from_mins(1)),
            Sweep {
                clock: Arc::clone(&self.clock),
            },
        )]
    }

    fn queued_tasks(&self) -> Vec<QueuedTask> {
        vec![QueuedTask::new(push::PushDigest::new(self.contact.clone()))]
    }
}

/// Every minute: moves missed soft deadlines, turns the events since the last time into notices,
/// and sends the digests that are due, in that order, so a digest tells about what just happened.
struct Sweep {
    clock: Arc<dyn Clock>,
}

#[async_trait]
impl Task for Sweep {
    fn name(&self) -> &'static str {
        "eventually_notifications::sweep"
    }

    async fn run(&self, context: &TaskContext<'_>) -> cot::Result<()> {
        let db = context.project().database();
        deadlines::move_missed(db, self.clock.as_ref()).await?;
        follow::follow(db).await?;
        digest::send_due(db, self.clock.as_ref()).await?;
        Ok(())
    }
}
