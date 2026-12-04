//! The project configuration.
//!
//! The container is configured only through `EVENTUALLY_*` environment variables (A1), so the
//! `production` config is built from them. `dev` and other names read `config/<name>.toml`. The
//! first admin account and the user browsers log in as on their own come from the environment
//! with every config.
//!
//! The secrets can come from files instead, for Docker secrets and systemd credentials:
//! `EVENTUALLY_SECRET_KEY_FILE` and `EVENTUALLY_ADMIN_PASSWORD_FILE` name a file that holds the
//! value.

use std::path::PathBuf;
use std::time::Duration;

use cot::config::{
    AuthBackendConfig, DatabaseConfig, MiddlewareConfig, ProjectConfig, SessionMiddlewareConfig,
    SessionStoreConfig, SessionStoreTypeConfig, SqliteConfig, SqliteJournalMode, SqliteSynchronous,
    SqliteTransactionBehavior, StaticFilesConfig,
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
        .middlewares(middlewares(true))
        .build()
}

/// Users and sessions are stored in the database (docs/STACK.md 2.6). The session cookie keeps
/// Cot's defaults, `HttpOnly` and `SameSite=Strict`, which together with a JSON-only API is what
/// protects against cross-site requests. It is `Secure` unless the server is reached over plain
/// HTTP, since browsers drop secure cookies there (except on `localhost`).
fn middlewares(secure_cookie: bool) -> MiddlewareConfig {
    MiddlewareConfig::builder()
        .session(
            SessionMiddlewareConfig::builder()
                .secure(secure_cookie)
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
/// sync is safe with it (docs/STACK.md 2.2). Transactions take the write lock when they begin,
/// so one that reads and then writes waits for a concurrent one instead of failing.
fn sqlite() -> SqliteConfig {
    SqliteConfig::builder()
        .journal_mode(SqliteJournalMode::Wal)
        .synchronous(SqliteSynchronous::Normal)
        .transaction_behavior(SqliteTransactionBehavior::Immediate)
        .build()
}

/// Who push services can contact about the server's pushes (VAPID): the address people open,
/// `EVENTUALLY_PUBLIC_URL`, when it's set.
pub(crate) fn push_contact() -> String {
    std::env::var("EVENTUALLY_PUBLIC_URL")
        .ok()
        .filter(|url| !url.is_empty())
        .unwrap_or_else(|| "mailto:eventually@localhost".to_owned())
}

/// Production configuration from environment variables, read through `var`.
///
/// - `EVENTUALLY_DATA_DIR`: directory of the database (default `/data`)
/// - `EVENTUALLY_SECRET_KEY`: key for signing cookies (required), or `EVENTUALLY_SECRET_KEY_FILE`
/// - `EVENTUALLY_PUBLIC_URL`: the address people open, such as `https://tasks.example.com`; an
///   `http://` address turns off the `Secure` flag of the session cookie
fn from_env(var: impl Fn(&str) -> Option<String>) -> cot::Result<ProjectConfig> {
    let data_dir = PathBuf::from(var("EVENTUALLY_DATA_DIR").unwrap_or_else(|| "/data".to_owned()));
    let secret_key = secret(&var, "EVENTUALLY_SECRET_KEY")?
        .ok_or(ConfigError::MissingSecret("EVENTUALLY_SECRET_KEY"))?;

    let secure_cookie = match var("EVENTUALLY_PUBLIC_URL").filter(|url| !url.is_empty()) {
        None => true,
        Some(url) => match url.split_once("://") {
            Some((scheme, _)) if scheme.eq_ignore_ascii_case("https") => true,
            Some((scheme, _)) if scheme.eq_ignore_ascii_case("http") => false,
            _ => return Err(ConfigError::NotHttpUrl("EVENTUALLY_PUBLIC_URL").into()),
        },
    };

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
        .middlewares(middlewares(secure_cookie))
        .static_files(
            StaticFilesConfig::builder()
                .cache_timeout(Duration::from_hours(24))
                .build(),
        )
        .build())
}

/// The secret in the variable `key`, or else in the file the variable `<key>_FILE` names. A
/// trailing line break in the file isn't part of the secret.
fn secret(
    var: &impl Fn(&str) -> Option<String>,
    key: &'static str,
) -> Result<Option<String>, ConfigError> {
    if let Some(value) = var(key).filter(|value| !value.is_empty()) {
        return Ok(Some(value));
    }
    let Some(path) = var(&format!("{key}_FILE")).filter(|path| !path.is_empty()) else {
        return Ok(None);
    };
    let path = PathBuf::from(path);
    let content = std::fs::read_to_string(&path).map_err(|source| ConfigError::ReadSecretFile {
        key,
        path,
        source,
    })?;
    let value = content.trim_end_matches(['\n', '\r']);
    Ok((!value.is_empty()).then(|| value.to_owned()))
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
    /// `EVENTUALLY_ADMIN_PASSWORD` (or `EVENTUALLY_ADMIN_PASSWORD_FILE`), if both are set.
    ///
    /// # Errors
    ///
    /// Returns an error if the password file can't be read.
    pub fn from_env(var: impl Fn(&str) -> Option<String>) -> cot::Result<Option<Self>> {
        let Some(username) = var("EVENTUALLY_ADMIN_USERNAME").filter(|value| !value.is_empty())
        else {
            return Ok(None);
        };
        let password = secret(&var, "EVENTUALLY_ADMIN_PASSWORD")?;
        Ok(password.map(|password| Self { username, password }))
    }
}

/// The user a browser is logged in as without the login screen (S9): the one
/// `EVENTUALLY_AUTO_LOGIN_USER` names, read through `var`, if it's set.
pub fn auto_login_user(var: impl Fn(&str) -> Option<String>) -> Option<String> {
    var("EVENTUALLY_AUTO_LOGIN_USER")
        .map(|username| username.trim().to_owned())
        .filter(|username| !username.is_empty())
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
    #[error("the environment variable `{0}` or `{0}_FILE` must be set")]
    MissingSecret(&'static str),
    #[error("could not read `{path}`, which `{key}_FILE` names: {source}")]
    ReadSecretFile {
        key: &'static str,
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("the environment variable `{0}` must be an http:// or https:// address")]
    NotHttpUrl(&'static str),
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
        assert_eq!(
            config.database.sqlite.transaction_behavior,
            Some(SqliteTransactionBehavior::Immediate)
        );
        assert_eq!(config.auth_backend, AuthBackendConfig::Database);
        assert_eq!(
            config.middlewares.session.store.store_type,
            SessionStoreTypeConfig::Database
        );
        assert!(config.middlewares.session.secure);
    }

    #[test]
    fn plain_http_public_url_drops_the_secure_cookie_flag() {
        let secure = |url: &str| {
            from_env(vars(&[
                ("EVENTUALLY_SECRET_KEY", "s3cret"),
                ("EVENTUALLY_PUBLIC_URL", url),
            ]))
            .map(|config| config.middlewares.session.secure)
        };

        assert!(secure("https://tasks.example.com").unwrap());
        assert!(secure("").unwrap());
        assert!(!secure("http://192.168.1.10:8000").unwrap());
        assert!(!secure("HTTP://tasks.lan").unwrap());

        let error = secure("tasks.lan").unwrap_err();
        assert!(
            error.to_string().contains("EVENTUALLY_PUBLIC_URL"),
            "{error}"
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
        .unwrap()
        .unwrap();
        assert_eq!(account.username, "admin");
        assert_eq!(account.password, "s3cret");
        assert!(!format!("{account:?}").contains("s3cret"));

        assert_eq!(
            AdminAccount::from_env(vars(&[("EVENTUALLY_ADMIN_USERNAME", "admin")])).unwrap(),
            None
        );
        assert_eq!(
            AdminAccount::from_env(vars(&[
                ("EVENTUALLY_ADMIN_USERNAME", "admin"),
                ("EVENTUALLY_ADMIN_PASSWORD", ""),
            ]))
            .unwrap(),
            None
        );
    }

    #[test]
    fn auto_login_user_is_off_unless_named() {
        assert_eq!(auto_login_user(vars(&[])), None);
        assert_eq!(
            auto_login_user(vars(&[("EVENTUALLY_AUTO_LOGIN_USER", " ")])),
            None
        );
        assert_eq!(
            auto_login_user(vars(&[("EVENTUALLY_AUTO_LOGIN_USER", "ann\n")])).as_deref(),
            Some("ann")
        );
    }

    #[test]
    fn secrets_can_come_from_files() {
        let dir = tempfile::tempdir().unwrap();
        let key = dir.path().join("secret_key");
        let password = dir.path().join("admin_password");
        std::fs::write(&key, "from-a-file\n").unwrap();
        std::fs::write(&password, "s3cret\n").unwrap();
        let key = key.to_str().unwrap();
        let password = password.to_str().unwrap();

        let config = from_env(vars(&[("EVENTUALLY_SECRET_KEY_FILE", key)])).unwrap();
        assert_eq!(config.secret_key.as_bytes(), b"from-a-file");
        // the variable itself wins over the file
        let config = from_env(vars(&[
            ("EVENTUALLY_SECRET_KEY", "s3cret"),
            ("EVENTUALLY_SECRET_KEY_FILE", key),
        ]))
        .unwrap();
        assert_eq!(config.secret_key.as_bytes(), b"s3cret");

        let account = AdminAccount::from_env(vars(&[
            ("EVENTUALLY_ADMIN_USERNAME", "admin"),
            ("EVENTUALLY_ADMIN_PASSWORD_FILE", password),
        ]))
        .unwrap()
        .unwrap();
        assert_eq!(account.password, "s3cret");

        let missing = dir.path().join("missing");
        let error = from_env(vars(&[(
            "EVENTUALLY_SECRET_KEY_FILE",
            missing.to_str().unwrap(),
        )]))
        .unwrap_err();
        assert!(
            error.to_string().contains("EVENTUALLY_SECRET_KEY_FILE"),
            "{error}"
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
