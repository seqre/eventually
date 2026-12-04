use std::io::IsTerminal;
use std::sync::Arc;

use cot::Project;
use eventually::EventuallyProject;
use eventually::config::{self, AdminAccount};
use eventually_core::SystemClock;
use tracing_subscriber::EnvFilter;

#[cot::main]
fn main() -> impl Project {
    // logs go to stdout (docs/STACK.md 4), in colour only on a terminal
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()))
        .with_ansi(std::io::stdout().is_terminal())
        .init();

    let admin = match AdminAccount::from_env(|key| std::env::var(key).ok()) {
        Ok(admin) => admin,
        Err(error) => {
            tracing::error!("{error}");
            std::process::exit(1);
        }
    };
    EventuallyProject::new(Arc::new(SystemClock))
        .with_admin(admin)
        .with_auto_login(config::auto_login_user(|key| std::env::var(key).ok()))
}
