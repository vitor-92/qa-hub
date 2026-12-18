//! Demo data for local development, demos and screenshots (`pnpm db:seed`).
//!
//! The seed runs as one transaction made of sections, in order. Every section
//! is idempotent: it looks rows up by a natural key (email, slug, project key)
//! and only creates or corrects what is missing, so the seed can run any
//! number of times. To seed a new module (cycles, executions…), add a file
//! with an `async fn seed(conn, ctx)` and call it from [`run`] after the
//! sections it depends on.

mod documents;
pub mod guard;
mod png;
mod projects;
mod test_cases;
mod test_cycles;
mod users;
mod workspace;

use std::{collections::HashMap, fmt};

use anyhow::{Context, Result};
use sqlx::PgPool;
use uuid::Uuid;

use crate::storage::Storage;

/// Every seeded account uses this password. Development data only.
pub const DEMO_PASSWORD: &str = "qahub-demo-2026";
pub const DEMO_EMAIL: &str = "demo@qahub.dev";
pub const WORKSPACE_SLUG: &str = "acme-qa";

/// State shared by the sections: ids created by earlier sections and what
/// each section did.
#[derive(Debug, Default)]
pub struct SeedContext {
    /// User ids by email.
    pub users: HashMap<&'static str, Uuid>,
    pub workspace_id: Option<Uuid>,
    pub report: Vec<SectionReport>,
}

impl SeedContext {
    fn user(&self, email: &str) -> Result<Uuid> {
        self.users
            .get(email)
            .copied()
            .with_context(|| format!("user {email} must be seeded first"))
    }

    fn workspace(&self) -> Result<Uuid> {
        self.workspace_id
            .context("the workspace must be seeded first")
    }
}

/// What one section did, for the summary printed at the end.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SectionReport {
    pub section: &'static str,
    pub created: usize,
    pub updated: usize,
    pub unchanged: usize,
}

impl SectionReport {
    const fn new(section: &'static str) -> Self {
        Self {
            section,
            created: 0,
            updated: 0,
            unchanged: 0,
        }
    }
}

impl fmt::Display for SectionReport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{:<12} {} created, {} updated, {} unchanged",
            self.section, self.created, self.updated, self.unchanged
        )
    }
}

/// Seeds every section in one transaction and returns what was done.
///
/// Evidence files go to `storage` as they are created. If the transaction
/// fails afterwards those objects stay behind unreferenced; harmless in a
/// development store.
pub async fn run(pool: &PgPool, storage: &dyn Storage) -> Result<Vec<SectionReport>> {
    let mut tx = pool.begin().await?;
    let mut ctx = SeedContext::default();

    users::seed(&mut tx, &mut ctx)
        .await
        .context("seeding users")?;
    workspace::seed(&mut tx, &mut ctx)
        .await
        .context("seeding the workspace")?;
    projects::seed(&mut tx, &mut ctx)
        .await
        .context("seeding projects")?;
    test_cases::seed(&mut tx, &mut ctx)
        .await
        .context("seeding test cases")?;
    test_cycles::seed(&mut tx, &mut ctx, storage)
        .await
        .context("seeding test cycles")?;
    documents::seed(&mut tx, &mut ctx)
        .await
        .context("seeding documents")?;

    tx.commit().await?;
    Ok(ctx.report)
}
