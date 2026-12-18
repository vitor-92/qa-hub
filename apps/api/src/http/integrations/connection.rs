//! The workspace's Atlassian connection and the per-project settings.

use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use utoipa::ToSchema;
use uuid::Uuid;
use validator::Validate;

use super::{AtlassianConnection, IssueTypeRef, ProjectIntegrationSettings, SpaceRef, TAG};
use crate::{
    auth::CurrentUser,
    db::{
        self,
        audit::AuditEntry,
        integrations::{ConnectionUpdate, NewConnection, ProjectSettingsRow},
    },
    domain::{
        Permission,
        integration::{IntegrationKind, is_project_key},
    },
    error::{ApiError, ApiResult, ErrorBody, FieldError, is_unique_violation},
    http::validation::{ValidatedJson, trimmed, trimmed_option},
    integrations::{
        self,
        crypto::{connection_aad, secret_hint},
        errors::{Product, upstream},
    },
    state::AppState,
};

/// The Integrations page: the Atlassian connection and every active
/// project's settings.
#[derive(Debug, Serialize, ToSchema)]
pub struct IntegrationsOverview {
    /// `null` until someone connects the workspace.
    pub atlassian: Option<AtlassianConnection>,
    /// One entry per active project, configured or not.
    pub projects: Vec<ProjectIntegrationSettings>,
    /// The server accepts any http(s) site URL (a test-only setting). When
    /// `false`, only `https://<site>.atlassian.net` is accepted.
    pub custom_base_url_allowed: bool,
}

/// The workspace's integrations and per-project settings.
#[utoipa::path(
    get,
    path = "/v1/workspaces/{workspace_id}/integrations",
    tag = TAG,
    security(("session" = [])),
    params(("workspace_id" = Uuid, Path, description = "Workspace id")),
    responses(
        (status = 200, description = "Connections (secrets masked) and project settings", body = IntegrationsOverview),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 404, description = "Workspace not found", body = ErrorBody),
        (status = 503, description = "Integrations are turned off on this server (`integrations_disabled`)", body = ErrorBody),
    )
)]
pub async fn overview(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(workspace_id): Path<Uuid>,
) -> ApiResult<Json<IntegrationsOverview>> {
    user.authorize(&state, workspace_id, Permission::Read)
        .await?;
    integrations::keyring(&state.config.integrations)?;
    let connection =
        db::integrations::find_connection(&state.db, workspace_id, IntegrationKind::Atlassian)
            .await?;
    let projects = db::projects::list(&state.db, workspace_id, Some(false)).await?;
    let mut settings =
        db::integrations::workspace_project_settings(&state.db, workspace_id).await?;
    let projects = projects
        .into_iter()
        .map(|project| {
            let row = settings
                .iter()
                .position(|s| s.project_id == project.id)
                .map(|index| settings.swap_remove(index));
            ProjectIntegrationSettings::from_parts(project.id, project.key, project.name, row)
        })
        .collect();
    Ok(Json(IntegrationsOverview {
        atlassian: connection.map(AtlassianConnection::from),
        projects,
        custom_base_url_allowed: state.config.integrations.allow_insecure_base_url,
    }))
}

/// Credentials of an Atlassian Cloud site.
#[derive(Debug, Deserialize, Validate, ToSchema)]
pub struct ConnectAtlassianRequest {
    /// `https://<your-site>.atlassian.net`.
    #[serde(deserialize_with = "trimmed")]
    #[validate(length(min = 1, max = 200, message = "must have between 1 and 200 characters"))]
    #[schema(example = "https://acme.atlassian.net")]
    pub base_url: String,
    /// The Atlassian account the token belongs to.
    #[serde(deserialize_with = "trimmed")]
    #[validate(
        email(message = "must be a valid email address"),
        length(max = 254, message = "must have at most 254 characters")
    )]
    pub email: String,
    /// An API token from id.atlassian.com. Stored encrypted, never returned.
    #[serde(deserialize_with = "trimmed")]
    #[validate(length(
        min = 1,
        max = 1000,
        message = "must have between 1 and 1000 characters"
    ))]
    pub api_token: String,
}

/// Validates the site URL, checks the credentials with `myself` and returns
/// the account's display name.
async fn verify(
    state: &AppState,
    base_url: &str,
    email: &str,
    api_token: &str,
) -> ApiResult<(String, String)> {
    let site = integrations::site(&state.config.integrations, base_url, email, api_token).map_err(
        |error| {
            let message = match error {
                qa_hub_atlassian::Error::InvalidInput(message) => message,
                other => other.to_string(),
            };
            // The crate names the URL, the e-mail or the token in its message.
            let field = if message.contains("e-mail") {
                "email"
            } else if message.contains("token") {
                "api_token"
            } else {
                "base_url"
            };
            ApiError::invalid_field(field, message)
        },
    )?;
    let base_url = integrations::display_base_url(&site);
    let client = integrations::client(site)?;
    let me = client
        .jira()
        .myself()
        .await
        .map_err(|error| upstream(Product::Jira, error))?;
    Ok((base_url, me.display_name))
}

async fn audit(
    db: impl sqlx::PgExecutor<'_>,
    workspace_id: Uuid,
    user: &CurrentUser,
    action: &str,
    connection_id: Uuid,
    metadata: serde_json::Value,
) -> ApiResult<()> {
    db::audit::record(
        db,
        AuditEntry {
            workspace_id,
            actor_id: user.id,
            action,
            entity_type: "integration_connection",
            entity_id: connection_id,
            metadata,
        },
    )
    .await?;
    Ok(())
}

async fn reload(state: &AppState, workspace_id: Uuid) -> ApiResult<AtlassianConnection> {
    db::integrations::find_connection(&state.db, workspace_id, IntegrationKind::Atlassian)
        .await?
        .map(AtlassianConnection::from)
        .ok_or_else(integrations::errors::not_connected)
}

/// Connect the workspace to an Atlassian Cloud site. The credentials are
/// checked with Jira's `myself` first and stored only when they work; the
/// token is encrypted with AES-256-GCM and never returned.
#[utoipa::path(
    post,
    path = "/v1/workspaces/{workspace_id}/integrations/atlassian",
    tag = TAG,
    security(("session" = [])),
    params(("workspace_id" = Uuid, Path, description = "Workspace id")),
    request_body = ConnectAtlassianRequest,
    responses(
        (status = 201, description = "Connected", body = AtlassianConnection),
        (status = 400, description = "Malformed request body", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "Caller may not manage integrations", body = ErrorBody),
        (status = 404, description = "Workspace not found", body = ErrorBody),
        (status = 409, description = "Already connected; change it with PATCH", body = ErrorBody),
        (status = 422, description = "Invalid input, e.g. a site that is not `https://*.atlassian.net`", body = ErrorBody),
        (status = 429, description = "Jira is rate limiting (`jira_rate_limited`)", body = ErrorBody),
        (status = 502, description = "Atlassian refused the credentials (`jira_unauthorized`) or could not be reached (`jira_unreachable`)", body = ErrorBody),
        (status = 503, description = "Integrations are turned off on this server", body = ErrorBody),
    )
)]
pub async fn connect(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(workspace_id): Path<Uuid>,
    ValidatedJson(body): ValidatedJson<ConnectAtlassianRequest>,
) -> ApiResult<(StatusCode, Json<AtlassianConnection>)> {
    user.authorize(&state, workspace_id, Permission::ManageIntegrations)
        .await?;
    let keyring = integrations::keyring(&state.config.integrations)?;
    if db::integrations::find_connection(&state.db, workspace_id, IntegrationKind::Atlassian)
        .await?
        .is_some()
    {
        return Err(ApiError::Conflict(
            "the workspace is already connected to Atlassian; update or disconnect it".into(),
        ));
    }
    let (base_url, account_name) =
        verify(&state, &body.base_url, &body.email, &body.api_token).await?;

    let id = Uuid::now_v7();
    let ciphertext = keyring
        .encrypt(body.api_token.as_bytes(), &connection_aad(id, workspace_id))
        .map_err(|e| ApiError::Internal(e.into()))?;
    let mut tx = state.db.begin().await?;
    db::integrations::insert_connection(
        &mut *tx,
        NewConnection {
            id,
            workspace_id,
            kind: IntegrationKind::Atlassian,
            base_url: &base_url,
            account_email: &body.email,
            account_name: &account_name,
            secret_ciphertext: &ciphertext,
            key_version: i16::from(keyring.current_version()),
            secret_hint: &secret_hint(&body.api_token),
            created_by: user.id,
        },
    )
    .await
    .map_err(|error| {
        if is_unique_violation(&error, db::integrations::CONNECTION_UNIQUE) {
            ApiError::Conflict("the workspace is already connected to Atlassian".into())
        } else {
            error.into()
        }
    })?;
    audit(
        &mut *tx,
        workspace_id,
        &user,
        "integration.connected",
        id,
        json!({ "kind": "atlassian", "base_url": base_url, "account_email": body.email }),
    )
    .await?;
    tx.commit().await?;
    state.integrations.forget_workspace(workspace_id);
    Ok((
        StatusCode::CREATED,
        Json(reload(&state, workspace_id).await?),
    ))
}

/// Changes to the connection. Omitted fields keep their value; a new token
/// replaces the stored one.
#[derive(Debug, Deserialize, Validate, ToSchema)]
pub struct UpdateAtlassianRequest {
    #[serde(default, deserialize_with = "trimmed_option")]
    #[validate(length(min = 1, max = 200, message = "must have between 1 and 200 characters"))]
    pub base_url: Option<String>,
    #[serde(default, deserialize_with = "trimmed_option")]
    #[validate(email(message = "must be a valid email address"))]
    pub email: Option<String>,
    #[serde(default, deserialize_with = "trimmed_option")]
    #[validate(length(
        min = 1,
        max = 1000,
        message = "must have between 1 and 1000 characters"
    ))]
    pub api_token: Option<String>,
}

/// Change the site, account or token. The result is checked with `myself`
/// before it is stored, and the token is re-encrypted with the current key.
#[utoipa::path(
    patch,
    path = "/v1/workspaces/{workspace_id}/integrations/atlassian",
    tag = TAG,
    security(("session" = [])),
    params(("workspace_id" = Uuid, Path, description = "Workspace id")),
    request_body = UpdateAtlassianRequest,
    responses(
        (status = 200, description = "The connection after the change", body = AtlassianConnection),
        (status = 400, description = "Malformed request body", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "Caller may not manage integrations", body = ErrorBody),
        (status = 404, description = "Workspace not found", body = ErrorBody),
        (status = 409, description = "Not connected (`integration_not_connected`)", body = ErrorBody),
        (status = 422, description = "Invalid input", body = ErrorBody),
        (status = 429, description = "Jira is rate limiting (`jira_rate_limited`)", body = ErrorBody),
        (status = 502, description = "Atlassian refused the credentials or could not be reached", body = ErrorBody),
        (status = 503, description = "Integrations are turned off on this server", body = ErrorBody),
    )
)]
pub async fn update(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(workspace_id): Path<Uuid>,
    ValidatedJson(body): ValidatedJson<UpdateAtlassianRequest>,
) -> ApiResult<Json<AtlassianConnection>> {
    user.authorize(&state, workspace_id, Permission::ManageIntegrations)
        .await?;
    let keyring = integrations::keyring(&state.config.integrations)?;
    let row =
        db::integrations::find_connection(&state.db, workspace_id, IntegrationKind::Atlassian)
            .await?
            .ok_or_else(integrations::errors::not_connected)?;
    let token_replaced = body.api_token.is_some();
    let token = match body.api_token {
        Some(token) => token,
        // Keeping the token: it must still decrypt.
        None => keyring
            .decrypt(
                &row.secret_ciphertext,
                &connection_aad(row.id, workspace_id),
            )
            .ok()
            .and_then(|plain| String::from_utf8(plain).ok())
            .ok_or_else(|| {
                ApiError::invalid_field(
                    "api_token",
                    "the stored token cannot be decrypted with this server's key; enter it again",
                )
            })?,
    };
    let base_url = body.base_url.unwrap_or_else(|| row.base_url.clone());
    let email = body.email.unwrap_or_else(|| row.account_email.clone());
    let (base_url, account_name) = verify(&state, &base_url, &email, &token).await?;
    let ciphertext = keyring
        .encrypt(token.as_bytes(), &connection_aad(row.id, workspace_id))
        .map_err(|e| ApiError::Internal(e.into()))?;

    let mut tx = state.db.begin().await?;
    db::integrations::update_connection(
        &mut *tx,
        row.id,
        ConnectionUpdate {
            base_url: &base_url,
            account_email: &email,
            account_name: &account_name,
            secret_ciphertext: &ciphertext,
            key_version: i16::from(keyring.current_version()),
            secret_hint: &secret_hint(&token),
        },
    )
    .await?;
    audit(
        &mut *tx,
        workspace_id,
        &user,
        "integration.updated",
        row.id,
        json!({
            "kind": "atlassian",
            "base_url": base_url,
            "account_email": email,
            "token_replaced": token_replaced,
        }),
    )
    .await?;
    tx.commit().await?;
    state.integrations.forget_workspace(workspace_id);
    Ok(Json(reload(&state, workspace_id).await?))
}

/// Disconnect the workspace: the encrypted token is deleted. Project
/// settings and links already created stay.
#[utoipa::path(
    delete,
    path = "/v1/workspaces/{workspace_id}/integrations/atlassian",
    tag = TAG,
    security(("session" = [])),
    params(("workspace_id" = Uuid, Path, description = "Workspace id")),
    responses(
        (status = 204, description = "Disconnected"),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "Caller may not manage integrations", body = ErrorBody),
        (status = 404, description = "Workspace not found", body = ErrorBody),
        (status = 409, description = "Not connected (`integration_not_connected`)", body = ErrorBody),
        (status = 503, description = "Integrations are turned off on this server", body = ErrorBody),
    )
)]
pub async fn disconnect(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(workspace_id): Path<Uuid>,
) -> ApiResult<StatusCode> {
    user.authorize(&state, workspace_id, Permission::ManageIntegrations)
        .await?;
    integrations::keyring(&state.config.integrations)?;
    let row =
        db::integrations::find_connection(&state.db, workspace_id, IntegrationKind::Atlassian)
            .await?
            .ok_or_else(integrations::errors::not_connected)?;
    let mut tx = state.db.begin().await?;
    db::integrations::delete_connection(&mut *tx, row.id).await?;
    audit(
        &mut *tx,
        workspace_id,
        &user,
        "integration.disconnected",
        row.id,
        json!({ "kind": "atlassian", "base_url": row.base_url }),
    )
    .await?;
    tx.commit().await?;
    state.integrations.forget_workspace(workspace_id);
    Ok(StatusCode::NO_CONTENT)
}

/// Check the stored credentials with Jira's `myself`. The outcome is saved
/// on the connection: a failure answers 200 with `status: failing` and the
/// reason in `last_check_error`.
#[utoipa::path(
    post,
    path = "/v1/workspaces/{workspace_id}/integrations/atlassian/test",
    tag = TAG,
    security(("session" = [])),
    params(("workspace_id" = Uuid, Path, description = "Workspace id")),
    responses(
        (status = 200, description = "The connection with the result of the check", body = AtlassianConnection),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "Caller may not manage integrations", body = ErrorBody),
        (status = 404, description = "Workspace not found", body = ErrorBody),
        (status = 409, description = "Not connected, or the stored token cannot be decrypted", body = ErrorBody),
        (status = 503, description = "Integrations are turned off on this server", body = ErrorBody),
    )
)]
pub async fn test(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(workspace_id): Path<Uuid>,
) -> ApiResult<Json<AtlassianConnection>> {
    user.authorize(&state, workspace_id, Permission::ManageIntegrations)
        .await?;
    let connection = integrations::connection(&state, workspace_id).await?;
    match connection.client.jira().myself().await {
        Ok(me) => {
            db::integrations::record_check(
                &state.db,
                connection.row.id,
                Some(&me.display_name),
                None,
            )
            .await?;
        }
        Err(error) => {
            let message = upstream(Product::Jira, error).to_string();
            db::integrations::record_check(&state.db, connection.row.id, None, Some(&message))
                .await?;
        }
    }
    Ok(Json(reload(&state, workspace_id).await?))
}

/// A Jira project, for the settings dropdown.
#[derive(Debug, Serialize, ToSchema)]
pub struct JiraProject {
    pub id: String,
    #[schema(example = "PAY")]
    pub key: String,
    pub name: String,
}

/// Jira projects the connected account can see.
#[utoipa::path(
    get,
    path = "/v1/workspaces/{workspace_id}/integrations/atlassian/jira/projects",
    tag = TAG,
    security(("session" = [])),
    params(("workspace_id" = Uuid, Path, description = "Workspace id")),
    responses(
        (status = 200, description = "Jira projects, by key", body = [JiraProject]),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "Caller may not manage integrations", body = ErrorBody),
        (status = 404, description = "Workspace not found, or Jira answered not found (`jira_not_found`)", body = ErrorBody),
        (status = 409, description = "Not connected", body = ErrorBody),
        (status = 429, description = "Jira is rate limiting (`jira_rate_limited`)", body = ErrorBody),
        (status = 502, description = "Jira refused the credentials or could not be reached", body = ErrorBody),
        (status = 503, description = "Integrations are turned off on this server", body = ErrorBody),
    )
)]
pub async fn jira_projects(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(workspace_id): Path<Uuid>,
) -> ApiResult<Json<Vec<JiraProject>>> {
    user.authorize(&state, workspace_id, Permission::ManageIntegrations)
        .await?;
    let connection = integrations::connection(&state, workspace_id).await?;
    let projects = match connection.client.jira().list_projects().await {
        Ok(projects) => projects,
        Err(error) => {
            integrations::note_failure(&state, &connection, &error).await;
            return Err(upstream(Product::Jira, error));
        }
    };
    Ok(Json(
        projects
            .into_iter()
            .map(|p| JiraProject {
                id: p.id,
                key: p.key,
                name: p.name,
            })
            .collect(),
    ))
}

/// A Jira issue type, for the settings dropdowns.
#[derive(Debug, Serialize, ToSchema)]
pub struct JiraIssueType {
    pub id: String,
    #[schema(example = "Bug")]
    pub name: String,
    pub description: Option<String>,
}

/// Issue types that can be created in a Jira project (sub-tasks left out).
#[utoipa::path(
    get,
    path = "/v1/workspaces/{workspace_id}/integrations/atlassian/jira/projects/{project_key}/issue-types",
    tag = TAG,
    security(("session" = [])),
    params(
        ("workspace_id" = Uuid, Path, description = "Workspace id"),
        ("project_key" = String, Path, description = "Jira project key, e.g. `PAY`"),
    ),
    responses(
        (status = 200, description = "Issue types", body = [JiraIssueType]),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "Caller may not manage integrations", body = ErrorBody),
        (status = 404, description = "Workspace or Jira project not found", body = ErrorBody),
        (status = 409, description = "Not connected", body = ErrorBody),
        (status = 422, description = "Not a Jira project key", body = ErrorBody),
        (status = 429, description = "Jira is rate limiting (`jira_rate_limited`)", body = ErrorBody),
        (status = 502, description = "Jira refused the credentials or could not be reached", body = ErrorBody),
        (status = 503, description = "Integrations are turned off on this server", body = ErrorBody),
    )
)]
pub async fn jira_issue_types(
    State(state): State<AppState>,
    user: CurrentUser,
    Path((workspace_id, project_key)): Path<(Uuid, String)>,
) -> ApiResult<Json<Vec<JiraIssueType>>> {
    user.authorize(&state, workspace_id, Permission::ManageIntegrations)
        .await?;
    let project_key = project_key.trim().to_ascii_uppercase();
    if !is_project_key(&project_key) {
        return Err(ApiError::invalid_field(
            "project_key",
            "must be a Jira project key such as PAY",
        ));
    }
    let connection = integrations::connection(&state, workspace_id).await?;
    let types = match connection.client.jira().issue_types(&project_key).await {
        Ok(types) => types,
        Err(error) => {
            integrations::note_failure(&state, &connection, &error).await;
            return Err(upstream(Product::Jira, error));
        }
    };
    Ok(Json(
        types
            .into_iter()
            .filter(|t| !t.subtask)
            .map(|t| JiraIssueType {
                id: t.id,
                name: t.name,
                description: t.description.filter(|d| !d.is_empty()),
            })
            .collect(),
    ))
}

/// A Confluence space, for the settings dropdown.
#[derive(Debug, Serialize, ToSchema)]
pub struct ConfluenceSpace {
    pub id: String,
    #[schema(example = "QA")]
    pub key: String,
    pub name: String,
}

/// Confluence spaces the connected account can see.
#[utoipa::path(
    get,
    path = "/v1/workspaces/{workspace_id}/integrations/atlassian/confluence/spaces",
    tag = TAG,
    security(("session" = [])),
    params(("workspace_id" = Uuid, Path, description = "Workspace id")),
    responses(
        (status = 200, description = "Spaces", body = [ConfluenceSpace]),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "Caller may not manage integrations", body = ErrorBody),
        (status = 404, description = "Workspace not found, or Confluence answered not found (`confluence_not_found`)", body = ErrorBody),
        (status = 409, description = "Not connected", body = ErrorBody),
        (status = 429, description = "Confluence is rate limiting (`confluence_rate_limited`)", body = ErrorBody),
        (status = 502, description = "Confluence refused the credentials or could not be reached", body = ErrorBody),
        (status = 503, description = "Integrations are turned off on this server", body = ErrorBody),
    )
)]
pub async fn confluence_spaces(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(workspace_id): Path<Uuid>,
) -> ApiResult<Json<Vec<ConfluenceSpace>>> {
    user.authorize(&state, workspace_id, Permission::ManageIntegrations)
        .await?;
    let connection = integrations::connection(&state, workspace_id).await?;
    let spaces = match connection.client.confluence().list_spaces().await {
        Ok(spaces) => spaces,
        Err(error) => {
            integrations::note_failure(&state, &connection, &error).await;
            return Err(upstream(Product::Confluence, error));
        }
    };
    Ok(Json(
        spaces
            .into_iter()
            .map(|s| ConfluenceSpace {
                id: s.id,
                key: s.key,
                name: s.name,
            })
            .collect(),
    ))
}

/// Where a project files Jira issues and publishes Confluence pages. The
/// whole set is replaced; `null` clears a setting.
#[derive(Debug, Deserialize, Validate, ToSchema)]
pub struct ProjectSettingsRequest {
    #[serde(default, deserialize_with = "trimmed_option")]
    #[schema(example = "PAY")]
    pub jira_project_key: Option<String>,
    #[serde(default)]
    pub jira_bug_issue_type: Option<IssueTypeRef>,
    #[serde(default)]
    pub jira_test_issue_type: Option<IssueTypeRef>,
    #[serde(default)]
    pub confluence_space: Option<SpaceRef>,
    /// Numeric page id; `null` publishes at the space's root.
    #[serde(default, deserialize_with = "trimmed_option")]
    pub confluence_parent_page_id: Option<String>,
}

fn is_numeric_id(raw: &str) -> bool {
    !raw.is_empty() && raw.len() <= 30 && raw.bytes().all(|b| b.is_ascii_digit())
}

fn check_settings(body: &ProjectSettingsRequest) -> Vec<FieldError> {
    let mut problems = Vec::new();
    if let Some(key) = &body.jira_project_key
        && !key.is_empty()
        && !is_project_key(&key.to_ascii_uppercase())
    {
        problems.push(FieldError::new(
            "jira_project_key",
            "must be a Jira project key such as PAY",
        ));
    }
    for (field, value) in [
        ("jira_bug_issue_type", &body.jira_bug_issue_type),
        ("jira_test_issue_type", &body.jira_test_issue_type),
    ] {
        if let Some(t) = value
            && (!is_numeric_id(t.id.trim())
                || t.name.trim().is_empty()
                || t.name.chars().count() > 100)
        {
            problems.push(FieldError::new(
                field,
                "must have a numeric id and a name of at most 100 characters",
            ));
        }
    }
    if let Some(space) = &body.confluence_space
        && (!is_numeric_id(space.id.trim()) || space.key.chars().count() > 255)
    {
        problems.push(FieldError::new(
            "confluence_space",
            "must have a numeric id and a key",
        ));
    }
    if let Some(parent) = &body.confluence_parent_page_id
        && !parent.is_empty()
        && !is_numeric_id(parent)
    {
        problems.push(FieldError::new(
            "confluence_parent_page_id",
            "must be a numeric page id",
        ));
    }
    problems
}

/// Set where a project files Jira issues and publishes Confluence pages.
/// The choices come from the Jira and Confluence listings; they are stored
/// as given.
#[utoipa::path(
    put,
    path = "/v1/workspaces/{workspace_id}/integrations/projects/{project_id}",
    tag = TAG,
    security(("session" = [])),
    params(
        ("workspace_id" = Uuid, Path, description = "Workspace id"),
        ("project_id" = Uuid, Path, description = "QA Hub project id"),
    ),
    request_body = ProjectSettingsRequest,
    responses(
        (status = 200, description = "The project's settings", body = ProjectIntegrationSettings),
        (status = 400, description = "Malformed request body", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "Caller may not manage integrations", body = ErrorBody),
        (status = 404, description = "Workspace or project not found", body = ErrorBody),
        (status = 422, description = "Invalid input", body = ErrorBody),
        (status = 503, description = "Integrations are turned off on this server", body = ErrorBody),
    )
)]
pub async fn project_settings(
    State(state): State<AppState>,
    user: CurrentUser,
    Path((workspace_id, project_id)): Path<(Uuid, Uuid)>,
    ValidatedJson(body): ValidatedJson<ProjectSettingsRequest>,
) -> ApiResult<Json<ProjectIntegrationSettings>> {
    user.authorize(&state, workspace_id, Permission::ManageIntegrations)
        .await?;
    integrations::keyring(&state.config.integrations)?;
    let project = db::projects::find(&state.db, workspace_id, project_id)
        .await?
        .ok_or(ApiError::NotFound("project"))?;
    let problems = check_settings(&body);
    if !problems.is_empty() {
        return Err(ApiError::Validation(problems));
    }
    let clean =
        |value: Option<String>| value.map(|v| v.trim().to_owned()).filter(|v| !v.is_empty());
    let row = ProjectSettingsRow {
        project_id: project.id,
        jira_project_key: clean(body.jira_project_key).map(|k| k.to_ascii_uppercase()),
        jira_bug_issue_type_id: body
            .jira_bug_issue_type
            .as_ref()
            .map(|t| t.id.trim().to_owned()),
        jira_bug_issue_type_name: body.jira_bug_issue_type.map(|t| t.name.trim().to_owned()),
        jira_test_issue_type_id: body
            .jira_test_issue_type
            .as_ref()
            .map(|t| t.id.trim().to_owned()),
        jira_test_issue_type_name: body.jira_test_issue_type.map(|t| t.name.trim().to_owned()),
        confluence_space_id: body
            .confluence_space
            .as_ref()
            .map(|s| s.id.trim().to_owned()),
        confluence_space_key: body.confluence_space.map(|s| s.key.trim().to_owned()),
        confluence_parent_page_id: clean(body.confluence_parent_page_id),
        updated_at: None,
    };
    let mut tx = state.db.begin().await?;
    db::integrations::upsert_project_settings(&mut *tx, workspace_id, &row, user.id).await?;
    db::audit::record(
        &mut *tx,
        AuditEntry {
            workspace_id,
            actor_id: user.id,
            action: "project.integrations_changed",
            entity_type: "project",
            entity_id: project.id,
            metadata: json!({
                "jira_project_key": row.jira_project_key,
                "jira_bug_issue_type": row.jira_bug_issue_type_name,
                "jira_test_issue_type": row.jira_test_issue_type_name,
                "confluence_space_id": row.confluence_space_id,
                "confluence_parent_page_id": row.confluence_parent_page_id,
            }),
        },
    )
    .await?;
    tx.commit().await?;
    Ok(Json(ProjectIntegrationSettings::from_parts(
        project.id,
        project.key,
        project.name,
        Some(row),
    )))
}
