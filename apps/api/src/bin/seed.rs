//! Fills the database with demo data: `pnpm db:seed`.
//!
//! Safe to run repeatedly. Refuses databases that are not on this machine
//! unless `QA_HUB_ALLOW_SEED=true` is set, and anything that looks like
//! production; `--force` skips those checks. See `qa_hub_api::seed::guard`.

use std::env;

use anyhow::{Context, Result, bail};
use qa_hub_api::{
    config::Config,
    db,
    seed::{self, DEMO_EMAIL, DEMO_PASSWORD, guard},
    storage,
};

#[tokio::main]
async fn main() -> Result<()> {
    let _ = dotenvy::dotenv();

    let force = env::args().skip(1).any(|arg| arg == "--force");
    let database_url = env::var("DATABASE_URL").context("DATABASE_URL must be set")?;
    let app_env = env::var("APP_ENV").ok();
    let allow_seed = env::var("QA_HUB_ALLOW_SEED").ok();

    if let Err(reason) = guard::check(guard::GuardInput {
        database_url: &database_url,
        app_env: app_env.as_deref(),
        allow_seed: allow_seed.as_deref(),
        force,
    }) {
        bail!("refusing to seed: {reason}. Re-run with --force if this is really what you want.");
    }

    let pool = db::connect(&database_url).await?;
    db::migrate(&pool).await?;
    // Evidence goes to the same store the API reads, so seeded screenshots
    // open in the app. Uses the API's configuration (STORAGE_BACKEND...).
    let config = Config::from_env().context("reading the API configuration")?;
    let storage = storage::from_config(&config.storage)?;
    println!("Evidence storage: {}", storage.backend());
    let report = seed::run(&pool, storage.as_ref()).await?;

    println!("Seed complete:");
    for section in report {
        println!("  {section}");
    }
    println!();
    println!("Sign in at http://127.0.0.1:3100/login");
    println!("  email:    {DEMO_EMAIL}");
    println!("  password: {DEMO_PASSWORD}");
    println!("The same password works for admin@, lead@, tester@ and viewer@qahub.dev.");
    Ok(())
}
