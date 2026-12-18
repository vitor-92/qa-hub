use std::sync::Arc;

use sqlx::PgPool;

use crate::config::Config;

/// Shared, cheaply cloneable application state handed to every handler.
#[derive(Debug, Clone)]
pub struct AppState {
    pub db: PgPool,
    pub config: Arc<Config>,
}

impl AppState {
    #[must_use]
    pub fn new(db: PgPool, config: Config) -> Self {
        Self {
            db,
            config: Arc::new(config),
        }
    }
}
