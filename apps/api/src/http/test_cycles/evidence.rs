//! Evidence files of an execution: upload, authorized download, delete.
//! See ADR 0008 for why downloads go through the API and how files are
//! recognised.

use axum::{
    Json,
    body::Bytes,
    extract::{Multipart, Path, State, multipart::MultipartError},
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
};
use serde::Serialize;
use serde_json::json;
use sha2::{Digest, Sha256};
use time::OffsetDateTime;
use utoipa::ToSchema;
use uuid::Uuid;

use super::execution_for;
use crate::{
    auth::CurrentUser,
    db::{self, audit::AuditEntry, evidence::EvidenceRow},
    domain::{
        Permission,
        evidence::{EvidenceKind, ascii_filename, encoded_filename, sanitize_filename, sniff},
    },
    error::{ApiError, ApiResult, ErrorBody},
    http::{tags, test_cases::UserRef},
    state::AppState,
    storage::ObjectKey,
};

/// An evidence file's metadata. Its bytes are at `url`.
#[derive(Debug, Serialize, ToSchema)]
pub struct Evidence {
    pub id: Uuid,
    /// Sanitized: no path, no characters that break headers.
    #[schema(example = "checkout-error.png")]
    pub filename: String,
    /// Recognised from the file's content, not from what the client claimed.
    #[schema(example = "image/png")]
    pub content_type: String,
    pub size_bytes: i64,
    /// Hex SHA-256 of the content.
    pub sha256: String,
    /// Images can be shown inline; other files download.
    pub is_image: bool,
    /// The attempt it was attached to.
    pub attempt: i32,
    /// The step it belongs to, from 1; `null` for the execution as a whole.
    pub step_position: Option<i32>,
    pub uploaded_by: Option<UserRef>,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    /// API path that serves the file (prefix it with the API's base URL).
    pub url: String,
}

impl Evidence {
    pub(super) fn from_row(row: EvidenceRow, project_id: Uuid) -> Self {
        let is_image =
            EvidenceKind::from_content_type(&row.content_type).is_some_and(EvidenceKind::is_image);
        Self {
            url: format!(
                "/v1/workspaces/{}/projects/{project_id}/executions/{}/evidence/{}",
                row.workspace_id, row.execution_id, row.id
            ),
            id: row.id,
            filename: row.filename,
            content_type: row.content_type,
            size_bytes: row.size_bytes,
            sha256: row.sha256,
            is_image,
            attempt: row.attempt,
            step_position: row.step_position,
            uploaded_by: UserRef::from_parts(row.uploaded_by, row.uploaded_by_name),
            created_at: row.created_at,
        }
    }
}

/// Deletes objects whose rows are gone. A failure leaves an orphaned object
/// (logged), never a row pointing at nothing.
pub(super) async fn delete_objects(state: &AppState, keys: Vec<String>) {
    for key in keys {
        let Some(key) = ObjectKey::parse(&key) else {
            continue;
        };
        if let Err(error) = state.storage.delete(&key).await {
            tracing::warn!(%key, %error, "could not delete an evidence object; it is now orphaned");
        }
    }
}

/// Longest `step` form field read, in bytes.
const STEP_FIELD_MAX: usize = 16;

fn multipart_error(error: &MultipartError) -> ApiError {
    ApiError::BadRequest(format!(
        "the upload could not be read: {}",
        error.body_text()
    ))
}

/// The form fields of an upload.
#[derive(Debug, ToSchema)]
#[allow(dead_code)]
pub struct EvidenceUpload {
    /// The file. Its type is recognised from its content: PNG, JPEG, GIF,
    /// WebP, PDF, MP4, WebM, ZIP, JSON or UTF-8 text.
    #[schema(value_type = String, format = Binary)]
    pub file: Vec<u8>,
    /// Attach it to this step (from 1) instead of the whole execution.
    pub step: Option<i32>,
}

/// Upload a screenshot, log, video or other file as evidence of the current
/// attempt, starting the first attempt if there is none.
///
/// Sent as `multipart/form-data` with a `file` field and an optional `step`.
/// The size cap is 20 MiB unless configured otherwise (`EVIDENCE_MAX_BYTES`).
#[utoipa::path(
    post,
    path = "/v1/workspaces/{workspace_id}/projects/{project_id}/executions/{execution_id}/evidence",
    tag = tags::TEST_CYCLES,
    security(("session" = [])),
    params(
        ("workspace_id" = Uuid, Path, description = "Workspace id"),
        ("project_id" = Uuid, Path, description = "Project id"),
        ("execution_id" = Uuid, Path, description = "Execution id"),
    ),
    request_body(content = EvidenceUpload, content_type = "multipart/form-data"),
    responses(
        (status = 201, description = "File stored", body = Evidence),
        (status = 400, description = "Not multipart, no `file` field, or an unreadable body", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "Caller may not execute tests", body = ErrorBody),
        (status = 404, description = "Workspace, project, execution or step not found", body = ErrorBody),
        (status = 409, description = "The project or the cycle is archived", body = ErrorBody),
        (status = 413, description = "The file is over the size cap (`payload_too_large`)", body = ErrorBody),
        (status = 415, description = "The content is not an accepted kind (`unsupported_media_type`)", body = ErrorBody),
        (status = 422, description = "The file is empty or `step` is not a number", body = ErrorBody),
    )
)]
pub async fn upload(
    State(state): State<AppState>,
    user: CurrentUser,
    Path((workspace_id, project_id, execution_id)): Path<(Uuid, Uuid, Uuid)>,
    multipart: Result<Multipart, axum::extract::multipart::MultipartRejection>,
) -> ApiResult<(StatusCode, Json<Evidence>)> {
    let (project, cycle, _) = execution_for(
        &state,
        &user,
        workspace_id,
        project_id,
        execution_id,
        Permission::ExecuteTests,
    )
    .await?;
    let mut multipart = multipart.map_err(|rejection| {
        ApiError::BadRequest(format!(
            "send the file as multipart/form-data: {}",
            rejection.body_text()
        ))
    })?;

    let cap = state.config.evidence_max_bytes;
    let mut file: Option<(String, Vec<u8>)> = None;
    let mut step: Option<i32> = None;
    while let Some(mut field) = multipart
        .next_field()
        .await
        .map_err(|e| multipart_error(&e))?
    {
        match field.name() {
            Some("file") if file.is_none() => {
                let name = field.file_name().unwrap_or_default().to_owned();
                let mut bytes = Vec::new();
                while let Some(chunk) = field.chunk().await.map_err(|e| multipart_error(&e))? {
                    if bytes.len() + chunk.len() > cap {
                        return Err(ApiError::PayloadTooLarge(format!(
                            "the file is larger than {} MiB",
                            cap / (1024 * 1024)
                        )));
                    }
                    bytes.extend_from_slice(&chunk);
                }
                file = Some((name, bytes));
            }
            Some("step") => {
                // A step number is a few bytes; stop reading anything longer.
                let mut raw = Vec::new();
                while let Some(chunk) = field.chunk().await.map_err(|e| multipart_error(&e))? {
                    raw.extend_from_slice(&chunk);
                    if raw.len() > STEP_FIELD_MAX {
                        return Err(ApiError::invalid_field("step", "must be a step number"));
                    }
                }
                let text = String::from_utf8_lossy(&raw);
                let text = text.trim();
                if !text.is_empty() {
                    step =
                        Some(text.parse().map_err(|_| {
                            ApiError::invalid_field("step", "must be a step number")
                        })?);
                }
            }
            _ => {
                return Err(ApiError::BadRequest(
                    "the form may only hold one `file` and an optional `step`".into(),
                ));
            }
        }
    }
    let Some((raw_name, bytes)) = file else {
        return Err(ApiError::BadRequest("the form has no `file` field".into()));
    };
    if bytes.is_empty() {
        return Err(ApiError::invalid_field("file", "is empty"));
    }
    let kind = sniff(&bytes).ok_or(ApiError::UnsupportedMediaType)?;
    let filename = sanitize_filename(&raw_name, kind);
    let sha256 = hex::encode(Sha256::digest(&bytes));
    let size = i64::try_from(bytes.len()).unwrap_or(i64::MAX);

    let mut tx = state.db.begin().await?;
    if !db::test_executions::lock(&mut *tx, project.id, execution_id).await? {
        return Err(ApiError::NotFound("execution"));
    }
    let execution = db::test_executions::find(&mut *tx, project.id, execution_id)
        .await?
        .ok_or(ApiError::NotFound("execution"))?;
    let run = match db::test_executions::latest_run(&mut *tx, execution.id).await? {
        Some(run) => run,
        None => {
            db::test_executions::insert_run(
                &mut *tx,
                execution.id,
                1,
                execution.case_version,
                user.id,
                None,
            )
            .await?;
            db::test_executions::sync_summary(&mut *tx, execution.id).await?;
            db::test_cycles::start_if_planned(&mut *tx, cycle.id).await?;
            db::test_executions::latest_run(&mut *tx, execution.id)
                .await?
                .ok_or(ApiError::NotFound("execution"))?
        }
    };
    if let Some(position) = step {
        let (_, snapshot) = db::test_cases::version(&mut *tx, execution.case_id, run.case_version)
            .await?
            .ok_or(ApiError::NotFound("version"))?;
        let steps = snapshot["steps"].as_array().map_or(0, Vec::len);
        if position < 1 || usize::try_from(position).map_or(true, |p| p > steps) {
            return Err(ApiError::NotFound("step"));
        }
    }

    // The object is written before the row commits: a failed commit leaves
    // an orphaned object, but a row never points at a missing one.
    let key = ObjectKey::new_evidence(workspace_id);
    state
        .storage
        .put(&key, Bytes::from(bytes), kind.content_type())
        .await
        .map_err(|error| ApiError::Internal(anyhow::anyhow!(error)))?;
    let result = async {
        let evidence_id = db::evidence::insert(
            &mut *tx,
            db::evidence::NewEvidence {
                workspace_id,
                execution_id: execution.id,
                run_id: run.id,
                step_position: step,
                object_key: key.as_str(),
                filename: &filename,
                content_type: kind.content_type(),
                size_bytes: size,
                sha256: &sha256,
                uploaded_by: user.id,
                at: None,
            },
        )
        .await?;
        db::audit::record(
            &mut *tx,
            AuditEntry {
                workspace_id,
                actor_id: user.id,
                action: "evidence.uploaded",
                entity_type: "evidence",
                entity_id: evidence_id,
                metadata: json!({
                    "cycle": cycle.key,
                    "case": execution.case_key,
                    "filename": filename,
                    "content_type": kind.content_type(),
                    "size_bytes": size,
                    "step": step,
                }),
            },
        )
        .await?;
        let row = db::evidence::find(&mut *tx, execution.id, evidence_id)
            .await?
            .ok_or(ApiError::NotFound("evidence"))?;
        tx.commit().await?;
        Ok::<_, ApiError>(row)
    }
    .await;
    match result {
        Ok(row) => Ok((
            StatusCode::CREATED,
            Json(Evidence::from_row(row, project.id)),
        )),
        Err(error) => {
            delete_objects(&state, vec![key.as_str().to_owned()]).await;
            Err(error)
        }
    }
}

/// The policy sent with every download: nothing in the response may run or
/// load anything, so even a file that slipped past the type check cannot
/// act as a page on the app's origin.
const DOWNLOAD_CSP: &str =
    "default-src 'none'; img-src 'self'; media-src 'self'; style-src 'unsafe-inline'; sandbox";

/// Download an evidence file. Images are sent `inline` (for thumbnails and
/// the lightbox); everything else as an `attachment`.
#[utoipa::path(
    get,
    path = "/v1/workspaces/{workspace_id}/projects/{project_id}/executions/{execution_id}/evidence/{evidence_id}",
    tag = tags::TEST_CYCLES,
    security(("session" = [])),
    params(
        ("workspace_id" = Uuid, Path, description = "Workspace id"),
        ("project_id" = Uuid, Path, description = "Project id"),
        ("execution_id" = Uuid, Path, description = "Execution id"),
        ("evidence_id" = Uuid, Path, description = "Evidence id"),
    ),
    responses(
        (status = 200, description = "The file's bytes, with its recognised content type", content_type = "application/octet-stream", body = String),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 404, description = "Workspace, project, execution or file not found", body = ErrorBody),
    )
)]
pub async fn download(
    State(state): State<AppState>,
    user: CurrentUser,
    Path((workspace_id, project_id, execution_id, evidence_id)): Path<(Uuid, Uuid, Uuid, Uuid)>,
) -> ApiResult<Response> {
    let (_, _, execution) = execution_for(
        &state,
        &user,
        workspace_id,
        project_id,
        execution_id,
        Permission::Read,
    )
    .await?;
    let row = db::evidence::find(&state.db, execution.id, evidence_id)
        .await?
        .filter(|row| row.workspace_id == workspace_id)
        .ok_or(ApiError::NotFound("evidence"))?;
    let key = ObjectKey::parse(&row.object_key)
        .ok_or_else(|| ApiError::Internal(anyhow::anyhow!("stored object key is malformed")))?;
    let bytes = match state.storage.get(&key).await {
        Ok(bytes) => bytes,
        Err(crate::storage::StorageError::NotFound) => return Err(ApiError::NotFound("evidence")),
        Err(error) => return Err(ApiError::Internal(anyhow::anyhow!(error))),
    };

    // Only types the API itself stored are sent; anything else downloads as
    // opaque bytes.
    let kind = EvidenceKind::from_content_type(&row.content_type);
    let content_type = kind.map_or("application/octet-stream", EvidenceKind::content_type);
    let disposition = if kind.is_some_and(EvidenceKind::is_image) {
        "inline"
    } else {
        "attachment"
    };
    let mut headers = HeaderMap::new();
    headers.insert(header::CONTENT_TYPE, HeaderValue::from_static(content_type));
    headers.insert(
        header::CONTENT_DISPOSITION,
        HeaderValue::from_str(&format!(
            "{disposition}; filename=\"{}\"; filename*={}",
            ascii_filename(&row.filename),
            encoded_filename(&row.filename)
        ))
        .map_err(|e| ApiError::Internal(e.into()))?,
    );
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(DOWNLOAD_CSP),
    );
    headers.insert(
        header::HeaderName::from_static("cross-origin-resource-policy"),
        HeaderValue::from_static("same-origin"),
    );
    // Files never change under an id; only the signed-in browser may keep them.
    headers.insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("private, max-age=3600"),
    );
    Ok((headers, bytes).into_response())
}

/// Delete an evidence file. Its uploader may delete it; anyone else needs
/// `manage_cycles`.
#[utoipa::path(
    delete,
    path = "/v1/workspaces/{workspace_id}/projects/{project_id}/executions/{execution_id}/evidence/{evidence_id}",
    tag = tags::TEST_CYCLES,
    security(("session" = [])),
    params(
        ("workspace_id" = Uuid, Path, description = "Workspace id"),
        ("project_id" = Uuid, Path, description = "Project id"),
        ("execution_id" = Uuid, Path, description = "Execution id"),
        ("evidence_id" = Uuid, Path, description = "Evidence id"),
    ),
    responses(
        (status = 204, description = "Deleted"),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "Caller may not execute tests, or the file is someone else's and the caller may not plan cycles", body = ErrorBody),
        (status = 404, description = "Workspace, project, execution or file not found", body = ErrorBody),
        (status = 409, description = "The project or the cycle is archived", body = ErrorBody),
    )
)]
pub async fn delete(
    State(state): State<AppState>,
    user: CurrentUser,
    Path((workspace_id, project_id, execution_id, evidence_id)): Path<(Uuid, Uuid, Uuid, Uuid)>,
) -> ApiResult<StatusCode> {
    let (_, cycle, execution) = execution_for(
        &state,
        &user,
        workspace_id,
        project_id,
        execution_id,
        Permission::ExecuteTests,
    )
    .await?;
    let row = db::evidence::find(&state.db, execution.id, evidence_id)
        .await?
        .ok_or(ApiError::NotFound("evidence"))?;
    if row.uploaded_by != Some(user.id) {
        user.authorize(&state, workspace_id, Permission::ManageCycles)
            .await?;
    }
    let mut tx = state.db.begin().await?;
    db::evidence::delete(&mut *tx, row.id).await?;
    db::audit::record(
        &mut *tx,
        AuditEntry {
            workspace_id,
            actor_id: user.id,
            action: "evidence.deleted",
            entity_type: "evidence",
            entity_id: row.id,
            metadata: json!({ "cycle": cycle.key, "case": execution.case_key, "filename": row.filename }),
        },
    )
    .await?;
    tx.commit().await?;
    delete_objects(&state, vec![row.object_key]).await;
    Ok(StatusCode::NO_CONTENT)
}
