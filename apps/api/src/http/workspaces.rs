use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use time::OffsetDateTime;
use utoipa::ToSchema;
use uuid::Uuid;
use validator::Validate;

use super::{
    dto::{Membership, Workspace},
    tags,
    validation::{ValidatedJson, trimmed},
};
use crate::{
    auth::CurrentUser,
    db::{self, audit::AuditEntry, workspaces::MemberRow},
    domain::{Permission, Role, slug::slugify},
    error::{ApiError, ApiResult, ErrorBody, is_unique_violation},
    state::AppState,
};

#[derive(Debug, Deserialize, Validate, ToSchema)]
pub struct CreateWorkspaceRequest {
    #[validate(length(min = 2, max = 80, message = "must have between 2 and 80 characters"))]
    #[schema(example = "Payments Squad")]
    #[serde(deserialize_with = "trimmed")]
    pub name: String,
}

#[derive(Debug, Deserialize, Validate, ToSchema)]
pub struct AddMemberRequest {
    /// Email of an existing QA Hub account.
    #[validate(email(message = "must be a valid email address"))]
    #[schema(example = "bruno@example.com")]
    #[serde(deserialize_with = "trimmed")]
    pub email: String,
    pub role: Role,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct Member {
    pub user_id: Uuid,
    pub email: String,
    pub name: String,
    pub role: Role,
    #[serde(with = "time::serde::rfc3339")]
    pub joined_at: OffsetDateTime,
}

impl From<MemberRow> for Member {
    fn from(row: MemberRow) -> Self {
        Self {
            user_id: row.user_id,
            email: row.email,
            name: row.name,
            role: row.role,
            joined_at: row.joined_at,
        }
    }
}

/// List the workspaces the caller belongs to.
#[utoipa::path(
    get,
    path = "/v1/workspaces",
    tag = tags::WORKSPACES,
    security(("session" = [])),
    responses(
        (status = 200, description = "Workspaces with the caller's role in each", body = [Membership]),
        (status = 401, description = "Not signed in", body = ErrorBody),
    )
)]
pub async fn list(
    State(state): State<AppState>,
    user: CurrentUser,
) -> ApiResult<Json<Vec<Membership>>> {
    let memberships = db::workspaces::list_for_user(&state.db, user.id)
        .await?
        .into_iter()
        .map(Membership::from)
        .collect();
    Ok(Json(memberships))
}

/// Create a workspace. The caller becomes its owner.
#[utoipa::path(
    post,
    path = "/v1/workspaces",
    tag = tags::WORKSPACES,
    security(("session" = [])),
    request_body = CreateWorkspaceRequest,
    responses(
        (status = 201, description = "Workspace created", body = Workspace),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 409, description = "Name collides with an existing workspace", body = ErrorBody),
        (status = 422, description = "Invalid input", body = ErrorBody),
    )
)]
pub async fn create(
    State(state): State<AppState>,
    user: CurrentUser,
    ValidatedJson(body): ValidatedJson<CreateWorkspaceRequest>,
) -> ApiResult<(StatusCode, Json<Workspace>)> {
    let name = body.name.as_str();
    let base = slugify(name).ok_or_else(|| {
        ApiError::invalid_field("name", "must contain at least one letter or digit")
    })?;

    let mut tx = state.db.begin().await?;

    let slug = if db::workspaces::slug_exists(&mut *tx, &base).await? {
        let suffix = &Uuid::now_v7().simple().to_string()[26..];
        format!("{base}-{suffix}")
    } else {
        base
    };

    let workspace = db::workspaces::insert(&mut *tx, name, &slug)
        .await
        .map_err(|e| {
            if is_unique_violation(&e, db::workspaces::SLUG_UNIQUE) {
                ApiError::Conflict("a workspace with a very similar name already exists".into())
            } else {
                e.into()
            }
        })?;
    db::workspaces::upsert_member(&mut *tx, workspace.id, user.id, Role::Owner).await?;
    db::audit::record(
        &mut *tx,
        AuditEntry {
            workspace_id: workspace.id,
            actor_id: user.id,
            action: "workspace.created",
            entity_type: "workspace",
            entity_id: workspace.id,
            metadata: json!({ "name": workspace.name }),
        },
    )
    .await?;

    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(workspace.into())))
}

/// List the members of a workspace.
#[utoipa::path(
    get,
    path = "/v1/workspaces/{workspace_id}/members",
    tag = tags::WORKSPACES,
    security(("session" = [])),
    params(("workspace_id" = Uuid, Path, description = "Workspace id")),
    responses(
        (status = 200, description = "Members, oldest first", body = [Member]),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 404, description = "Workspace not found or caller is not a member", body = ErrorBody),
    )
)]
pub async fn list_members(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(workspace_id): Path<Uuid>,
) -> ApiResult<Json<Vec<Member>>> {
    user.authorize(&state, workspace_id, Permission::Read)
        .await?;

    let members = db::workspaces::list_members(&state.db, workspace_id)
        .await?
        .into_iter()
        .map(Member::from)
        .collect();
    Ok(Json(members))
}

/// Add an existing user to a workspace, or change a member's role.
#[utoipa::path(
    post,
    path = "/v1/workspaces/{workspace_id}/members",
    tag = tags::WORKSPACES,
    security(("session" = [])),
    params(("workspace_id" = Uuid, Path, description = "Workspace id")),
    request_body = AddMemberRequest,
    responses(
        (status = 204, description = "Member added or role updated"),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "Caller may not manage members or grant this role", body = ErrorBody),
        (status = 404, description = "Workspace or user not found", body = ErrorBody),
        (status = 409, description = "Would leave the workspace without an owner", body = ErrorBody),
        (status = 422, description = "Invalid input", body = ErrorBody),
    )
)]
pub async fn add_member(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(workspace_id): Path<Uuid>,
    ValidatedJson(body): ValidatedJson<AddMemberRequest>,
) -> ApiResult<StatusCode> {
    let actor_role = user
        .authorize(&state, workspace_id, Permission::ManageMembers)
        .await?;
    if !actor_role.can_grant(body.role) {
        return Err(ApiError::Forbidden);
    }

    let email = body.email.to_lowercase();
    let target = db::users::find_by_email(&state.db, &email)
        .await?
        .ok_or(ApiError::NotFound("user"))?;

    let mut tx = state.db.begin().await?;

    let current_role = db::workspaces::find_role(&mut *tx, workspace_id, target.id).await?;
    if current_role == Some(Role::Owner) && body.role != Role::Owner {
        // Only an owner may demote an owner, and never the last one.
        if actor_role != Role::Owner {
            return Err(ApiError::Forbidden);
        }
        if db::workspaces::count_owners(&mut *tx, workspace_id).await? <= 1 {
            return Err(ApiError::Conflict(
                "a workspace must keep at least one owner".into(),
            ));
        }
    }

    db::workspaces::upsert_member(&mut *tx, workspace_id, target.id, body.role).await?;
    db::audit::record(
        &mut *tx,
        AuditEntry {
            workspace_id,
            actor_id: user.id,
            action: "member.role_set",
            entity_type: "user",
            entity_id: target.id,
            metadata: json!({ "role": body.role, "previous_role": current_role }),
        },
    )
    .await?;

    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}
