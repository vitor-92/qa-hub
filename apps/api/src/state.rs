use std::sync::Arc;

use sqlx::PgPool;

use crate::{config::Config, storage::Storage};

/// Shared, cheaply cloneable application state handed to every handler.
#[derive(Debug, Clone)]
pub struct AppState {
    pub db: PgPool,
    pub config: Arc<Config>,
    /// Where evidence files are kept; see [`crate::storage`].
    pub storage: Arc<dyn Storage>,
    /// Caches of the Jira and Confluence integrations.
    pub integrations: Arc<crate::integrations::IntegrationsState>,
}

impl AppState {
    #[must_use]
    pub fn new(db: PgPool, config: Config, storage: Arc<dyn Storage>) -> Self {
        Self {
            db,
            config: Arc::new(config),
            storage,
            integrations: Arc::default(),
        }
    }
}
