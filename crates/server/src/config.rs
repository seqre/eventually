//! The project configuration.
//!
//! The container is configured only through `EVENTUALLY_*` environment variables (A1), so the
//! `production` config is built from them. `dev` and other names read `config/<name>.toml`.

use std::path::PathBuf;
use std::time::Duration;

use cot::config::{DatabaseConfig, ProjectConfig, StaticFilesConfig};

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
        .database(DatabaseConfig::builder().url("sqlite::memory:").build())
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
        .database(
            DatabaseConfig::builder()
                .url(format!("sqlite://{database}?mode=rwc"))
                .build(),
        )
        .static_files(
            StaticFilesConfig::builder()
                .cache_timeout(Duration::from_hours(24))
                .build(),
        )
        .build())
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
