use std::sync::Arc;

use sqlx::PgPool;

use crate::{agents::Agents, config::Config, storage::Storage};

/// Shared, cheaply cloneable application state handed to every handler.
#[derive(Debug, Clone)]
pub struct AppState {
    pub db: PgPool,
    pub config: Arc<Config>,
    /// Where evidence files are kept; see [`crate::storage`].
    pub storage: Arc<dyn Storage>,
    /// Caches of the Jira and Confluence integrations.
    pub integrations: Arc<crate::integrations::IntegrationsState>,
    /// The agents service client and the live run hub; see [`crate::agents`].
    pub agents: Agents,
}

impl AppState {
    #[must_use]
    pub fn new(db: PgPool, config: Config, storage: Arc<dyn Storage>) -> Self {
        Self {
            db,
            agents: Agents::new(&config.agents),
            config: Arc::new(config),
            storage,
            integrations: Arc::default(),
        }
    }
}
