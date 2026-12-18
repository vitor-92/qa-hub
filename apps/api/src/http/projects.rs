use axum::{
    Json,
    extract::{Path, Query, State},
    http::StatusCode,
};
use serde::Deserialize;
use serde_json::{Map, Value, json};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;
use validator::Validate;

use super::{
    dto::Project,
    tags,
    validation::{ValidatedJson, trimmed, trimmed_option},
};
use crate::{
    auth::CurrentUser,
    db::{self, audit::AuditEntry, projects::ProjectChanges},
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

/// Changes to a project. Omitted fields keep their current value.
#[derive(Debug, Deserialize, Validate, ToSchema)]
pub struct UpdateProjectRequest {
    #[validate(length(min = 2, max = 80, message = "must have between 2 and 80 characters"))]
    #[schema(example = "Web Checkout")]
    #[serde(default, deserialize_with = "trimmed_option")]
    pub name: Option<String>,
    #[validate(length(max = 2000, message = "must have at most 2000 characters"))]
    #[serde(default, deserialize_with = "trimmed_option")]
    pub description: Option<String>,
    /// `true` archives the project, `false` restores it.
    pub archived: Option<bool>,
}

/// Which projects to list.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum ProjectStatus {
    #[default]
    Active,
    Archived,
    All,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ListProjectsQuery {
    /// `active` (default), `archived` or `all`.
    #[serde(default)]
    #[param(inline)]
    pub status: ProjectStatus,
}

/// List the projects of a workspace. Only active ones unless `status` says otherwise.
#[utoipa::path(
    get,
    path = "/v1/workspaces/{workspace_id}/projects",
    tag = tags::PROJECTS,
    security(("session" = [])),
    params(("workspace_id" = Uuid, Path, description = "Workspace id"), ListProjectsQuery),
    responses(
        (status = 200, description = "Projects, oldest first", body = [Project]),
        (status = 400, description = "Unknown status filter", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 404, description = "Workspace not found or caller is not a member", body = ErrorBody),
    )
)]
pub async fn list(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(workspace_id): Path<Uuid>,
    query: Result<Query<ListProjectsQuery>, axum::extract::rejection::QueryRejection>,
) -> ApiResult<Json<Vec<Project>>> {
    let Query(query) = query.map_err(|rejection| ApiError::BadRequest(rejection.body_text()))?;
    user.authorize(&state, workspace_id, Permission::Read)
        .await?;

    let archived = match query.status {
        ProjectStatus::Active => Some(false),
        ProjectStatus::Archived => Some(true),
        ProjectStatus::All => None,
    };
    let projects = db::projects::list(&state.db, workspace_id, archived)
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
        (status = 400, description = "Malformed request body", body = ErrorBody),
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

/// Rename, describe, archive or restore a project.
#[utoipa::path(
    patch,
    path = "/v1/workspaces/{workspace_id}/projects/{project_id}",
    tag = tags::PROJECTS,
    security(("session" = [])),
    params(
        ("workspace_id" = Uuid, Path, description = "Workspace id"),
        ("project_id" = Uuid, Path, description = "Project id"),
    ),
    request_body = UpdateProjectRequest,
    responses(
        (status = 200, description = "Project updated", body = Project),
        (status = 400, description = "Malformed request body", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "Caller may not manage projects", body = ErrorBody),
        (status = 404, description = "Workspace or project not found", body = ErrorBody),
        (status = 422, description = "Invalid input", body = ErrorBody),
    )
)]
pub async fn update(
    State(state): State<AppState>,
    user: CurrentUser,
    Path((workspace_id, project_id)): Path<(Uuid, Uuid)>,
    ValidatedJson(body): ValidatedJson<UpdateProjectRequest>,
) -> ApiResult<Json<Project>> {
    user.authorize(&state, workspace_id, Permission::ManageProjects)
        .await?;

    let mut tx = state.db.begin().await?;

    let before = db::projects::find(&mut *tx, workspace_id, project_id)
        .await?
        .ok_or(ApiError::NotFound("project"))?;
    let after = db::projects::update(
        &mut *tx,
        workspace_id,
        project_id,
        ProjectChanges {
            name: body.name.as_deref(),
            description: body.description.as_deref(),
            archived: body.archived,
        },
    )
    .await?
    .ok_or(ApiError::NotFound("project"))?;

    // One entry per kind of change, so the trail reads as what happened:
    // "renamed", "archived", rather than a generic diff.
    let mut edits = Map::new();
    if after.name != before.name {
        edits.insert(
            "name".into(),
            json!({ "from": before.name, "to": after.name }),
        );
    }
    if after.description != before.description {
        edits.insert("description".into(), Value::Bool(true));
    }
    let archive_action = match (before.archived_at.is_some(), after.archived_at.is_some()) {
        (false, true) => Some("project.archived"),
        (true, false) => Some("project.restored"),
        _ => None,
    };

    let mut entries = Vec::new();
    if !edits.is_empty() {
        entries.push(("project.updated", Value::Object(edits)));
    }
    if let Some(action) = archive_action {
        entries.push((action, json!({ "key": after.key })));
    }
    for (action, metadata) in entries {
        db::audit::record(
            &mut *tx,
            AuditEntry {
                workspace_id,
                actor_id: user.id,
                action,
                entity_type: "project",
                entity_id: project_id,
                metadata,
            },
        )
        .await?;
    }

    tx.commit().await?;
    Ok(Json(after.into()))
}
