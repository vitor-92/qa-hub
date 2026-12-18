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

use super::project_for;
use crate::{
    auth::CurrentUser,
    db::{self, audit::AuditEntry, test_folders::FolderRow},
    domain::{Permission, test_case::check_folder_name},
    error::{ApiError, ApiResult, ErrorBody, is_unique_violation},
    http::{
        tags,
        validation::{ValidatedJson, trimmed},
    },
    state::AppState,
};

/// A folder of the test case library. Folders form a tree per project.
#[derive(Debug, Serialize, ToSchema)]
pub struct TestFolder {
    pub id: Uuid,
    /// `null` for a top-level folder.
    pub parent_id: Option<Uuid>,
    #[schema(example = "Credit card")]
    pub name: String,
    /// Order among its siblings, from 0.
    pub position: i32,
    /// Active test cases filed directly in this folder.
    pub case_count: i64,
}

impl From<FolderRow> for TestFolder {
    fn from(row: FolderRow) -> Self {
        Self {
            id: row.id,
            parent_id: row.parent_id,
            name: row.name,
            position: row.position,
            case_count: row.case_count,
        }
    }
}

#[derive(Debug, Deserialize, Validate, ToSchema)]
pub struct CreateFolderRequest {
    /// 1 to 120 characters, without `/`.
    #[schema(example = "Pix")]
    #[serde(deserialize_with = "trimmed")]
    pub name: String,
    /// Parent folder; omit or `null` for a top-level folder.
    #[serde(default)]
    pub parent_id: Option<Uuid>,
}

#[derive(Debug, Deserialize, Validate, ToSchema)]
pub struct RenameFolderRequest {
    #[schema(example = "Pix")]
    #[serde(deserialize_with = "trimmed")]
    pub name: String,
}

#[derive(Debug, Deserialize, Validate, ToSchema)]
pub struct MoveFolderRequest {
    /// New parent; `null` moves the folder to the top level.
    pub parent_id: Option<Uuid>,
    /// Place among the new siblings, from 0. Omit to put it last.
    #[validate(range(min = 0, message = "must not be negative"))]
    #[serde(default)]
    pub position: Option<i32>,
}

fn check_name(name: &str) -> ApiResult<()> {
    check_folder_name(name).map_err(|message| ApiError::invalid_field("name", message))
}

fn name_taken(error: sqlx::Error) -> ApiError {
    if is_unique_violation(&error, db::test_folders::SIBLING_NAME_UNIQUE) {
        ApiError::Conflict("a folder with this name already exists here".into())
    } else {
        error.into()
    }
}

/// List every folder of a project. Clients build the tree from `parent_id`.
#[utoipa::path(
    get,
    path = "/v1/workspaces/{workspace_id}/projects/{project_id}/folders",
    tag = tags::TEST_CASES,
    security(("session" = [])),
    params(
        ("workspace_id" = Uuid, Path, description = "Workspace id"),
        ("project_id" = Uuid, Path, description = "Project id"),
    ),
    responses(
        (status = 200, description = "Folders, siblings in display order", body = [TestFolder]),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 404, description = "Workspace or project not found", body = ErrorBody),
    )
)]
pub async fn list(
    State(state): State<AppState>,
    user: CurrentUser,
    Path((workspace_id, project_id)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<Vec<TestFolder>>> {
    let project = project_for(&state, &user, workspace_id, project_id, Permission::Read).await?;
    let folders = db::test_folders::list(&state.db, project.id)
        .await?
        .into_iter()
        .map(TestFolder::from)
        .collect();
    Ok(Json(folders))
}

/// Create a folder.
#[utoipa::path(
    post,
    path = "/v1/workspaces/{workspace_id}/projects/{project_id}/folders",
    tag = tags::TEST_CASES,
    security(("session" = [])),
    params(
        ("workspace_id" = Uuid, Path, description = "Workspace id"),
        ("project_id" = Uuid, Path, description = "Project id"),
    ),
    request_body = CreateFolderRequest,
    responses(
        (status = 201, description = "Folder created", body = TestFolder),
        (status = 400, description = "Malformed request body", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "Caller may not write tests", body = ErrorBody),
        (status = 404, description = "Workspace or project not found", body = ErrorBody),
        (status = 409, description = "A sibling has this name, or the project is archived (`project_archived`)", body = ErrorBody),
        (status = 422, description = "Invalid name or unknown parent", body = ErrorBody),
    )
)]
pub async fn create(
    State(state): State<AppState>,
    user: CurrentUser,
    Path((workspace_id, project_id)): Path<(Uuid, Uuid)>,
    ValidatedJson(body): ValidatedJson<CreateFolderRequest>,
) -> ApiResult<(StatusCode, Json<TestFolder>)> {
    let project = project_for(
        &state,
        &user,
        workspace_id,
        project_id,
        Permission::WriteTests,
    )
    .await?;
    check_name(&body.name)?;

    let mut tx = state.db.begin().await?;
    if body.parent_id.is_some() {
        // A delete of the parent waits for this insert, and the other way round.
        db::test_folders::lock_tree(&mut *tx, project.id).await?;
    }
    if let Some(parent_id) = body.parent_id
        && db::test_folders::find(&mut *tx, project.id, parent_id)
            .await?
            .is_none()
    {
        return Err(ApiError::invalid_field(
            "parent_id",
            "is not a folder of this project",
        ));
    }
    let folder = db::test_folders::insert(&mut *tx, project.id, body.parent_id, &body.name)
        .await
        .map_err(name_taken)?;
    db::audit::record(
        &mut *tx,
        AuditEntry {
            workspace_id,
            actor_id: user.id,
            action: "test_folder.created",
            entity_type: "test_folder",
            entity_id: folder.id,
            metadata: json!({ "project_id": project.id, "name": folder.name, "parent_id": folder.parent_id }),
        },
    )
    .await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(folder.into())))
}

/// Rename a folder.
#[utoipa::path(
    patch,
    path = "/v1/workspaces/{workspace_id}/projects/{project_id}/folders/{folder_id}",
    tag = tags::TEST_CASES,
    security(("session" = [])),
    params(
        ("workspace_id" = Uuid, Path, description = "Workspace id"),
        ("project_id" = Uuid, Path, description = "Project id"),
        ("folder_id" = Uuid, Path, description = "Folder id"),
    ),
    request_body = RenameFolderRequest,
    responses(
        (status = 200, description = "Folder renamed", body = TestFolder),
        (status = 400, description = "Malformed request body", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "Caller may not write tests", body = ErrorBody),
        (status = 404, description = "Workspace, project or folder not found", body = ErrorBody),
        (status = 409, description = "A sibling has this name, or the project is archived", body = ErrorBody),
        (status = 422, description = "Invalid name", body = ErrorBody),
    )
)]
pub async fn rename(
    State(state): State<AppState>,
    user: CurrentUser,
    Path((workspace_id, project_id, folder_id)): Path<(Uuid, Uuid, Uuid)>,
    ValidatedJson(body): ValidatedJson<RenameFolderRequest>,
) -> ApiResult<Json<TestFolder>> {
    let project = project_for(
        &state,
        &user,
        workspace_id,
        project_id,
        Permission::WriteTests,
    )
    .await?;
    check_name(&body.name)?;

    let mut tx = state.db.begin().await?;
    let before = db::test_folders::find(&mut *tx, project.id, folder_id)
        .await?
        .ok_or(ApiError::NotFound("folder"))?;
    if before.name != body.name {
        db::test_folders::rename(&mut *tx, project.id, folder_id, &body.name)
            .await
            .map_err(name_taken)?;
        db::audit::record(
            &mut *tx,
            AuditEntry {
                workspace_id,
                actor_id: user.id,
                action: "test_folder.renamed",
                entity_type: "test_folder",
                entity_id: folder_id,
                metadata: json!({ "project_id": project.id, "from": before.name, "to": body.name }),
            },
        )
        .await?;
    }
    let folder = db::test_folders::find(&mut *tx, project.id, folder_id)
        .await?
        .ok_or(ApiError::NotFound("folder"))?;
    tx.commit().await?;
    Ok(Json(folder.into()))
}

/// Move a folder, with its subfolders and cases, under another parent.
///
/// A folder cannot move into itself or into one of its own subfolders.
#[utoipa::path(
    post,
    path = "/v1/workspaces/{workspace_id}/projects/{project_id}/folders/{folder_id}/move",
    tag = tags::TEST_CASES,
    security(("session" = [])),
    params(
        ("workspace_id" = Uuid, Path, description = "Workspace id"),
        ("project_id" = Uuid, Path, description = "Project id"),
        ("folder_id" = Uuid, Path, description = "Folder id"),
    ),
    request_body = MoveFolderRequest,
    responses(
        (status = 200, description = "Folder moved", body = TestFolder),
        (status = 400, description = "Malformed request body", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "Caller may not write tests", body = ErrorBody),
        (status = 404, description = "Workspace, project or folder not found", body = ErrorBody),
        (status = 409, description = "The new parent has a folder with this name, or the project is archived", body = ErrorBody),
        (status = 422, description = "Unknown parent, or the move would put the folder inside itself", body = ErrorBody),
    )
)]
pub async fn move_folder(
    State(state): State<AppState>,
    user: CurrentUser,
    Path((workspace_id, project_id, folder_id)): Path<(Uuid, Uuid, Uuid)>,
    ValidatedJson(body): ValidatedJson<MoveFolderRequest>,
) -> ApiResult<Json<TestFolder>> {
    let project = project_for(
        &state,
        &user,
        workspace_id,
        project_id,
        Permission::WriteTests,
    )
    .await?;

    let mut tx = state.db.begin().await?;
    db::test_folders::lock_tree(&mut *tx, project.id).await?;
    let before = db::test_folders::find(&mut *tx, project.id, folder_id)
        .await?
        .ok_or(ApiError::NotFound("folder"))?;

    if let Some(parent_id) = body.parent_id {
        if db::test_folders::find(&mut *tx, project.id, parent_id)
            .await?
            .is_none()
        {
            return Err(ApiError::invalid_field(
                "parent_id",
                "is not a folder of this project",
            ));
        }
        if db::test_folders::is_self_or_ancestor(&mut *tx, project.id, folder_id, parent_id).await?
        {
            return Err(ApiError::invalid_field(
                "parent_id",
                "a folder cannot move into itself or one of its subfolders",
            ));
        }
    }

    db::test_folders::move_to(
        &mut tx,
        project.id,
        folder_id,
        body.parent_id,
        body.position,
    )
    .await
    .map_err(name_taken)?;
    db::audit::record(
        &mut *tx,
        AuditEntry {
            workspace_id,
            actor_id: user.id,
            action: "test_folder.moved",
            entity_type: "test_folder",
            entity_id: folder_id,
            metadata: json!({
                "project_id": project.id,
                "from_parent_id": before.parent_id,
                "to_parent_id": body.parent_id,
            }),
        },
    )
    .await?;
    let folder = db::test_folders::find(&mut *tx, project.id, folder_id)
        .await?
        .ok_or(ApiError::NotFound("folder"))?;
    tx.commit().await?;
    Ok(Json(folder.into()))
}

/// Delete a folder and its subfolders. Only folders whose whole subtree holds
/// no test cases, archived ones included, can be deleted.
#[utoipa::path(
    delete,
    path = "/v1/workspaces/{workspace_id}/projects/{project_id}/folders/{folder_id}",
    tag = tags::TEST_CASES,
    security(("session" = [])),
    params(
        ("workspace_id" = Uuid, Path, description = "Workspace id"),
        ("project_id" = Uuid, Path, description = "Project id"),
        ("folder_id" = Uuid, Path, description = "Folder id"),
    ),
    responses(
        (status = 204, description = "Folder deleted"),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "Caller may not write tests", body = ErrorBody),
        (status = 404, description = "Workspace, project or folder not found", body = ErrorBody),
        (status = 409, description = "The folder holds test cases (`folder_not_empty`), or the project is archived", body = ErrorBody),
    )
)]
pub async fn delete(
    State(state): State<AppState>,
    user: CurrentUser,
    Path((workspace_id, project_id, folder_id)): Path<(Uuid, Uuid, Uuid)>,
) -> ApiResult<StatusCode> {
    let project = project_for(
        &state,
        &user,
        workspace_id,
        project_id,
        Permission::WriteTests,
    )
    .await?;

    let mut tx = state.db.begin().await?;
    db::test_folders::lock_tree(&mut *tx, project.id).await?;
    let folder = db::test_folders::find(&mut *tx, project.id, folder_id)
        .await?
        .ok_or(ApiError::NotFound("folder"))?;
    if db::test_folders::count_cases_in_subtree(&mut *tx, project.id, folder_id).await? > 0 {
        return Err(ApiError::FolderNotEmpty);
    }
    db::test_folders::delete(&mut *tx, project.id, folder_id).await?;
    db::audit::record(
        &mut *tx,
        AuditEntry {
            workspace_id,
            actor_id: user.id,
            action: "test_folder.deleted",
            entity_type: "test_folder",
            entity_id: folder_id,
            metadata: json!({ "project_id": project.id, "name": folder.name }),
        },
    )
    .await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}
