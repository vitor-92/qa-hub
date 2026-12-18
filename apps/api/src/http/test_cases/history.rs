use axum::{
    Json,
    extract::{Path, State},
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use time::OffsetDateTime;
use utoipa::ToSchema;
use uuid::Uuid;
use validator::Validate;

use super::{TestCase, UserRef, load_case, load_test_case, project_for, resolve_case, validated};
use crate::{
    auth::CurrentUser,
    db::{
        self,
        audit::AuditEntry,
        test_cases::{VersionMeta, VersionRow},
    },
    domain::{
        Permission,
        test_case::{CaseContent, ChangeKind},
    },
    error::{ApiError, ApiResult, ErrorBody},
    http::{tags, validation::ValidatedJson},
    state::AppState,
};

/// One entry of a test case's history.
#[derive(Debug, Serialize, ToSchema)]
pub struct TestCaseVersionSummary {
    pub version: i32,
    pub change: ChangeKind,
    /// For a `restored` version, the version whose content it brought back.
    pub restored_from: Option<i32>,
    pub author: Option<UserRef>,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
}

impl From<VersionRow> for TestCaseVersionSummary {
    fn from(row: VersionRow) -> Self {
        Self {
            version: row.version,
            change: row.change,
            restored_from: row.restored_from,
            author: UserRef::from_parts(row.author_id, row.author_name),
            created_at: row.created_at,
        }
    }
}

/// A version of a test case with the content it had. Snapshots never change.
#[derive(Debug, Serialize, ToSchema)]
pub struct TestCaseVersion {
    #[serde(flatten)]
    pub summary: TestCaseVersionSummary,
    pub content: CaseContent,
}

#[derive(Debug, Deserialize, Validate, ToSchema)]
pub struct RestoreVersionRequest {
    /// The case's current version, as for an update.
    pub version: i32,
}

/// List the versions of a test case, newest first.
#[utoipa::path(
    get,
    path = "/v1/workspaces/{workspace_id}/projects/{project_id}/cases/{case_id}/versions",
    tag = tags::TEST_CASES,
    security(("session" = [])),
    params(
        ("workspace_id" = Uuid, Path, description = "Workspace id"),
        ("project_id" = Uuid, Path, description = "Project id"),
        ("case_id" = String, Path, description = "Test case id, or its key such as `CHK-T12`"),
    ),
    responses(
        (status = 200, description = "Versions, newest first", body = [TestCaseVersionSummary]),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 404, description = "Workspace, project or test case not found", body = ErrorBody),
    )
)]
pub async fn list(
    State(state): State<AppState>,
    user: CurrentUser,
    Path((workspace_id, project_id, case_ref)): Path<(Uuid, Uuid, String)>,
) -> ApiResult<Json<Vec<TestCaseVersionSummary>>> {
    let project = project_for(&state, &user, workspace_id, project_id, Permission::Read).await?;
    let case_id = resolve_case(&state.db, &project, &case_ref).await?;
    let versions: Vec<TestCaseVersionSummary> = db::test_cases::versions(&state.db, case_id)
        .await?
        .into_iter()
        .map(TestCaseVersionSummary::from)
        .collect();
    // Every case has at least version 1, so no versions means no such case
    // in this project (the id may belong to another project).
    if versions.is_empty()
        || db::test_cases::find(&state.db, project.id, case_id)
            .await?
            .is_none()
    {
        return Err(ApiError::NotFound("test case"));
    }
    Ok(Json(versions))
}

async fn snapshot(
    state: &AppState,
    project_id: Uuid,
    case_id: Uuid,
    version: i32,
) -> ApiResult<(VersionRow, CaseContent)> {
    if db::test_cases::find(&state.db, project_id, case_id)
        .await?
        .is_none()
    {
        return Err(ApiError::NotFound("test case"));
    }
    let (row, snapshot) = db::test_cases::version(&state.db, case_id, version)
        .await?
        .ok_or(ApiError::NotFound("version"))?;
    let content = serde_json::from_value(snapshot)
        .map_err(|e| ApiError::Internal(anyhow::anyhow!("unreadable snapshot: {e}")))?;
    Ok((row, content))
}

/// One version of a test case with its full content.
#[utoipa::path(
    get,
    path = "/v1/workspaces/{workspace_id}/projects/{project_id}/cases/{case_id}/versions/{version}",
    tag = tags::TEST_CASES,
    security(("session" = [])),
    params(
        ("workspace_id" = Uuid, Path, description = "Workspace id"),
        ("project_id" = Uuid, Path, description = "Project id"),
        ("case_id" = String, Path, description = "Test case id, or its key such as `CHK-T12`"),
        ("version" = i32, Path, description = "Version number, from 1"),
    ),
    responses(
        (status = 200, description = "The version and its content", body = TestCaseVersion),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 404, description = "Workspace, project, test case or version not found", body = ErrorBody),
    )
)]
pub async fn get(
    State(state): State<AppState>,
    user: CurrentUser,
    Path((workspace_id, project_id, case_ref, version)): Path<(Uuid, Uuid, String, i32)>,
) -> ApiResult<Json<TestCaseVersion>> {
    let project = project_for(&state, &user, workspace_id, project_id, Permission::Read).await?;
    let case_id = resolve_case(&state.db, &project, &case_ref).await?;
    let (row, content) = snapshot(&state, project.id, case_id, version).await?;
    Ok(Json(TestCaseVersion {
        summary: row.into(),
        content,
    }))
}

/// Bring back the content of an earlier version. History is never rewritten:
/// the old content becomes a new version.
#[utoipa::path(
    post,
    path = "/v1/workspaces/{workspace_id}/projects/{project_id}/cases/{case_id}/versions/{version}/restore",
    tag = tags::TEST_CASES,
    security(("session" = [])),
    params(
        ("workspace_id" = Uuid, Path, description = "Workspace id"),
        ("project_id" = Uuid, Path, description = "Project id"),
        ("case_id" = String, Path, description = "Test case id, or its key such as `CHK-T12`"),
        ("version" = i32, Path, description = "The version to bring back"),
    ),
    request_body = RestoreVersionRequest,
    responses(
        (status = 200, description = "Test case after the restore", body = TestCase),
        (status = 400, description = "Malformed request body", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "Caller may not write tests", body = ErrorBody),
        (status = 404, description = "Workspace, project, test case or version not found", body = ErrorBody),
        (status = 409, description = "The case changed since `version` (`version_conflict`), or the project is archived", body = ErrorBody),
        (status = 422, description = "The old content breaks a current rule, e.g. its owner left the workspace", body = ErrorBody),
    )
)]
pub async fn restore(
    State(state): State<AppState>,
    user: CurrentUser,
    Path((workspace_id, project_id, case_ref, version)): Path<(Uuid, Uuid, String, i32)>,
    ValidatedJson(body): ValidatedJson<RestoreVersionRequest>,
) -> ApiResult<Json<TestCase>> {
    let project = project_for(
        &state,
        &user,
        workspace_id,
        project_id,
        Permission::WriteTests,
    )
    .await?;
    let case_id = resolve_case(&state.db, &project, &case_ref).await?;
    let (_, old) = snapshot(&state, project.id, case_id, version).await?;

    let mut tx = state.db.begin().await?;
    db::test_cases::lock(&mut *tx, project.id, &[case_id]).await?;
    let (row, steps, links) = load_case(&mut tx, project.id, case_id).await?;
    if row.version != body.version {
        return Err(ApiError::VersionConflict(format!(
            "{} was changed by someone else: you saw version {}, the current version is {}",
            row.key, body.version, row.version
        )));
    }
    let current = row.content(steps, links);
    let mut restored = old;
    // A former owner who has left the workspace cannot own the case again.
    if let Some(owner_id) = restored.owner_id
        && db::workspaces::find_role(&mut *tx, workspace_id, owner_id)
            .await?
            .is_none()
    {
        restored.owner_id = None;
    }
    let restored = validated(&mut tx, workspace_id, restored).await?;

    if restored != current {
        let new_version = db::test_cases::save_content(
            &mut tx,
            case_id,
            row.version,
            &current,
            &restored,
            VersionMeta {
                restored_from: Some(version),
                ..VersionMeta::now(ChangeKind::Restored, user.id)
            },
        )
        .await?;
        db::audit::record(
            &mut *tx,
            AuditEntry {
                workspace_id,
                actor_id: user.id,
                action: "test_case.version_restored",
                entity_type: "test_case",
                entity_id: case_id,
                metadata: json!({ "key": row.key, "restored_from": version, "version": new_version }),
            },
        )
        .await?;
    }
    let case = load_test_case(&mut tx, project.id, case_id).await?;
    tx.commit().await?;
    Ok(Json(case))
}
