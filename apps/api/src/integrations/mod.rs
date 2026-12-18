//! Jira and Confluence on an Atlassian Cloud site, through the
//! `qa-hub-atlassian` crate.
//!
//! - [`crypto`]: AES-256-GCM encryption of the stored API tokens;
//! - [`errors`]: Atlassian failures as API error codes;
//! - [`content`]: the Jira descriptions QA Hub writes;
//! - [`cache`]: the short-lived cache of issue statuses.
//!
//! The HTTP handlers are in `crate::http::integrations` and
//! `crate::http::documents`. See ADR 0010.

pub mod cache;
pub mod content;
pub mod crypto;
pub mod errors;

use std::time::Duration;

use axum::http::StatusCode;
use qa_hub_atlassian::{AtlassianClient, AtlassianSite, ClientOptions};
use uuid::Uuid;

use crate::{
    config::IntegrationsConfig,
    db::{self, integrations::ConnectionRow},
    domain::integration::{IntegrationKind, StatusCategory},
    error::{ApiError, ApiResult},
    state::AppState,
};
use cache::TtlCache;
use crypto::{Keyring, connection_aad};

/// How long a Jira issue status is reused before asking Jira again.
pub const ISSUE_CACHE_TTL: Duration = Duration::from_secs(60);
/// Most issue statuses kept, across workspaces.
pub const ISSUE_CACHE_CAPACITY: usize = 5_000;

/// What the issue status cache keeps per `(workspace, issue key)`; `None`
/// when Jira said the issue does not exist (or is not visible).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CachedIssue {
    pub summary: String,
    pub status: String,
    pub category: StatusCategory,
    pub assignee: Option<String>,
    pub issue_type: String,
    pub url: String,
}

/// Process-wide integration state shared by the handlers.
#[derive(Debug)]
pub struct IntegrationsState {
    pub issues: TtlCache<(Uuid, String), Option<CachedIssue>>,
}

impl Default for IntegrationsState {
    fn default() -> Self {
        Self {
            issues: TtlCache::new(ISSUE_CACHE_TTL, ISSUE_CACHE_CAPACITY),
        }
    }
}

impl IntegrationsState {
    /// Forgets a workspace's cached statuses, e.g. after its connection
    /// changed.
    pub fn forget_workspace(&self, workspace_id: Uuid) {
        self.issues
            .remove_where(|(workspace, _)| *workspace == workspace_id);
    }
}

/// The keyring, or `503 integrations_disabled` when none is configured.
pub fn keyring(config: &IntegrationsConfig) -> ApiResult<&Keyring> {
    config.keyring.as_ref().ok_or_else(errors::disabled)
}

/// Validates a site against the outbound URL policy: only
/// `https://<name>.atlassian.net`, unless the test-only
/// `INTEGRATIONS_ALLOW_INSECURE_BASE_URL` is on.
pub fn site(
    config: &IntegrationsConfig,
    base_url: &str,
    email: &str,
    api_token: &str,
) -> Result<AtlassianSite, qa_hub_atlassian::Error> {
    if config.allow_insecure_base_url {
        AtlassianSite::with_custom_base_url(base_url, email, api_token)
    } else {
        AtlassianSite::new(base_url, email, api_token)
    }
}

/// Timeouts that fit inside the API's own 30 s request timeout.
fn client_options() -> ClientOptions {
    ClientOptions {
        timeout: Duration::from_secs(15),
        connect_timeout: Duration::from_secs(5),
        upload_timeout: Duration::from_secs(25),
        retry: true,
        retry_delay: Duration::from_secs(1),
        max_retry_delay: Duration::from_secs(5),
    }
}

pub fn client(site: AtlassianSite) -> ApiResult<AtlassianClient> {
    AtlassianClient::with_options(site, client_options())
        .map_err(|e| ApiError::Internal(anyhow::anyhow!("building the Atlassian client: {e}")))
}

/// The site URL as stored and shown: no trailing slash.
#[must_use]
pub fn display_base_url(site: &AtlassianSite) -> String {
    site.base_url().as_str().trim_end_matches('/').to_owned()
}

/// A workspace's Atlassian connection with a client built from its
/// decrypted token.
#[derive(Debug)]
pub struct Connection {
    pub row: ConnectionRow,
    pub client: AtlassianClient,
}

/// Loads and decrypts the workspace's Atlassian connection. The caller has
/// authorized the user already.
pub async fn connection(state: &AppState, workspace_id: Uuid) -> ApiResult<Connection> {
    let keyring = keyring(&state.config.integrations)?;
    let row =
        db::integrations::find_connection(&state.db, workspace_id, IntegrationKind::Atlassian)
            .await?
            .ok_or_else(errors::not_connected)?;
    let token = keyring
        .decrypt(&row.secret_ciphertext, &connection_aad(row.id, workspace_id))
        .map_err(|error| {
            tracing::error!(%error, connection_id = %row.id, "cannot decrypt an integration secret");
            ApiError::Coded {
                status: StatusCode::CONFLICT,
                code: "integration_secret_unreadable",
                message: "The stored API token cannot be decrypted with this server's key; connect Atlassian again.".into(),
                fields: Vec::new(),
            }
        })?;
    let token = String::from_utf8(token)
        .map_err(|_| ApiError::Internal(anyhow::anyhow!("a decrypted secret is not UTF-8")))?;
    // The stored URL passes the same policy again, so a row written while the
    // test-only flag was on cannot reach an arbitrary host once it is off.
    let site = site(
        &state.config.integrations,
        &row.base_url,
        &row.account_email,
        &token,
    )
    .map_err(|_| ApiError::Coded {
        status: StatusCode::CONFLICT,
        code: "integration_base_url_refused",
        message: "The stored site URL is not an https://*.atlassian.net address; connect Atlassian again.".into(),
        fields: Vec::new(),
    })?;
    Ok(Connection {
        client: client(site)?,
        row,
    })
}

/// Marks the connection failing after Atlassian refused its credentials, so
/// the Integrations page shows it without waiting for a manual test.
pub async fn note_failure(
    state: &AppState,
    connection: &Connection,
    error: &qa_hub_atlassian::Error,
) {
    if matches!(error, qa_hub_atlassian::Error::Unauthorized)
        && let Err(db_error) = db::integrations::record_check(
            &state.db,
            connection.row.id,
            None,
            Some(&error.to_string()),
        )
        .await
    {
        tracing::warn!(error = %db_error, "could not record a failed connection check");
    }
}
