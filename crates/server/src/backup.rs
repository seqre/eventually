//! Database backups (A1): a nightly copy, and one more before migrations change the schema, so a
//! failed upgrade can be rolled back (docs/STACK.md 2.2).
//!
//! Backups are consistent copies written with SQLite's `VACUUM INTO`, kept in a `backups`
//! directory next to the database file. Only the newest few of each kind are kept.

use std::path::{Path, PathBuf};

use async_trait::async_trait;
use cot::db::Database;
use cot::db::migrations::SyncDynMigration;
use cot::tasks::{Schedule, ScheduledTask, Task, TaskContext};
use cot::{App, ProjectContext};
use jiff::Timestamp;
use jiff::civil::time;
use jiff::tz::TimeZone;
use tracing::info;

/// How many backups of each kind are kept.
const KEEP: usize = 7;

/// The app that backs up the database.
#[derive(Debug, Clone, Copy)]
pub(crate) struct BackupApp;

/// Where the backups go: `backups` next to the database file. `None` for an in-memory database,
/// which has no file to keep backups next to.
fn backup_dir(context: &ProjectContext) -> Option<PathBuf> {
    let url = context.config().database.url.as_ref()?;
    dir_next_to(url.as_str())
}

#[async_trait]
impl App for BackupApp {
    fn name(&self) -> &'static str {
        "eventually_backup"
    }

    fn scheduled_tasks(&self) -> Vec<ScheduledTask> {
        vec![ScheduledTask::new(
            // at night in the server's time zone; UTC in the container
            Schedule::daily(time(3, 0, 0, 0), TimeZone::system()),
            NightlyBackup,
        )]
    }

    async fn before_migrations(
        &self,
        context: &ProjectContext,
        pending: &[&SyncDynMigration],
    ) -> cot::Result<()> {
        // with eventually's first migration still to apply, this is a new install: there is
        // nothing to back up yet
        let new_install = pending.iter().any(|migration| {
            migration.app_name() == "eventually" && migration.name() == "m_0001_initial"
        });
        if new_install {
            return Ok(());
        }
        let Some(dir) = backup_dir(context) else {
            return Ok(());
        };

        let now = context.tasks().clock().now();
        let path = backup(context.database(), &dir, "pre-migration", now).await?;
        info!(path = %path.display(), migrations = pending.len(), "backed up the database before migrating it");
        Ok(())
    }
}

/// The nightly backup.
struct NightlyBackup;

#[async_trait]
impl Task for NightlyBackup {
    fn name(&self) -> &'static str {
        "eventually_backup::nightly"
    }

    async fn run(&self, context: &TaskContext<'_>) -> cot::Result<()> {
        let Some(dir) = backup_dir(context.project()) else {
            return Ok(());
        };
        let path = backup(context.project().database(), &dir, "nightly", context.due()).await?;
        info!(path = %path.display(), "backed up the database");
        Ok(())
    }
}

/// Writes a backup named after its kind and time into `dir`, then removes the oldest backups of
/// that kind beyond [`KEEP`]. Returns the path of the new backup.
///
/// # Errors
///
/// Returns an error if the directory can't be created or listed, or the backup can't be written.
pub(crate) async fn backup(
    db: &Database,
    dir: &Path,
    kind: &str,
    at: Timestamp,
) -> cot::Result<PathBuf> {
    std::fs::create_dir_all(dir).map_err(|source| BackupError::Io {
        path: dir.to_owned(),
        source,
    })?;
    let path = dir.join(format!("{kind}-{}.sqlite3", at.strftime("%Y%m%dT%H%M%SZ")));
    let path_str = path.to_str().ok_or(BackupError::NotUtf8(path.clone()))?;
    db.raw_with("VACUUM INTO ?", &[&path_str]).await?;

    prune(dir, kind)?;
    Ok(path)
}

/// Removes the oldest backups of `kind` in `dir`, keeping [`KEEP`].
fn prune(dir: &Path, kind: &str) -> Result<(), BackupError> {
    let io = |source| BackupError::Io {
        path: dir.to_owned(),
        source,
    };
    let prefix = format!("{kind}-");
    let mut backups: Vec<PathBuf> = std::fs::read_dir(dir)
        .map_err(io)?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.starts_with(&prefix) && name.ends_with(".sqlite3"))
        })
        .collect();
    // the names sort by their time
    backups.sort();
    let excess = backups.len().saturating_sub(KEEP);
    for old in &backups[..excess] {
        std::fs::remove_file(old).map_err(io)?;
    }
    Ok(())
}

/// `backups` next to the file of an SQLite database URL, such as `sqlite:///data/db.sqlite3`.
/// `None` for an in-memory database.
fn dir_next_to(url: &str) -> Option<PathBuf> {
    let path = url.strip_prefix("sqlite:")?.trim_start_matches("//");
    let path = path.split('?').next().unwrap_or_default();
    if path.is_empty() || path.starts_with(":memory:") {
        return None;
    }
    let parent = Path::new(path).parent().unwrap_or(Path::new(""));
    Some(parent.join("backups"))
}

#[derive(Debug, thiserror::Error)]
enum BackupError {
    #[error("could not access the backup directory `{path}`")]
    Io {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("the backup path `{0}` must be valid UTF-8")]
    NotUtf8(PathBuf),
}

impl From<BackupError> for cot::Error {
    fn from(error: BackupError) -> Self {
        cot::Error::internal(error)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backups_go_next_to_the_database() {
        assert_eq!(
            dir_next_to("sqlite:///data/eventually.sqlite3?mode=rwc"),
            Some(PathBuf::from("/data/backups"))
        );
        assert_eq!(
            dir_next_to("sqlite://eventually.sqlite3?mode=rwc"),
            Some(PathBuf::from("backups"))
        );
        assert_eq!(dir_next_to("sqlite::memory:"), None);
    }
}
