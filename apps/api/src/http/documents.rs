//! Docs: QA documents (test plans, strategies, release reports) written in
//! Markdown, and their publication to Confluence.
//!
//! Routes live under `/v1/workspaces/{workspace_id}/documents`. Reading
//! needs `Permission::Read`; writing, deleting and publishing need
//! `Permission::WriteTests`, the permission that edits the test library,
//! since documents are part of the same test assets. Edits are guarded by
//! the document's version (`409 version_conflict`).

use axum::{
    Json,
    extract::{Path, Query, State, rejection::QueryRejection},
    http::StatusCode,
};
use qa_hub_atlassian::markdown_to_storage;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use time::OffsetDateTime;
use utoipa::{IntoParams, OpenApi, ToSchema};
use utoipa_axum::{router::OpenApiRouter, routes};
use uuid::Uuid;
use validator::Validate;

use crate::{
    auth::CurrentUser,
    db::{
        self,
        audit::AuditEntry,
        documents::{DocumentFields, DocumentFilter, DocumentRow, NewDocument, Published},
    },
    domain::{
        Permission,
        document::{self, DocumentKind, DocumentSource, title_from_markdown},
    },
    error::{ApiError, ApiResult, ErrorBody, FieldError},
    http::{
        test_cases::UserRef,
        test_cycles::{cycle_for, reports::cycle_export},
        validation::{ValidatedJson, double_option, trimmed_option},
    },
    integrations::{
        self,
        errors::{Product, not_configured, upstream},
    },
    state::AppState,
};

const TAG: &str = "documents";

#[derive(OpenApi)]
#[openapi(tags((
    name = TAG,
    description = "QA documents in Markdown (test plans, strategies, release reports) and their publication to Confluence"
)))]
struct DocumentsDoc;

/// The document routes, merged into the API router as one block.
pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::with_openapi(DocumentsDoc::openapi())
        .routes(routes!(list, create))
        .routes(routes!(create_from_markdown))
        .routes(routes!(create_from_cycle_report))
        .routes(routes!(get, update, delete))
        .routes(routes!(publish))
}

/// Where a document stands against its Confluence page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum SyncState {
    /// Never published.
    NotPublished,
    /// The page shows the current version.
    Published,
    /// Edited since the last publish.
    Outdated,
}

/// The document's Confluence page and when it was last published.
#[derive(Debug, Serialize, ToSchema)]
pub struct DocumentSync {
    pub state: SyncState,
    pub page_id: Option<String>,
    pub space_id: Option<String>,
    /// Where the page opens in Confluence.
    pub page_url: Option<String>,
    /// The document version last published.
    pub published_version: Option<i32>,
    /// The page's version number in Confluence after that publish.
    pub remote_version: Option<i32>,
    #[serde(with = "time::serde::rfc3339::option")]
    pub published_at: Option<OffsetDateTime>,
    pub published_by: Option<UserRef>,
    /// Why the last publish failed; `null` after a success.
    pub last_error: Option<String>,
}

/// The project a document belongs to.
#[derive(Debug, Serialize, ToSchema)]
pub struct DocumentProject {
    pub id: Uuid,
    #[schema(example = "CHK")]
    pub key: String,
}

/// A document without its body, for lists.
#[derive(Debug, Serialize, ToSchema)]
pub struct DocumentSummary {
    pub id: Uuid,
    /// `null` for a workspace-wide document.
    pub project: Option<DocumentProject>,
    #[schema(example = "Release 2.3 test plan")]
    pub title: String,
    pub kind: DocumentKind,
    pub source: DocumentSource,
    /// Send it back when updating; every edit increments it.
    pub version: i32,
    pub created_by: Option<UserRef>,
    pub updated_by: Option<UserRef>,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    pub updated_at: OffsetDateTime,
    pub sync: DocumentSync,
}

/// A document with its Markdown body.
#[derive(Debug, Serialize, ToSchema)]
pub struct Document {
    #[serde(flatten)]
    pub summary: DocumentSummary,
    /// Markdown (GitHub flavour).
    pub body: String,
    /// Where it came from, e.g. the cycle or the AI run.
    #[schema(value_type = Option<Object>)]
    pub source_meta: Option<Value>,
}

fn summary_of(row: &DocumentRow) -> DocumentSummary {
    let state = match row.published_version {
        None => SyncState::NotPublished,
        Some(published) if published >= row.version => SyncState::Published,
        Some(_) => SyncState::Outdated,
    };
    DocumentSummary {
        id: row.id,
        project: row
            .project_id
            .zip(row.project_key.clone())
            .map(|(id, key)| DocumentProject { id, key }),
        title: row.title.clone(),
        kind: row.kind,
        source: row.source,
        version: row.version,
        created_by: UserRef::from_parts(row.created_by, row.created_by_name.clone()),
        updated_by: UserRef::from_parts(row.updated_by, row.updated_by_name.clone()),
        created_at: row.created_at,
        updated_at: row.updated_at,
        sync: DocumentSync {
            state,
            page_id: row.confluence_page_id.clone(),
            space_id: row.confluence_space_id.clone(),
            page_url: row.confluence_page_url.clone(),
            published_version: row.published_version,
            remote_version: row.remote_version,
            published_at: row.published_at,
            published_by: UserRef::from_parts(row.published_by, row.published_by_name.clone()),
            last_error: row.last_sync_error.clone(),
        },
    }
}

impl From<DocumentRow> for Document {
    fn from(row: DocumentRow) -> Self {
        Self {
            summary: summary_of(&row),
            body: row.body,
            source_meta: row.source_meta,
        }
    }
}

async fn load(state: &AppState, workspace_id: Uuid, id: Uuid) -> ApiResult<DocumentRow> {
    db::documents::find(&state.db, workspace_id, id)
        .await?
        .ok_or(ApiError::NotFound("document"))
}

/// Checks the fields and that the project, when given, is in the workspace.
async fn checked(
    state: &AppState,
    workspace_id: Uuid,
    fields: DocumentFields,
) -> ApiResult<DocumentFields> {
    let mut problems: Vec<FieldError> = document::problems(&fields.title, &fields.body)
        .into_iter()
        .map(|(field, message)| FieldError::new(field, message))
        .collect();
    if let Some(project_id) = fields.project_id
        && db::projects::find(&state.db, workspace_id, project_id)
            .await?
            .is_none()
    {
        problems.push(FieldError::new(
            "project_id",
            "is not a project of this workspace",
        ));
    }
    if problems.is_empty() {
        Ok(DocumentFields {
            title: fields.title.trim().to_owned(),
            ..fields
        })
    } else {
        Err(ApiError::Validation(problems))
    }
}

async fn audit(
    db: impl sqlx::PgExecutor<'_>,
    workspace_id: Uuid,
    user: &CurrentUser,
    action: &str,
    id: Uuid,
    metadata: Value,
) -> ApiResult<()> {
    db::audit::record(
        db,
        AuditEntry {
            workspace_id,
            actor_id: user.id,
            action,
            entity_type: "document",
            entity_id: id,
            metadata,
        },
    )
    .await?;
    Ok(())
}

/// Inserts a document and returns it, with its audit entry.
async fn insert(
    state: &AppState,
    workspace_id: Uuid,
    user: &CurrentUser,
    fields: DocumentFields,
    source: DocumentSource,
    source_meta: Option<Value>,
) -> ApiResult<(StatusCode, Json<Document>)> {
    let fields = checked(state, workspace_id, fields).await?;
    let mut tx = state.db.begin().await?;
    let id = db::documents::insert(
        &mut *tx,
        NewDocument {
            workspace_id,
            project_id: fields.project_id,
            title: &fields.title,
            kind: fields.kind,
            body: &fields.body,
            source,
            source_meta,
            created_by: Some(user.id),
            at: None,
        },
    )
    .await?;
    audit(
        &mut *tx,
        workspace_id,
        user,
        "document.created",
        id,
        json!({ "title": fields.title, "kind": fields.kind, "source": source }),
    )
    .await?;
    tx.commit().await?;
    Ok((
        StatusCode::CREATED,
        Json(load(state, workspace_id, id).await?.into()),
    ))
}

#[derive(Debug, Default, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct DocumentQuery {
    /// Kinds, comma-separated, e.g. `test_plan,test_strategy`.
    pub kind: Option<String>,
    /// Only documents of this project.
    pub project_id: Option<Uuid>,
}

/// List the workspace's documents, most recently changed first.
#[utoipa::path(
    get,
    path = "/v1/workspaces/{workspace_id}/documents",
    tag = TAG,
    security(("session" = [])),
    params(("workspace_id" = Uuid, Path, description = "Workspace id"), DocumentQuery),
    responses(
        (status = 200, description = "Documents without their bodies", body = [DocumentSummary]),
        (status = 400, description = "Malformed query string", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 404, description = "Workspace not found", body = ErrorBody),
        (status = 422, description = "Unknown kind", body = ErrorBody),
    )
)]
pub async fn list(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(workspace_id): Path<Uuid>,
    query: Result<Query<DocumentQuery>, QueryRejection>,
) -> ApiResult<Json<Vec<DocumentSummary>>> {
    let Query(query) = query.map_err(|rejection| ApiError::BadRequest(rejection.body_text()))?;
    user.authorize(&state, workspace_id, Permission::Read)
        .await?;
    let kinds = query
        .kind
        .as_deref()
        .unwrap_or_default()
        .split(',')
        .map(str::trim)
        .filter(|kind| !kind.is_empty())
        .map(|kind| {
            DocumentKind::parse(kind).ok_or_else(|| {
                ApiError::invalid_field("kind", format!("{kind:?} is not a document kind"))
            })
        })
        .collect::<ApiResult<Vec<_>>>()?;
    let rows = db::documents::list(
        &state.db,
        workspace_id,
        &DocumentFilter {
            kinds,
            project_id: query.project_id,
        },
    )
    .await?;
    Ok(Json(rows.iter().map(summary_of).collect()))
}

/// A new document.
#[derive(Debug, Deserialize, Validate, ToSchema)]
pub struct CreateDocumentRequest {
    #[schema(example = "Release 2.3 test plan")]
    pub title: String,
    #[serde(default)]
    pub kind: DocumentKind,
    pub project_id: Option<Uuid>,
    /// Markdown.
    #[serde(default)]
    pub body: String,
}

/// Create a document.
#[utoipa::path(
    post,
    path = "/v1/workspaces/{workspace_id}/documents",
    tag = TAG,
    security(("session" = [])),
    params(("workspace_id" = Uuid, Path, description = "Workspace id")),
    request_body = CreateDocumentRequest,
    responses(
        (status = 201, description = "The new document", body = Document),
        (status = 400, description = "Malformed request body", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "Caller may not write tests", body = ErrorBody),
        (status = 404, description = "Workspace not found", body = ErrorBody),
        (status = 422, description = "Invalid input", body = ErrorBody),
    )
)]
pub async fn create(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(workspace_id): Path<Uuid>,
    ValidatedJson(body): ValidatedJson<CreateDocumentRequest>,
) -> ApiResult<(StatusCode, Json<Document>)> {
    user.authorize(&state, workspace_id, Permission::WriteTests)
        .await?;
    insert(
        &state,
        workspace_id,
        &user,
        DocumentFields {
            project_id: body.project_id,
            title: body.title,
            kind: body.kind,
            body: body.body,
        },
        DocumentSource::Manual,
        None,
    )
    .await
}

/// Markdown produced elsewhere, such as a document AI Studio generated.
#[derive(Debug, Deserialize, Validate, ToSchema)]
pub struct DocumentFromMarkdownRequest {
    /// The whole document.
    pub markdown: String,
    /// Defaults to the first `#` or `##` heading, then to "Untitled document".
    #[serde(default, deserialize_with = "trimmed_option")]
    pub title: Option<String>,
    #[serde(default)]
    pub kind: DocumentKind,
    pub project_id: Option<Uuid>,
    /// The agent run that produced it, kept in `source_meta`.
    pub source_run_id: Option<Uuid>,
}

/// Save Markdown as a new document, e.g. one generated in AI Studio. The
/// document is marked `source: ai`.
#[utoipa::path(
    post,
    path = "/v1/workspaces/{workspace_id}/documents/from-markdown",
    tag = TAG,
    security(("session" = [])),
    params(("workspace_id" = Uuid, Path, description = "Workspace id")),
    request_body = DocumentFromMarkdownRequest,
    responses(
        (status = 201, description = "The new document", body = Document),
        (status = 400, description = "Malformed request body", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "Caller may not write tests", body = ErrorBody),
        (status = 404, description = "Workspace not found", body = ErrorBody),
        (status = 422, description = "Invalid input", body = ErrorBody),
    )
)]
pub async fn create_from_markdown(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(workspace_id): Path<Uuid>,
    ValidatedJson(body): ValidatedJson<DocumentFromMarkdownRequest>,
) -> ApiResult<(StatusCode, Json<Document>)> {
    user.authorize(&state, workspace_id, Permission::WriteTests)
        .await?;
    let title = body
        .title
        .filter(|t| !t.is_empty())
        .or_else(|| title_from_markdown(&body.markdown))
        .unwrap_or_else(|| "Untitled document".into());
    let meta = body
        .source_run_id
        .map(|run_id| json!({ "agent_run_id": run_id }));
    insert(
        &state,
        workspace_id,
        &user,
        DocumentFields {
            project_id: body.project_id,
            title,
            kind: body.kind,
            body: body.markdown,
        },
        DocumentSource::Ai,
        meta,
    )
    .await
}

/// The cycle whose report becomes a document.
#[derive(Debug, Deserialize, Validate, ToSchema)]
pub struct DocumentFromCycleRequest {
    pub project_id: Uuid,
    /// Cycle id, or its key such as `CHK-C3`.
    #[schema(example = "CHK-C3")]
    pub cycle_id: String,
}

/// Create a release test report from a cycle report: the same Markdown as
/// the report's export, ready to edit and publish.
#[utoipa::path(
    post,
    path = "/v1/workspaces/{workspace_id}/documents/from-cycle-report",
    tag = TAG,
    security(("session" = [])),
    params(("workspace_id" = Uuid, Path, description = "Workspace id")),
    request_body = DocumentFromCycleRequest,
    responses(
        (status = 201, description = "The new document", body = Document),
        (status = 400, description = "Malformed request body", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "Caller may not write tests", body = ErrorBody),
        (status = 404, description = "Workspace, project or cycle not found", body = ErrorBody),
    )
)]
pub async fn create_from_cycle_report(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(workspace_id): Path<Uuid>,
    ValidatedJson(body): ValidatedJson<DocumentFromCycleRequest>,
) -> ApiResult<(StatusCode, Json<Document>)> {
    user.authorize(&state, workspace_id, Permission::WriteTests)
        .await?;
    let (project, cycle) = cycle_for(
        &state,
        &user,
        workspace_id,
        body.project_id,
        &body.cycle_id,
        Permission::Read,
    )
    .await?;
    let export = cycle_export(&state, &project, &cycle).await?;
    let title: String = format!("Test report: {} ({})", cycle.name, cycle.key)
        .chars()
        .take(document::TITLE_MAX)
        .collect();
    insert(
        &state,
        workspace_id,
        &user,
        DocumentFields {
            project_id: Some(project.id),
            title,
            kind: DocumentKind::ReleaseTestReport,
            body: export.to_markdown(),
        },
        DocumentSource::CycleReport,
        Some(json!({ "cycle_id": cycle.id, "cycle_key": cycle.key })),
    )
    .await
}

/// A document with its body.
#[utoipa::path(
    get,
    path = "/v1/workspaces/{workspace_id}/documents/{document_id}",
    tag = TAG,
    security(("session" = [])),
    params(
        ("workspace_id" = Uuid, Path, description = "Workspace id"),
        ("document_id" = Uuid, Path, description = "Document id"),
    ),
    responses(
        (status = 200, description = "The document", body = Document),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 404, description = "Workspace or document not found", body = ErrorBody),
    )
)]
pub async fn get(
    State(state): State<AppState>,
    user: CurrentUser,
    Path((workspace_id, id)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<Document>> {
    user.authorize(&state, workspace_id, Permission::Read)
        .await?;
    Ok(Json(load(&state, workspace_id, id).await?.into()))
}

/// Changes to a document; omitted fields keep their value.
#[derive(Debug, Deserialize, Validate, ToSchema)]
pub struct UpdateDocumentRequest {
    /// The version the change was made on; when it is no longer current the
    /// update is refused with `409 version_conflict`.
    pub version: i32,
    pub title: Option<String>,
    pub kind: Option<DocumentKind>,
    pub body: Option<String>,
    /// `null` makes it a workspace-wide document.
    #[serde(default, deserialize_with = "double_option")]
    #[schema(value_type = Option<Uuid>)]
    pub project_id: Option<Option<Uuid>>,
}

/// Edit a document.
#[utoipa::path(
    patch,
    path = "/v1/workspaces/{workspace_id}/documents/{document_id}",
    tag = TAG,
    security(("session" = [])),
    params(
        ("workspace_id" = Uuid, Path, description = "Workspace id"),
        ("document_id" = Uuid, Path, description = "Document id"),
    ),
    request_body = UpdateDocumentRequest,
    responses(
        (status = 200, description = "The document after the change", body = Document),
        (status = 400, description = "Malformed request body", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "Caller may not write tests", body = ErrorBody),
        (status = 404, description = "Workspace or document not found", body = ErrorBody),
        (status = 409, description = "The document changed since `version` (`version_conflict`)", body = ErrorBody),
        (status = 422, description = "Invalid input", body = ErrorBody),
    )
)]
pub async fn update(
    State(state): State<AppState>,
    user: CurrentUser,
    Path((workspace_id, id)): Path<(Uuid, Uuid)>,
    ValidatedJson(body): ValidatedJson<UpdateDocumentRequest>,
) -> ApiResult<Json<Document>> {
    user.authorize(&state, workspace_id, Permission::WriteTests)
        .await?;
    let row = load(&state, workspace_id, id).await?;
    let current = DocumentFields {
        project_id: row.project_id,
        title: row.title.clone(),
        kind: row.kind,
        body: row.body.clone(),
    };
    let next = DocumentFields {
        project_id: body.project_id.unwrap_or(row.project_id),
        title: body.title.unwrap_or_else(|| row.title.clone()),
        kind: body.kind.unwrap_or(row.kind),
        body: body.body.unwrap_or_else(|| row.body.clone()),
    };
    let next = checked(&state, workspace_id, next).await?;

    let mut tx = state.db.begin().await?;
    let version = db::documents::lock(&mut *tx, workspace_id, id)
        .await?
        .ok_or(ApiError::NotFound("document"))?;
    // `row` was read before the lock: if a save landed in between, the fields
    // merged above are stale, so this is a conflict even when the client
    // sent the newest version.
    if version != body.version || version != row.version {
        return Err(ApiError::VersionConflict(format!(
            "\"{}\" was changed by someone else: you edited version {}, the current version is {version}",
            row.title, body.version
        )));
    }
    if next != current {
        let version = db::documents::update(&mut *tx, id, version, &next, user.id).await?;
        audit(
            &mut *tx,
            workspace_id,
            &user,
            "document.updated",
            id,
            json!({ "title": next.title, "version": version }),
        )
        .await?;
    }
    tx.commit().await?;
    Ok(Json(load(&state, workspace_id, id).await?.into()))
}

/// Delete a document. Its Confluence page, if any, is left in place.
#[utoipa::path(
    delete,
    path = "/v1/workspaces/{workspace_id}/documents/{document_id}",
    tag = TAG,
    security(("session" = [])),
    params(
        ("workspace_id" = Uuid, Path, description = "Workspace id"),
        ("document_id" = Uuid, Path, description = "Document id"),
    ),
    responses(
        (status = 204, description = "Deleted"),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "Caller may not write tests", body = ErrorBody),
        (status = 404, description = "Workspace or document not found", body = ErrorBody),
    )
)]
pub async fn delete(
    State(state): State<AppState>,
    user: CurrentUser,
    Path((workspace_id, id)): Path<(Uuid, Uuid)>,
) -> ApiResult<StatusCode> {
    user.authorize(&state, workspace_id, Permission::WriteTests)
        .await?;
    let row = load(&state, workspace_id, id).await?;
    let mut tx = state.db.begin().await?;
    db::documents::delete(&mut *tx, id).await?;
    audit(
        &mut *tx,
        workspace_id,
        &user,
        "document.deleted",
        id,
        json!({ "title": row.title, "confluence_page_id": row.confluence_page_id }),
    )
    .await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Options of a publish.
#[derive(Debug, Default, Deserialize, Validate, ToSchema)]
pub struct PublishDocumentRequest {
    /// Overwrite the page even though someone edited it in Confluence since
    /// the last publish.
    #[serde(default)]
    pub force: bool,
}

fn confluence_conflict(remote: u32, stored: i32) -> ApiError {
    ApiError::Coded {
        status: StatusCode::CONFLICT,
        code: "confluence_conflict",
        message: format!(
            "The page was edited in Confluence since QA Hub last published it (page version {remote}, QA Hub published version {stored}). Publish with force=true to overwrite those changes."
        ),
        fields: Vec::new(),
    }
}

/// Publish a document to Confluence as storage format: a new page under the
/// project's configured space and parent page, or an update of the page
/// published before. When the page changed in Confluence since the last
/// publish, the request fails with `409 confluence_conflict` unless `force`
/// is set.
#[utoipa::path(
    post,
    path = "/v1/workspaces/{workspace_id}/documents/{document_id}/publish",
    tag = TAG,
    security(("session" = [])),
    params(
        ("workspace_id" = Uuid, Path, description = "Workspace id"),
        ("document_id" = Uuid, Path, description = "Document id"),
    ),
    request_body = PublishDocumentRequest,
    responses(
        (status = 200, description = "The document with its sync state", body = Document),
        (status = 400, description = "Malformed request body", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "Caller may not write tests", body = ErrorBody),
        (status = 404, description = "Workspace or document not found, or the parent page or space is gone (`confluence_not_found`)", body = ErrorBody),
        (status = 409, description = "The page changed in Confluence (`confluence_conflict`), or no project with a Confluence space (`integration_not_configured`), or Atlassian is not connected", body = ErrorBody),
        (status = 422, description = "Confluence rejected the page (`confluence_validation`), e.g. a title already used in the space", body = ErrorBody),
        (status = 429, description = "Confluence is rate limiting (`confluence_rate_limited`)", body = ErrorBody),
        (status = 502, description = "Confluence refused the credentials or could not be reached", body = ErrorBody),
        (status = 503, description = "Integrations are turned off on this server", body = ErrorBody),
    )
)]
pub async fn publish(
    State(state): State<AppState>,
    user: CurrentUser,
    Path((workspace_id, id)): Path<(Uuid, Uuid)>,
    ValidatedJson(body): ValidatedJson<PublishDocumentRequest>,
) -> ApiResult<Json<Document>> {
    user.authorize(&state, workspace_id, Permission::WriteTests)
        .await?;
    integrations::keyring(&state.config.integrations)?;
    let row = load(&state, workspace_id, id).await?;
    let settings = match row.project_id {
        Some(project_id) => db::integrations::project_settings(&state.db, project_id).await?,
        None => None,
    };
    let Some(space_id) = settings
        .as_ref()
        .and_then(|s| s.confluence_space_id.clone())
    else {
        return Err(not_configured(
            "a project for this document and a Confluence space for that project",
        ));
    };
    let parent_id = settings.and_then(|s| s.confluence_parent_page_id);
    let connection = integrations::connection(&state, workspace_id).await?;
    let confluence = connection.client.confluence();
    let storage = markdown_to_storage(&row.body);

    let result = async {
        // An update needs the page's current version, which also shows
        // whether someone edited it in Confluence since our last publish.
        let existing = match &row.confluence_page_id {
            Some(page_id) => match confluence.get_page(page_id).await {
                Ok(page) => Some(page),
                // Deleted in Confluence: publish a new page.
                Err(qa_hub_atlassian::Error::NotFound { .. }) => None,
                Err(error) => return Err(error),
            },
            None => None,
        };
        match existing {
            Some(page) => {
                let stored = row.remote_version.unwrap_or(0);
                if i64::from(page.version) > i64::from(stored) && !body.force {
                    return Ok(Err(confluence_conflict(page.version, stored)));
                }
                confluence
                    .update_page(&page.id, &row.title, &storage, page.version)
                    .await
                    .map(Ok)
            }
            None => confluence
                .create_page(&space_id, parent_id.as_deref(), &row.title, &storage)
                .await
                .map(Ok),
        }
    }
    .await;

    let page = match result {
        Ok(Ok(page)) => page,
        Ok(Err(conflict)) => return Err(conflict),
        Err(error) => {
            integrations::note_failure(&state, &connection, &error).await;
            let api_error = upstream(Product::Confluence, error);
            db::documents::record_sync_error(&state.db, id, &api_error.to_string()).await?;
            return Err(api_error);
        }
    };

    let remote_version = i32::try_from(page.version).unwrap_or(i32::MAX);
    let mut tx = state.db.begin().await?;
    db::documents::record_published(
        &mut *tx,
        id,
        Published {
            page_id: &page.id,
            space_id: &page.space_id,
            page_url: page.url.as_deref(),
            published_version: row.version,
            remote_version,
            published_by: user.id,
        },
    )
    .await?;
    audit(
        &mut *tx,
        workspace_id,
        &user,
        "document.published",
        id,
        json!({
            "title": row.title,
            "version": row.version,
            "page_id": page.id,
            "page_version": remote_version,
            "forced": body.force,
        }),
    )
    .await?;
    tx.commit().await?;
    Ok(Json(load(&state, workspace_id, id).await?.into()))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    fn row(version: i32, published: Option<i32>) -> DocumentRow {
        DocumentRow {
            id: Uuid::nil(),
            workspace_id: Uuid::nil(),
            project_id: None,
            project_key: None,
            title: "Plan".into(),
            kind: DocumentKind::TestPlan,
            body: String::new(),
            source: DocumentSource::Manual,
            source_meta: None,
            version,
            created_by: None,
            created_by_name: None,
            updated_by: None,
            updated_by_name: None,
            created_at: OffsetDateTime::UNIX_EPOCH,
            updated_at: OffsetDateTime::UNIX_EPOCH,
            confluence_page_id: None,
            confluence_space_id: None,
            confluence_page_url: None,
            published_version: published,
            remote_version: None,
            published_at: None,
            published_by: None,
            published_by_name: None,
            last_sync_error: None,
        }
    }

    #[test]
    fn sync_state_follows_the_published_version() {
        assert_eq!(
            summary_of(&row(1, None)).sync.state,
            SyncState::NotPublished
        );
        assert_eq!(
            summary_of(&row(3, Some(3))).sync.state,
            SyncState::Published
        );
        assert_eq!(summary_of(&row(4, Some(3))).sync.state, SyncState::Outdated);
    }
}
