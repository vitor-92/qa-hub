use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
};
use serde::Deserialize;
use serde_json::json;
use utoipa::ToSchema;
use uuid::Uuid;
use validator::Validate;

use super::{
    dto::Project,
    tags,
    validation::{ValidatedJson, trimmed},
};
use crate::{
    auth::CurrentUser,
    db::{self, audit::AuditEntry},
    domain::{Permission, ProjectKey},
    error::{ApiError, ApiResult, ErrorBody, is_unique_violation},
    state::AppState,
};

#[derive(Debug, Deserialize, Validate, ToSchema)]
pub struct CreateProjectRequest {
    /// 2 to 10 letters or digits starting with a letter. Stored in uppercase.
    #[schema(example = "WEB", min_length = 2, max_length = 10)]
    pub key: String,
    #[validate(length(min = 2, max = 80, message = "must have between 2 and 80 characters"))]
    #[schema(example = "Web Checkout")]
    #[serde(deserialize_with = "trimmed")]
    pub name: String,
    #[validate(length(max = 2000, message = "must have at most 2000 characters"))]
    #[serde(default, deserialize_with = "trimmed")]
    pub description: String,
}

/// List the active projects of a workspace.
#[utoipa::path(
    get,
    path = "/v1/workspaces/{workspace_id}/projects",
    tag = tags::PROJECTS,
    security(("session" = [])),
    params(("workspace_id" = Uuid, Path, description = "Workspace id")),
    responses(
        (status = 200, description = "Active projects, oldest first", body = [Project]),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 404, description = "Workspace not found or caller is not a member", body = ErrorBody),
    )
)]
pub async fn list(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(workspace_id): Path<Uuid>,
) -> ApiResult<Json<Vec<Project>>> {
    user.authorize(&state, workspace_id, Permission::Read)
        .await?;

    let projects = db::projects::list_active(&state.db, workspace_id)
        .await?
        .into_iter()
        .map(Project::from)
        .collect();
    Ok(Json(projects))
}

/// Create a project in a workspace.
#[utoipa::path(
    post,
    path = "/v1/workspaces/{workspace_id}/projects",
    tag = tags::PROJECTS,
    security(("session" = [])),
    params(("workspace_id" = Uuid, Path, description = "Workspace id")),
    request_body = CreateProjectRequest,
    responses(
        (status = 201, description = "Project created", body = Project),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "Caller may not manage projects", body = ErrorBody),
        (status = 404, description = "Workspace not found or caller is not a member", body = ErrorBody),
        (status = 409, description = "Key already used in this workspace", body = ErrorBody),
        (status = 422, description = "Invalid input", body = ErrorBody),
    )
)]
pub async fn create(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(workspace_id): Path<Uuid>,
    ValidatedJson(body): ValidatedJson<CreateProjectRequest>,
) -> ApiResult<(StatusCode, Json<Project>)> {
    user.authorize(&state, workspace_id, Permission::ManageProjects)
        .await?;

    let key =
        ProjectKey::parse(&body.key).map_err(|e| ApiError::invalid_field("key", e.to_string()))?;

    let mut tx = state.db.begin().await?;

    let project = db::projects::insert(
        &mut *tx,
        workspace_id,
        key.as_str(),
        &body.name,
        &body.description,
    )
    .await
    .map_err(|e| {
        if is_unique_violation(&e, db::projects::KEY_UNIQUE) {
            ApiError::Conflict(format!(
                "project key {key} is already used in this workspace"
            ))
        } else {
            e.into()
        }
    })?;

    db::audit::record(
        &mut *tx,
        AuditEntry {
            workspace_id,
            actor_id: user.id,
            action: "project.created",
            entity_type: "project",
            entity_id: project.id,
            metadata: json!({ "key": project.key, "name": project.name }),
        },
    )
    .await?;

    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(project.into())))
}
