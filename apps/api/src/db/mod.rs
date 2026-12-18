//! Data access. Each module owns the SQL for one aggregate and exposes plain
//! async functions. Queries use the `sqlx::query!` family, so every statement
//! is checked against the real schema at compile time.

pub mod agent_runs;
pub mod audit;
pub mod documents;
pub mod evidence;
pub mod integrations;
pub mod projects;
pub mod reports;
pub mod sessions;
pub mod test_cases;
pub mod test_cycles;
pub mod test_executions;
pub mod test_folders;
pub mod users;
pub mod workspaces;

use anyhow::Context;
use sqlx::{PgPool, postgres::PgPoolOptions};

static MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!("./migrations");

pub async fn connect(database_url: &str) -> anyhow::Result<PgPool> {
    PgPoolOptions::new()
        .max_connections(20)
        .acquire_timeout(std::time::Duration::from_secs(5))
        .connect(database_url)
        .await
        .context("failed to connect to Postgres")
}

pub async fn migrate(pool: &PgPool) -> anyhow::Result<()> {
    MIGRATOR
        .run(pool)
        .await
        .context("failed to run database migrations")
}
