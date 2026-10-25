//! The backup before migrations are applied, so a failed upgrade can be rolled back (A1).

mod common;

use common::TestServer;
use cot::StatusCode;

const NOW: &str = "2026-10-25T12:00:00Z";

fn backups(dir: &std::path::Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir.join("backups"))
        .map(|entries| {
            entries
                .map(|entry| entry.unwrap().file_name().into_string().unwrap())
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    names
}

#[cot::test]
async fn database_is_backed_up_before_an_upgrade() {
    let dir = tempfile::tempdir().unwrap();

    // a new install has nothing to back up
    let server = TestServer::in_dir(NOW, dir.path()).await;
    assert!(backups(dir.path()).is_empty());

    // an upgrade that brings a migration: here, by undoing the one of the session store
    let db = server.client.context().database();
    db.raw("DROP TABLE cot__session").await.unwrap();
    db.raw("DELETE FROM cot__migrations WHERE app = 'cot_session'")
        .await
        .unwrap();
    drop(server);

    // starting again on the same database backs it up, then applies the migration
    let mut server = TestServer::in_dir("2026-10-26T08:00:00Z", dir.path()).await;
    assert_eq!(
        backups(dir.path()),
        ["pre-migration-20261026T080000Z.sqlite3"]
    );
    let mut admin = server.admin().await;
    admin
        .ok(&mut server, "GET", "/api/v1/me", None, StatusCode::OK)
        .await;

    // and without anything to apply, there is no new backup
    drop(admin);
    drop(server);
    TestServer::in_dir("2026-10-27T08:00:00Z", dir.path()).await;
    assert_eq!(backups(dir.path()).len(), 1);
}
