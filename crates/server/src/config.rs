//! The project configuration.
//!
//! The container is configured only through `EVENTUALLY_*` environment variables (A1), so the
//! `production` config is built from them. `dev` and other names read `config/<name>.toml`. The
//! first admin account comes from the environment with every config.

use std::path::PathBuf;
use std::time::Duration;

use cot::config::{
    AuthBackendConfig, DatabaseConfig, MiddlewareConfig, ProjectConfig, SessionMiddlewareConfig,
    SessionStoreConfig, SessionStoreTypeConfig, SqliteConfig, SqliteJournalMode, SqliteSynchronous,
    StaticFilesConfig,
};

/// Loads the config with the given name (Cot's `--config` option).
///
/// # Errors
///
/// Returns an error if the config file can't be read or parsed, or a required environment variable
/// is missing.
pub fn load(name: &str) -> cot::Result<ProjectConfig> {
    match name {
        "test" => Ok(test()),
        "production" => from_env(|key| std::env::var(key).ok()),
        _ => from_file(name),
    }
}

/// Configuration for tests: an in-memory database.
fn test() -> ProjectConfig {
    ProjectConfig::builder()
        .debug(false)
        .register_panic_hook(false)
        .auth_backend(AuthBackendConfig::Database)
        .database(DatabaseConfig::builder().url("sqlite::memory:").build())
        .middlewares(middlewares())
        .build()
}

/// Users and sessions are stored in the database (docs/STACK.md 2.6). The session cookie keeps
/// Cot's defaults: `HttpOnly`, `Secure` and `SameSite=Strict`, which together with a JSON-only API
/// is what protects against cross-site requests.
fn middlewares() -> MiddlewareConfig {
    MiddlewareConfig::builder()
        .session(
            SessionMiddlewareConfig::builder()
                .store(
                    SessionStoreConfig::builder()
                        .store_type(SessionStoreTypeConfig::Database)
                        .build(),
                )
                .build(),
        )
        .build()
}

/// WAL lets the nightly backup and other background jobs read while requests write; `normal`
/// sync is safe with it (docs/STACK.md 2.2).
fn sqlite() -> SqliteConfig {
    SqliteConfig::builder()
        .journal_mode(SqliteJournalMode::Wal)
        .synchronous(SqliteSynchronous::Normal)
        .build()
}

/// Production configuration from environment variables, read through `var`.
///
/// - `EVENTUALLY_DATA_DIR`: directory of the database (default `/data`)
/// - `EVENTUALLY_SECRET_KEY`: key for signing cookies (required)
fn from_env(var: impl Fn(&str) -> Option<String>) -> cot::Result<ProjectConfig> {
    let data_dir = PathBuf::from(var("EVENTUALLY_DATA_DIR").unwrap_or_else(|| "/data".to_owned()));
    let secret_key = var("EVENTUALLY_SECRET_KEY")
        .filter(|key| !key.is_empty())
        .ok_or(ConfigError::MissingVar("EVENTUALLY_SECRET_KEY"))?;

    let database = data_dir.join("eventually.sqlite3");
    let database = database
        .to_str()
        .ok_or(ConfigError::NotUtf8("EVENTUALLY_DATA_DIR"))?;

    Ok(ProjectConfig::builder()
        .debug(false)
        .secret_key(secret_key.as_str().into())
        .auth_backend(AuthBackendConfig::Database)
        .database(
            DatabaseConfig::builder()
                .url(format!("sqlite://{database}?mode=rwc"))
                .sqlite(sqlite())
                .build(),
        )
        .middlewares(middlewares())
        .static_files(
            StaticFilesConfig::builder()
                .cache_timeout(Duration::from_hours(24))
                .build(),
        )
        .build())
}

/// The first admin account, created on a fresh install (S2).
#[derive(Clone, PartialEq, Eq)]
pub struct AdminAccount {
    /// The username.
    pub username: String,
    /// The password.
    pub password: String,
}

impl AdminAccount {
    /// Reads the account through `var` from `EVENTUALLY_ADMIN_USERNAME` and
    /// `EVENTUALLY_ADMIN_PASSWORD`, if both are set.
    pub fn from_env(var: impl Fn(&str) -> Option<String>) -> Option<Self> {
        let username = var("EVENTUALLY_ADMIN_USERNAME").filter(|value| !value.is_empty())?;
        let password = var("EVENTUALLY_ADMIN_PASSWORD").filter(|value| !value.is_empty())?;
        Some(Self { username, password })
    }
}

impl std::fmt::Debug for AdminAccount {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AdminAccount")
            .field("username", &self.username)
            .finish_non_exhaustive()
    }
}

fn from_file(name: &str) -> cot::Result<ProjectConfig> {
    let path = PathBuf::from("config").join(name).with_extension("toml");
    let content =
        std::fs::read_to_string(&path).map_err(|source| ConfigError::ReadFile { path, source })?;
    ProjectConfig::from_toml(&content)
}

#[derive(Debug, thiserror::Error)]
enum ConfigError {
    #[error("the environment variable `{0}` must be set")]
    MissingVar(&'static str),
    #[error("the environment variable `{0}` must be valid UTF-8")]
    NotUtf8(&'static str),
    #[error("could not read the config file `{path}`")]
    ReadFile {
        path: PathBuf,
        source: std::io::Error,
    },
}

impl From<ConfigError> for cot::Error {
    fn from(error: ConfigError) -> Self {
        cot::Error::internal(error)
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;

    fn vars(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
        let map: HashMap<String, String> = pairs
            .iter()
            .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
            .collect();
        move |key| map.get(key).cloned()
    }

    #[test]
    fn production_reads_the_environment() {
        let config = from_env(vars(&[
            ("EVENTUALLY_DATA_DIR", "/srv/eventually"),
            ("EVENTUALLY_SECRET_KEY", "s3cret"),
        ]))
        .unwrap();

        assert!(!config.debug);
        assert_eq!(config.secret_key.as_bytes(), b"s3cret");
        assert_eq!(
            config.database.url.unwrap().as_str(),
            "sqlite:///srv/eventually/eventually.sqlite3?mode=rwc"
        );
        assert_eq!(
            config.database.sqlite.journal_mode,
            Some(SqliteJournalMode::Wal)
        );
        assert_eq!(config.auth_backend, AuthBackendConfig::Database);
        assert_eq!(
            config.middlewares.session.store.store_type,
            SessionStoreTypeConfig::Database
        );
    }

    #[test]
    fn production_data_dir_defaults_to_data() {
        let config = from_env(vars(&[("EVENTUALLY_SECRET_KEY", "s3cret")])).unwrap();

        assert_eq!(
            config.database.url.unwrap().as_str(),
            "sqlite:///data/eventually.sqlite3?mode=rwc"
        );
    }

    #[test]
    fn admin_account_needs_both_variables() {
        let account = AdminAccount::from_env(vars(&[
            ("EVENTUALLY_ADMIN_USERNAME", "admin"),
            ("EVENTUALLY_ADMIN_PASSWORD", "s3cret"),
        ]))
        .unwrap();
        assert_eq!(account.username, "admin");
        assert_eq!(account.password, "s3cret");
        assert!(!format!("{account:?}").contains("s3cret"));

        assert_eq!(
            AdminAccount::from_env(vars(&[("EVENTUALLY_ADMIN_USERNAME", "admin")])),
            None
        );
        assert_eq!(
            AdminAccount::from_env(vars(&[
                ("EVENTUALLY_ADMIN_USERNAME", "admin"),
                ("EVENTUALLY_ADMIN_PASSWORD", ""),
            ])),
            None
        );
    }

    #[test]
    fn production_requires_a_secret_key() {
        for vars in [vars(&[]), vars(&[("EVENTUALLY_SECRET_KEY", "")])] {
            let error = from_env(vars).unwrap_err();
            assert!(
                error.to_string().contains("EVENTUALLY_SECRET_KEY"),
                "{error}"
            );
        }
    }
}
