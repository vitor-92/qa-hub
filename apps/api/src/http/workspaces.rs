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
    domain::{
        Permission, Role,
        membership::{self, Actor, MembershipChange},
        slug::slugify,
    },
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

#[derive(Debug, Deserialize, Validate, ToSchema)]
pub struct UpdateMemberRequest {
    pub role: Role,
}

/// A workspace seen by one of its members: their role, what that role lets
/// them do, and a few counts for overview pages.
#[derive(Debug, Serialize, ToSchema)]
pub struct WorkspaceDetail {
    pub workspace: Workspace,
    /// The caller's role in this workspace.
    pub role: Role,
    /// Everything the caller's role allows. Clients use it to show or hide
    /// actions; the API still checks every request.
    pub permissions: Vec<Permission>,
    /// Roles the caller may give to other members. Empty when the caller
    /// cannot manage members.
    pub grantable_roles: Vec<Role>,
    pub member_count: i64,
    /// Projects that are not archived.
    pub active_project_count: i64,
    /// Test cases that are not archived, in projects that are not archived.
    pub test_case_count: i64,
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
        (status = 400, description = "Malformed request body", body = ErrorBody),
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

/// A workspace with the caller's role and permissions in it.
#[utoipa::path(
    get,
    path = "/v1/workspaces/{workspace_id}",
    tag = tags::WORKSPACES,
    security(("session" = [])),
    params(("workspace_id" = Uuid, Path, description = "Workspace id")),
    responses(
        (status = 200, description = "Workspace detail", body = WorkspaceDetail),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 404, description = "Workspace not found or caller is not a member", body = ErrorBody),
    )
)]
pub async fn get(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(workspace_id): Path<Uuid>,
) -> ApiResult<Json<WorkspaceDetail>> {
    let role = user
        .authorize(&state, workspace_id, Permission::Read)
        .await?;

    let workspace = db::workspaces::find(&state.db, workspace_id)
        .await?
        .ok_or(ApiError::NotFound("workspace"))?;
    let member_count = db::workspaces::count_members(&state.db, workspace_id).await?;
    let active_project_count = db::projects::count_active(&state.db, workspace_id).await?;
    let test_case_count =
        db::test_cases::count_active_in_workspace(&state.db, workspace_id).await?;

    Ok(Json(WorkspaceDetail {
        workspace: workspace.into(),
        role,
        permissions: role.permissions(),
        grantable_roles: role.grantable_roles(),
        member_count,
        active_project_count,
        test_case_count,
    }))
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
        (status = 400, description = "Malformed request body or unknown role", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "Caller may not manage members or grant this role", body = ErrorBody),
        (status = 404, description = "Workspace or user not found", body = ErrorBody),
        (status = 409, description = "Would leave the workspace without an owner (`last_owner`)", body = ErrorBody),
        (status = 422, description = "Invalid input", body = ErrorBody),
    )
)]
pub async fn add_member(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(workspace_id): Path<Uuid>,
    ValidatedJson(body): ValidatedJson<AddMemberRequest>,
) -> ApiResult<StatusCode> {
    // Checked before looking the email up, so that people who cannot manage
    // members cannot use this endpoint to find out which accounts exist.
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
    let owner_count = db::workspaces::count_owners_for_update(&mut *tx, workspace_id).await?;
    let previous_role =
        db::workspaces::find_role_for_update(&mut *tx, workspace_id, target.id).await?;
    membership::check(
        Actor {
            role: actor_role,
            is_target: target.id == user.id,
        },
        previous_role,
        MembershipChange::SetRole(body.role),
        owner_count,
    )?;

    db::workspaces::upsert_member(&mut *tx, workspace_id, target.id, body.role).await?;
    db::audit::record(
        &mut *tx,
        AuditEntry {
            workspace_id,
            actor_id: user.id,
            action: if previous_role.is_some() {
                "member.role_changed"
            } else {
                "member.added"
            },
            entity_type: "user",
            entity_id: target.id,
            metadata: json!({ "role": body.role, "previous_role": previous_role }),
        },
    )
    .await?;

    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Change a member's role.
#[utoipa::path(
    patch,
    path = "/v1/workspaces/{workspace_id}/members/{user_id}",
    tag = tags::WORKSPACES,
    security(("session" = [])),
    params(
        ("workspace_id" = Uuid, Path, description = "Workspace id"),
        ("user_id" = Uuid, Path, description = "Id of the member's user account"),
    ),
    request_body = UpdateMemberRequest,
    responses(
        (status = 200, description = "Role changed", body = Member),
        (status = 400, description = "Malformed request body or unknown role", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "Caller may not manage this member or grant this role", body = ErrorBody),
        (status = 404, description = "Workspace or member not found", body = ErrorBody),
        (status = 409, description = "Would leave the workspace without an owner (`last_owner`)", body = ErrorBody),
        (status = 422, description = "Invalid input", body = ErrorBody),
    )
)]
pub async fn update_member(
    State(state): State<AppState>,
    user: CurrentUser,
    Path((workspace_id, member_id)): Path<(Uuid, Uuid)>,
    ValidatedJson(body): ValidatedJson<UpdateMemberRequest>,
) -> ApiResult<Json<Member>> {
    let actor_role = user
        .authorize(&state, workspace_id, Permission::ManageMembers)
        .await?;

    let mut tx = state.db.begin().await?;
    let owner_count = db::workspaces::count_owners_for_update(&mut *tx, workspace_id).await?;
    let previous_role = db::workspaces::find_role_for_update(&mut *tx, workspace_id, member_id)
        .await?
        .ok_or(ApiError::NotFound("member"))?;
    membership::check(
        Actor {
            role: actor_role,
            is_target: member_id == user.id,
        },
        Some(previous_role),
        MembershipChange::SetRole(body.role),
        owner_count,
    )?;

    if previous_role != body.role {
        db::workspaces::upsert_member(&mut *tx, workspace_id, member_id, body.role).await?;
        db::audit::record(
            &mut *tx,
            AuditEntry {
                workspace_id,
                actor_id: user.id,
                action: "member.role_changed",
                entity_type: "user",
                entity_id: member_id,
                metadata: json!({ "role": body.role, "previous_role": previous_role }),
            },
        )
        .await?;
    }

    let member = db::workspaces::find_member(&mut *tx, workspace_id, member_id)
        .await?
        .ok_or(ApiError::NotFound("member"))?;
    tx.commit().await?;
    Ok(Json(member.into()))
}

/// Remove a member from a workspace, or leave it when `user_id` is the caller.
///
/// Leaving needs no permission. The last owner can neither leave nor be
/// removed.
#[utoipa::path(
    delete,
    path = "/v1/workspaces/{workspace_id}/members/{user_id}",
    tag = tags::WORKSPACES,
    security(("session" = [])),
    params(
        ("workspace_id" = Uuid, Path, description = "Workspace id"),
        ("user_id" = Uuid, Path, description = "Id of the member's user account"),
    ),
    responses(
        (status = 204, description = "Member removed"),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "Caller may not remove this member", body = ErrorBody),
        (status = 404, description = "Workspace or member not found", body = ErrorBody),
        (status = 409, description = "Would leave the workspace without an owner (`last_owner`)", body = ErrorBody),
    )
)]
pub async fn remove_member(
    State(state): State<AppState>,
    user: CurrentUser,
    Path((workspace_id, member_id)): Path<(Uuid, Uuid)>,
) -> ApiResult<StatusCode> {
    let actor_role = user
        .authorize(&state, workspace_id, Permission::Read)
        .await?;
    let leaving = member_id == user.id;

    // Someone who may not manage members learns nothing about who is or is
    // not a member from this endpoint.
    if !leaving && !actor_role.allows(Permission::ManageMembers) {
        return Err(ApiError::Forbidden);
    }

    let mut tx = state.db.begin().await?;
    let owner_count = db::workspaces::count_owners_for_update(&mut *tx, workspace_id).await?;
    let target_role = db::workspaces::find_role_for_update(&mut *tx, workspace_id, member_id)
        .await?
        .ok_or(ApiError::NotFound("member"))?;
    membership::check(
        Actor {
            role: actor_role,
            is_target: leaving,
        },
        Some(target_role),
        MembershipChange::Remove,
        owner_count,
    )?;

    db::workspaces::remove_member(&mut *tx, workspace_id, member_id).await?;
    db::audit::record(
        &mut *tx,
        AuditEntry {
            workspace_id,
            actor_id: user.id,
            action: if leaving {
                "member.left"
            } else {
                "member.removed"
            },
            entity_type: "user",
            entity_id: member_id,
            metadata: json!({ "role": target_role }),
        },
    )
    .await?;

    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}
