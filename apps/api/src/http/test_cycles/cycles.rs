use axum::{
    Json,
    extract::{Path, Query, State, rejection::QueryRejection},
    http::StatusCode,
};
use serde::Deserialize;
use serde_json::json;
use time::Date;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;
use validator::Validate;

use super::{TestCycle, cycle_for, parse_date};
use crate::{
    auth::CurrentUser,
    db::{
        self,
        audit::AuditEntry,
        test_cycles::{CycleFields, CycleFilter},
    },
    domain::{Permission, execution::CycleStatus},
    error::{ApiError, ApiResult, ErrorBody, FieldError},
    http::{
        tags,
        test_cases::project_for,
        validation::{ValidatedJson, double_option, trimmed},
    },
    state::AppState,
};

const DESCRIPTION_MAX: usize = 10_000;
const SHORT_TEXT_MAX: usize = 100;

#[derive(Debug, Default, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct CycleQuery {
    /// Statuses, e.g. `planned,in_progress`.
    pub status: Option<String>,
    /// Text found in the key or the name, ignoring case.
    pub q: Option<String>,
    /// `true` lists archived cycles instead of the others.
    pub archived: Option<bool>,
}

/// List the test cycles of a project, newest first, with their progress.
#[utoipa::path(
    get,
    path = "/v1/workspaces/{workspace_id}/projects/{project_id}/cycles",
    tag = tags::TEST_CYCLES,
    security(("session" = [])),
    params(
        ("workspace_id" = Uuid, Path, description = "Workspace id"),
        ("project_id" = Uuid, Path, description = "Project id"),
        CycleQuery,
    ),
    responses(
        (status = 200, description = "Cycles, newest first", body = [TestCycle]),
        (status = 400, description = "Malformed query string", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 404, description = "Workspace or project not found", body = ErrorBody),
        (status = 422, description = "Unknown status", body = ErrorBody),
    )
)]
pub async fn list(
    State(state): State<AppState>,
    user: CurrentUser,
    Path((workspace_id, project_id)): Path<(Uuid, Uuid)>,
    query: Result<Query<CycleQuery>, QueryRejection>,
) -> ApiResult<Json<Vec<TestCycle>>> {
    let Query(query) = query.map_err(|rejection| ApiError::BadRequest(rejection.body_text()))?;
    let project = project_for(&state, &user, workspace_id, project_id, Permission::Read).await?;
    let statuses = match query.status.as_deref() {
        None => Vec::new(),
        Some(raw) => raw
            .split(',')
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(|value| match value {
                "planned" | "in_progress" | "done" => Ok(value.to_owned()),
                other => Err(ApiError::invalid_field(
                    "status",
                    format!("{other:?} is not a cycle status"),
                )),
            })
            .collect::<ApiResult<_>>()?,
    };
    let filter = CycleFilter {
        archived: query.archived.unwrap_or(false),
        statuses,
        search: query
            .q
            .as_deref()
            .map(str::trim)
            .filter(|q| !q.is_empty())
            .map(ToOwned::to_owned),
    };
    let cycles = db::test_cycles::list(&state.db, project.id, &filter)
        .await?
        .into_iter()
        .map(TestCycle::from)
        .collect();
    Ok(Json(cycles))
}

#[derive(Debug, Deserialize, Validate, ToSchema)]
pub struct CreateCycleRequest {
    #[serde(deserialize_with = "trimmed")]
    #[validate(length(min = 1, max = 200, message = "must have between 1 and 200 characters"))]
    #[schema(example = "Sprint 43 regression")]
    pub name: String,
    #[serde(default)]
    #[validate(length(max = 10000, message = "must have at most 10000 characters"))]
    pub description: String,
    /// Default `planned`.
    #[serde(default)]
    pub status: CycleStatus,
    #[serde(default, deserialize_with = "trimmed")]
    #[validate(length(max = 100, message = "must have at most 100 characters"))]
    #[schema(example = "staging")]
    pub environment: String,
    #[serde(default, deserialize_with = "trimmed")]
    #[validate(length(max = 100, message = "must have at most 100 characters"))]
    #[schema(example = "2.4.0-rc1")]
    pub build: String,
    /// `YYYY-MM-DD`.
    pub planned_start: Option<String>,
    /// `YYYY-MM-DD`, not before `planned_start`.
    pub planned_end: Option<String>,
    /// A member of the workspace; defaults to the creator.
    pub owner_id: Option<Uuid>,
}

/// Checks the rules that need more than one field or the database.
/// `kept_owner` is the owner the cycle already has: it may have left the
/// workspace since, which must not block unrelated edits.
async fn checked(
    state: &AppState,
    workspace_id: Uuid,
    fields: CycleFields,
    kept_owner: Option<Uuid>,
) -> ApiResult<CycleFields> {
    let mut problems = Vec::new();
    if fields.name.is_empty() || fields.name.chars().count() > 200 {
        problems.push(FieldError::new(
            "name",
            "must have between 1 and 200 characters",
        ));
    }
    if fields.description.chars().count() > DESCRIPTION_MAX {
        problems.push(FieldError::new(
            "description",
            "must have at most 10000 characters",
        ));
    }
    for (field, value) in [
        ("environment", &fields.environment),
        ("build", &fields.build),
    ] {
        if value.chars().count() > SHORT_TEXT_MAX {
            problems.push(FieldError::new(field, "must have at most 100 characters"));
        }
    }
    if let (Some(start), Some(end)) = (fields.planned_start, fields.planned_end)
        && end < start
    {
        problems.push(FieldError::new(
            "planned_end",
            "must not be before planned_start",
        ));
    }
    if let Some(owner_id) = fields.owner_id
        && Some(owner_id) != kept_owner
        && db::workspaces::find_role(&state.db, workspace_id, owner_id)
            .await?
            .is_none()
    {
        problems.push(FieldError::new(
            "owner_id",
            "must be a member of the workspace",
        ));
    }
    if problems.is_empty() {
        Ok(fields)
    } else {
        Err(ApiError::Validation(problems))
    }
}

fn optional_date(field: &str, raw: Option<&str>) -> ApiResult<Option<Date>> {
    raw.map(str::trim)
        .filter(|value| !value.is_empty())
        .map(|value| parse_date(field, value))
        .transpose()
}

/// Create a test cycle. Its key is the next free `{PROJECT_KEY}-C{n}`.
#[utoipa::path(
    post,
    path = "/v1/workspaces/{workspace_id}/projects/{project_id}/cycles",
    tag = tags::TEST_CYCLES,
    security(("session" = [])),
    params(
        ("workspace_id" = Uuid, Path, description = "Workspace id"),
        ("project_id" = Uuid, Path, description = "Project id"),
    ),
    request_body = CreateCycleRequest,
    responses(
        (status = 201, description = "Cycle created, without executions", body = TestCycle),
        (status = 400, description = "Malformed request body", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "Caller may not plan cycles", body = ErrorBody),
        (status = 404, description = "Workspace or project not found", body = ErrorBody),
        (status = 409, description = "The project is archived", body = ErrorBody),
        (status = 422, description = "Invalid input", body = ErrorBody),
    )
)]
pub async fn create(
    State(state): State<AppState>,
    user: CurrentUser,
    Path((workspace_id, project_id)): Path<(Uuid, Uuid)>,
    ValidatedJson(body): ValidatedJson<CreateCycleRequest>,
) -> ApiResult<(StatusCode, Json<TestCycle>)> {
    let project = project_for(
        &state,
        &user,
        workspace_id,
        project_id,
        Permission::ManageCycles,
    )
    .await?;
    let fields = CycleFields {
        name: body.name,
        description: body.description.trim().to_owned(),
        status: body.status,
        environment: body.environment,
        build: body.build,
        planned_start: optional_date("planned_start", body.planned_start.as_deref())?,
        planned_end: optional_date("planned_end", body.planned_end.as_deref())?,
        owner_id: Some(body.owner_id.unwrap_or(user.id)),
    };
    let fields = checked(&state, workspace_id, fields, None).await?;

    let mut tx = state.db.begin().await?;
    let number = db::test_cycles::allocate_number(&mut *tx, project.id).await?;
    let (cycle_id, key) = db::test_cycles::insert(
        &mut *tx,
        project.id,
        &project.key,
        number,
        &fields,
        user.id,
        None,
    )
    .await?;
    db::audit::record(
        &mut *tx,
        AuditEntry {
            workspace_id,
            actor_id: user.id,
            action: "test_cycle.created",
            entity_type: "test_cycle",
            entity_id: cycle_id,
            metadata: json!({ "project_id": project.id, "key": key, "name": fields.name }),
        },
    )
    .await?;
    let row = db::test_cycles::find(&mut *tx, project.id, cycle_id)
        .await?
        .ok_or(ApiError::NotFound("test cycle"))?;
    tx.commit().await?;
    Ok((
        StatusCode::CREATED,
        Json(TestCycle::from_parts(row, Default::default())),
    ))
}

/// A test cycle with its progress.
#[utoipa::path(
    get,
    path = "/v1/workspaces/{workspace_id}/projects/{project_id}/cycles/{cycle_id}",
    tag = tags::TEST_CYCLES,
    security(("session" = [])),
    params(
        ("workspace_id" = Uuid, Path, description = "Workspace id"),
        ("project_id" = Uuid, Path, description = "Project id"),
        ("cycle_id" = String, Path, description = "Cycle id, or its key such as `CHK-C3`"),
    ),
    responses(
        (status = 200, description = "Test cycle", body = TestCycle),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 404, description = "Workspace, project or cycle not found", body = ErrorBody),
    )
)]
pub async fn get(
    State(state): State<AppState>,
    user: CurrentUser,
    Path((workspace_id, project_id, cycle_ref)): Path<(Uuid, Uuid, String)>,
) -> ApiResult<Json<TestCycle>> {
    let (_, cycle) = cycle_for(
        &state,
        &user,
        workspace_id,
        project_id,
        &cycle_ref,
        Permission::Read,
    )
    .await?;
    let counts = db::test_cycles::counts(&state.db, cycle.id).await?;
    Ok(Json(TestCycle::from_parts(cycle, counts)))
}

/// Changes to a cycle. Omitted fields keep their value; `null` clears the
/// optional ones.
#[derive(Debug, Deserialize, Validate, ToSchema)]
pub struct UpdateCycleRequest {
    pub name: Option<String>,
    pub description: Option<String>,
    pub status: Option<CycleStatus>,
    pub environment: Option<String>,
    pub build: Option<String>,
    /// `YYYY-MM-DD`; `null` clears it.
    #[serde(default, deserialize_with = "double_option")]
    #[schema(value_type = Option<String>)]
    pub planned_start: Option<Option<String>>,
    /// `YYYY-MM-DD`; `null` clears it.
    #[serde(default, deserialize_with = "double_option")]
    #[schema(value_type = Option<String>)]
    pub planned_end: Option<Option<String>>,
    /// `null` clears the owner.
    #[serde(default, deserialize_with = "double_option")]
    #[schema(value_type = Option<Uuid>)]
    pub owner_id: Option<Option<Uuid>>,
}

/// Edit a test cycle: its details and its status.
#[utoipa::path(
    patch,
    path = "/v1/workspaces/{workspace_id}/projects/{project_id}/cycles/{cycle_id}",
    tag = tags::TEST_CYCLES,
    security(("session" = [])),
    params(
        ("workspace_id" = Uuid, Path, description = "Workspace id"),
        ("project_id" = Uuid, Path, description = "Project id"),
        ("cycle_id" = String, Path, description = "Cycle id, or its key such as `CHK-C3`"),
    ),
    request_body = UpdateCycleRequest,
    responses(
        (status = 200, description = "Cycle after the change", body = TestCycle),
        (status = 400, description = "Malformed request body", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "Caller may not plan cycles", body = ErrorBody),
        (status = 404, description = "Workspace, project or cycle not found", body = ErrorBody),
        (status = 409, description = "The project or the cycle is archived", body = ErrorBody),
        (status = 422, description = "Invalid input", body = ErrorBody),
    )
)]
pub async fn update(
    State(state): State<AppState>,
    user: CurrentUser,
    Path((workspace_id, project_id, cycle_ref)): Path<(Uuid, Uuid, String)>,
    ValidatedJson(body): ValidatedJson<UpdateCycleRequest>,
) -> ApiResult<Json<TestCycle>> {
    let (project, cycle) = cycle_for(
        &state,
        &user,
        workspace_id,
        project_id,
        &cycle_ref,
        Permission::ManageCycles,
    )
    .await?;

    let current = CycleFields::from(&cycle);
    let mut next = current.clone();
    if let Some(name) = body.name {
        next.name = name.trim().to_owned();
    }
    if let Some(description) = body.description {
        next.description = description.trim().to_owned();
    }
    if let Some(status) = body.status {
        next.status = status;
    }
    if let Some(environment) = body.environment {
        next.environment = environment.trim().to_owned();
    }
    if let Some(build) = body.build {
        next.build = build.trim().to_owned();
    }
    if let Some(start) = body.planned_start {
        next.planned_start = optional_date("planned_start", start.as_deref())?;
    }
    if let Some(end) = body.planned_end {
        next.planned_end = optional_date("planned_end", end.as_deref())?;
    }
    if let Some(owner_id) = body.owner_id {
        next.owner_id = owner_id;
    }
    let next = checked(&state, workspace_id, next, current.owner_id).await?;

    let mut tx = state.db.begin().await?;
    db::test_cycles::lock(&mut *tx, project.id, cycle.id).await?;
    if next != current {
        db::test_cycles::update(&mut *tx, cycle.id, &next, user.id).await?;
        db::audit::record(
            &mut *tx,
            AuditEntry {
                workspace_id,
                actor_id: user.id,
                action: if next.status == current.status {
                    "test_cycle.updated"
                } else {
                    "test_cycle.status_changed"
                },
                entity_type: "test_cycle",
                entity_id: cycle.id,
                metadata: json!({
                    "key": cycle.key,
                    "from_status": current.status,
                    "to_status": next.status,
                }),
            },
        )
        .await?;
    }
    let row = db::test_cycles::find(&mut *tx, project.id, cycle.id)
        .await?
        .ok_or(ApiError::NotFound("test cycle"))?;
    let counts = db::test_cycles::counts(&mut *tx, cycle.id).await?;
    tx.commit().await?;
    Ok(Json(TestCycle::from_parts(row, counts)))
}

async fn set_archived(
    state: AppState,
    user: CurrentUser,
    workspace_id: Uuid,
    project_id: Uuid,
    cycle_ref: &str,
    archived: bool,
) -> ApiResult<Json<TestCycle>> {
    // Restoring must work on an archived cycle, so only the project's
    // archive state and the permission are checked here.
    let project = project_for(
        &state,
        &user,
        workspace_id,
        project_id,
        Permission::ManageCycles,
    )
    .await?;
    let cycle = super::find_cycle(&state, &project, cycle_ref).await?;

    let mut tx = state.db.begin().await?;
    db::test_cycles::lock(&mut *tx, project.id, cycle.id).await?;
    if cycle.archived_at.is_some() != archived {
        db::test_cycles::set_archived(&mut *tx, cycle.id, archived, user.id).await?;
        db::audit::record(
            &mut *tx,
            AuditEntry {
                workspace_id,
                actor_id: user.id,
                action: if archived {
                    "test_cycle.archived"
                } else {
                    "test_cycle.restored"
                },
                entity_type: "test_cycle",
                entity_id: cycle.id,
                metadata: json!({ "key": cycle.key }),
            },
        )
        .await?;
    }
    let row = db::test_cycles::find(&mut *tx, project.id, cycle.id)
        .await?
        .ok_or(ApiError::NotFound("test cycle"))?;
    let counts = db::test_cycles::counts(&mut *tx, cycle.id).await?;
    tx.commit().await?;
    Ok(Json(TestCycle::from_parts(row, counts)))
}

/// Archive a cycle: it leaves the list and becomes read-only, results kept.
#[utoipa::path(
    post,
    path = "/v1/workspaces/{workspace_id}/projects/{project_id}/cycles/{cycle_id}/archive",
    tag = tags::TEST_CYCLES,
    security(("session" = [])),
    params(
        ("workspace_id" = Uuid, Path, description = "Workspace id"),
        ("project_id" = Uuid, Path, description = "Project id"),
        ("cycle_id" = String, Path, description = "Cycle id, or its key such as `CHK-C3`"),
    ),
    responses(
        (status = 200, description = "Cycle archived", body = TestCycle),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "Caller may not plan cycles", body = ErrorBody),
        (status = 404, description = "Workspace, project or cycle not found", body = ErrorBody),
        (status = 409, description = "The project is archived", body = ErrorBody),
    )
)]
pub async fn archive(
    State(state): State<AppState>,
    user: CurrentUser,
    Path((workspace_id, project_id, cycle_ref)): Path<(Uuid, Uuid, String)>,
) -> ApiResult<Json<TestCycle>> {
    set_archived(state, user, workspace_id, project_id, &cycle_ref, true).await
}

/// Bring an archived cycle back.
#[utoipa::path(
    post,
    path = "/v1/workspaces/{workspace_id}/projects/{project_id}/cycles/{cycle_id}/restore",
    tag = tags::TEST_CYCLES,
    security(("session" = [])),
    params(
        ("workspace_id" = Uuid, Path, description = "Workspace id"),
        ("project_id" = Uuid, Path, description = "Project id"),
        ("cycle_id" = String, Path, description = "Cycle id, or its key such as `CHK-C3`"),
    ),
    responses(
        (status = 200, description = "Cycle restored", body = TestCycle),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "Caller may not plan cycles", body = ErrorBody),
        (status = 404, description = "Workspace, project or cycle not found", body = ErrorBody),
        (status = 409, description = "The project is archived", body = ErrorBody),
    )
)]
pub async fn restore(
    State(state): State<AppState>,
    user: CurrentUser,
    Path((workspace_id, project_id, cycle_ref)): Path<(Uuid, Uuid, String)>,
) -> ApiResult<Json<TestCycle>> {
    set_archived(state, user, workspace_id, project_id, &cycle_ref, false).await
}
