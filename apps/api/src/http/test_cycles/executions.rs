//! The executions of a cycle: choosing cases, assigning them, recording
//! results step by step, re-runs, defects and the bug report.

use std::collections::{HashMap, HashSet};

use axum::{
    Json,
    extract::{Path, Query, State, rejection::QueryRejection},
    http::StatusCode,
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::PgConnection;
use time::{OffsetDateTime, format_description::well_known::Rfc3339};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;
use validator::Validate;

use super::{
    TestExecutionSummary, cycle_for, evidence::Evidence, execution_for, status_list, summaries,
};
use crate::{
    auth::CurrentUser,
    db::{
        self,
        audit::AuditEntry,
        projects::ProjectRow,
        test_cases::{CaseFilter, CaseSort},
        test_cycles::CycleRow,
        test_executions::{ExecutionFilter, ExecutionRow, RunResult, RunRow},
    },
    domain::{
        Permission,
        bug_report::{self, BugReport, BugReportInput, BugReportLink},
        execution::{CycleStatus, ExecutionStatus, StepStatus, suggest_status},
        test_case::{
            Automation, CaseContent, CaseType, Link, LinkKind, Priority, Status, Step,
            check_link_ref,
        },
    },
    error::{ApiError, ApiResult, ErrorBody, FieldError},
    http::{
        tags,
        test_cases::{UserRef, project_for},
        validation::{ValidatedJson, double_option},
    },
    state::AppState,
};

/// Most cases one "add cases" request may add.
pub const ADD_MAX: usize = 1_000;
/// Longest actual result or comment, in characters.
pub const RESULT_TEXT_MAX: usize = 10_000;
/// Most defect links on one execution.
pub const DEFECTS_MAX: usize = 20;

#[derive(Debug, Default, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ExecutionQuery {
    /// Statuses, e.g. `failed,blocked`.
    pub status: Option<String>,
    /// A user id, or `unassigned`.
    pub assignee: Option<String>,
    /// Text found in the case key or title, ignoring case.
    pub q: Option<String>,
}

/// List the executions of a cycle in their order.
#[utoipa::path(
    get,
    path = "/v1/workspaces/{workspace_id}/projects/{project_id}/cycles/{cycle_id}/executions",
    tag = tags::TEST_CYCLES,
    security(("session" = [])),
    params(
        ("workspace_id" = Uuid, Path, description = "Workspace id"),
        ("project_id" = Uuid, Path, description = "Project id"),
        ("cycle_id" = String, Path, description = "Cycle id, or its key such as `CHK-C3`"),
        ExecutionQuery,
    ),
    responses(
        (status = 200, description = "Executions in cycle order", body = [TestExecutionSummary]),
        (status = 400, description = "Malformed query string", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 404, description = "Workspace, project or cycle not found", body = ErrorBody),
        (status = 422, description = "Unknown status or assignee", body = ErrorBody),
    )
)]
pub async fn list(
    State(state): State<AppState>,
    user: CurrentUser,
    Path((workspace_id, project_id, cycle_ref)): Path<(Uuid, Uuid, String)>,
    query: Result<Query<ExecutionQuery>, QueryRejection>,
) -> ApiResult<Json<Vec<TestExecutionSummary>>> {
    let Query(query) = query.map_err(|rejection| ApiError::BadRequest(rejection.body_text()))?;
    let (_, cycle) = cycle_for(
        &state,
        &user,
        workspace_id,
        project_id,
        &cycle_ref,
        Permission::Read,
    )
    .await?;
    let mut filter = ExecutionFilter {
        statuses: status_list(query.status.as_deref())?,
        search: query
            .q
            .as_deref()
            .map(str::trim)
            .filter(|q| !q.is_empty())
            .map(ToOwned::to_owned),
        ..ExecutionFilter::default()
    };
    match query.assignee.as_deref().map(str::trim) {
        None | Some("") => {}
        Some("unassigned") => filter.unassigned = true,
        Some(raw) => {
            filter.assignee_id = Some(Uuid::parse_str(raw).map_err(|_| {
                ApiError::invalid_field("assignee", "must be a user id or \"unassigned\"")
            })?);
        }
    }
    let rows = db::test_executions::list(&state.db, cycle.id, &filter).await?;
    Ok(Json(summaries(&state, rows).await?))
}

/// Cases picked by folder and filters instead of one by one. Every active
/// case that matches all of the given criteria is added.
#[derive(Debug, Default, Deserialize, ToSchema)]
pub struct CaseSelection {
    /// A folder id, or `root` for cases outside every folder.
    pub folder_id: Option<String>,
    /// With a folder, include the cases of its subfolders. Default `true`.
    pub include_subfolders: Option<bool>,
    #[serde(default)]
    pub statuses: Vec<Status>,
    #[serde(default)]
    pub priorities: Vec<Priority>,
    #[serde(default)]
    pub types: Vec<CaseType>,
    #[serde(default)]
    pub automations: Vec<Automation>,
    /// Cases with at least one of these labels.
    #[serde(default)]
    pub labels: Vec<String>,
    /// Text found in the key or title.
    pub q: Option<String>,
}

/// Which cases to add to a cycle: `case_ids`, or a `filter`, not both.
#[derive(Debug, Deserialize, Validate, ToSchema)]
pub struct AddCasesRequest {
    /// Cases picked one by one, at most 1000.
    #[serde(default)]
    #[validate(length(max = 1000, message = "must list at most 1000 cases"))]
    pub case_ids: Vec<Uuid>,
    pub filter: Option<CaseSelection>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AddCasesResult {
    /// Executions created.
    pub added: u64,
    /// Matching cases that were already in the cycle.
    pub already_in_cycle: u64,
}

async fn selected_cases(
    state: &AppState,
    project: &ProjectRow,
    body: &AddCasesRequest,
) -> ApiResult<Vec<Uuid>> {
    match (&body.filter, body.case_ids.is_empty()) {
        (Some(_), false) => Err(ApiError::invalid_field(
            "case_ids",
            "send either case_ids or filter, not both",
        )),
        (None, true) => Err(ApiError::invalid_field(
            "case_ids",
            "pick cases with case_ids or a filter",
        )),
        (None, false) => {
            let mut seen = HashSet::new();
            let ids: Vec<Uuid> = body
                .case_ids
                .iter()
                .copied()
                .filter(|id| seen.insert(*id))
                .collect();
            let rows = db::test_cases::find_many(&state.db, project.id, &ids).await?;
            if rows.len() != ids.len() {
                return Err(ApiError::invalid_field(
                    "case_ids",
                    "some of the cases are not in this project",
                ));
            }
            if rows.iter().any(|row| row.archived_at.is_some()) {
                return Err(ApiError::invalid_field(
                    "case_ids",
                    "archived cases cannot be added to a cycle",
                ));
            }
            // In key order, like the library lists them.
            let mut rows = rows;
            rows.sort_by_key(|row| row.number);
            Ok(rows.into_iter().map(|row| row.id).collect())
        }
        (Some(selection), true) => {
            let mut filter = CaseFilter {
                archived: false,
                statuses: selection
                    .statuses
                    .iter()
                    .map(|s| s.as_str().to_owned())
                    .collect(),
                priorities: selection
                    .priorities
                    .iter()
                    .map(|p| p.as_str().to_owned())
                    .collect(),
                types: selection
                    .types
                    .iter()
                    .map(|t| t.as_str().to_owned())
                    .collect(),
                automations: selection
                    .automations
                    .iter()
                    .map(|a| a.as_str().to_owned())
                    .collect(),
                labels: selection.labels.clone(),
                search: selection
                    .q
                    .as_deref()
                    .map(str::trim)
                    .filter(|q| !q.is_empty())
                    .map(ToOwned::to_owned),
                ..CaseFilter::default()
            };
            match selection.folder_id.as_deref().map(str::trim) {
                None | Some("") => {}
                Some("root") => filter.root_only = true,
                Some(raw) => {
                    let folder_id = Uuid::parse_str(raw).map_err(|_| {
                        ApiError::invalid_field(
                            "filter.folder_id",
                            "must be a folder id or \"root\"",
                        )
                    })?;
                    if db::test_folders::find(&state.db, project.id, folder_id)
                        .await?
                        .is_none()
                    {
                        return Err(ApiError::invalid_field(
                            "filter.folder_id",
                            "is not a folder of this project",
                        ));
                    }
                    filter.folder_ids = Some(if selection.include_subfolders.unwrap_or(true) {
                        db::test_folders::subtree_ids(&state.db, project.id, folder_id).await?
                    } else {
                        vec![folder_id]
                    });
                }
            }
            let limit = i64::try_from(ADD_MAX + 1).unwrap_or(i64::MAX);
            let rows = db::test_cases::list(
                &state.db,
                project.id,
                &filter,
                CaseSort {
                    field: "key",
                    ascending: true,
                },
                limit,
                0,
            )
            .await?;
            if rows.len() > ADD_MAX {
                return Err(ApiError::invalid_field(
                    "filter",
                    "more than 1000 cases match; narrow the filter",
                ));
            }
            Ok(rows.into_iter().map(|row| row.id).collect())
        }
    }
}

/// Add cases to a cycle, by selection or by folder and filters. Each becomes
/// an execution pinned to the case's current version. Cases already in the
/// cycle are skipped.
#[utoipa::path(
    post,
    path = "/v1/workspaces/{workspace_id}/projects/{project_id}/cycles/{cycle_id}/executions",
    tag = tags::TEST_CYCLES,
    security(("session" = [])),
    params(
        ("workspace_id" = Uuid, Path, description = "Workspace id"),
        ("project_id" = Uuid, Path, description = "Project id"),
        ("cycle_id" = String, Path, description = "Cycle id, or its key such as `CHK-C3`"),
    ),
    request_body = AddCasesRequest,
    responses(
        (status = 200, description = "How many cases were added", body = AddCasesResult),
        (status = 400, description = "Malformed request body", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "Caller may not plan cycles", body = ErrorBody),
        (status = 404, description = "Workspace, project or cycle not found", body = ErrorBody),
        (status = 409, description = "The project or the cycle is archived", body = ErrorBody),
        (status = 422, description = "No selection, unknown or archived cases, or too many matches", body = ErrorBody),
    )
)]
pub async fn add(
    State(state): State<AppState>,
    user: CurrentUser,
    Path((workspace_id, project_id, cycle_ref)): Path<(Uuid, Uuid, String)>,
    ValidatedJson(body): ValidatedJson<AddCasesRequest>,
) -> ApiResult<Json<AddCasesResult>> {
    let (project, cycle) = cycle_for(
        &state,
        &user,
        workspace_id,
        project_id,
        &cycle_ref,
        Permission::ManageCycles,
    )
    .await?;
    let case_ids = selected_cases(&state, &project, &body).await?;

    let mut tx = state.db.begin().await?;
    db::test_cycles::lock(&mut *tx, project.id, cycle.id).await?;
    let added =
        db::test_executions::add_cases(&mut *tx, project.id, cycle.id, &case_ids, user.id).await?;
    if added > 0 {
        db::audit::record(
            &mut *tx,
            AuditEntry {
                workspace_id,
                actor_id: user.id,
                action: "test_cycle.cases_added",
                entity_type: "test_cycle",
                entity_id: cycle.id,
                metadata: json!({
                    "key": cycle.key,
                    "added": added,
                    "by": if body.filter.is_some() { "filter" } else { "selection" },
                }),
            },
        )
        .await?;
    }
    tx.commit().await?;
    Ok(Json(AddCasesResult {
        added,
        already_in_cycle: u64::try_from(case_ids.len()).unwrap_or(u64::MAX) - added,
    }))
}

/// The same change to many executions of a cycle.
#[derive(Debug, Deserialize, Validate, ToSchema)]
pub struct BulkExecutionsRequest {
    /// 1 to 500 executions of this cycle.
    #[validate(length(min = 1, max = 500, message = "must list between 1 and 500 executions"))]
    pub execution_ids: Vec<Uuid>,
    /// Assign them to this member; `null` unassigns them. Needs
    /// `manage_cycles`.
    #[serde(default, deserialize_with = "double_option")]
    #[schema(value_type = Option<Uuid>)]
    pub assignee_id: Option<Option<Uuid>>,
    /// Record this result on each one's current attempt: `passed`,
    /// `failed`, `blocked` or `skipped`. Needs `execute_tests`.
    pub status: Option<ExecutionStatus>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct BulkExecutionsResult {
    /// Executions that changed.
    pub updated: usize,
}

/// Assign many executions, or record the same result on them, at once.
#[utoipa::path(
    post,
    path = "/v1/workspaces/{workspace_id}/projects/{project_id}/cycles/{cycle_id}/executions/bulk",
    tag = tags::TEST_CYCLES,
    security(("session" = [])),
    params(
        ("workspace_id" = Uuid, Path, description = "Workspace id"),
        ("project_id" = Uuid, Path, description = "Project id"),
        ("cycle_id" = String, Path, description = "Cycle id, or its key such as `CHK-C3`"),
    ),
    request_body = BulkExecutionsRequest,
    responses(
        (status = 200, description = "Every execution was updated", body = BulkExecutionsResult),
        (status = 400, description = "Malformed request body", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "Caller may not assign (manage_cycles) or record results (execute_tests)", body = ErrorBody),
        (status = 404, description = "Workspace, project or cycle not found", body = ErrorBody),
        (status = 409, description = "The project or the cycle is archived", body = ErrorBody),
        (status = 422, description = "Nothing to change, a non-member assignee, a non-final status, or executions of another cycle", body = ErrorBody),
    )
)]
pub async fn bulk(
    State(state): State<AppState>,
    user: CurrentUser,
    Path((workspace_id, project_id, cycle_ref)): Path<(Uuid, Uuid, String)>,
    ValidatedJson(body): ValidatedJson<BulkExecutionsRequest>,
) -> ApiResult<Json<BulkExecutionsResult>> {
    if body.assignee_id.is_none() && body.status.is_none() {
        return Err(ApiError::invalid_field(
            "execution_ids",
            "say what to change: assignee_id or status",
        ));
    }
    let (project, cycle) = cycle_for(
        &state,
        &user,
        workspace_id,
        project_id,
        &cycle_ref,
        Permission::Read,
    )
    .await?;
    if body.assignee_id.is_some() {
        user.authorize(&state, workspace_id, Permission::ManageCycles)
            .await?;
    }
    if body.status.is_some() {
        user.authorize(&state, workspace_id, Permission::ExecuteTests)
            .await?;
    }
    if project.archived_at.is_some() {
        return Err(ApiError::ProjectArchived);
    }
    if cycle.archived_at.is_some() {
        return Err(ApiError::Conflict(
            "the cycle is archived; restore it to change it".into(),
        ));
    }
    if let Some(status) = body.status
        && !status.is_final()
    {
        return Err(ApiError::invalid_field(
            "status",
            "must be passed, failed, blocked or skipped",
        ));
    }
    if let Some(Some(assignee_id)) = body.assignee_id
        && db::workspaces::find_role(&state.db, workspace_id, assignee_id)
            .await?
            .is_none()
    {
        return Err(ApiError::invalid_field(
            "assignee_id",
            "must be a member of the workspace",
        ));
    }

    let mut ids = body.execution_ids.clone();
    ids.sort_unstable();
    ids.dedup();
    let mut tx = state.db.begin().await?;
    let found = db::test_executions::ids_in_cycle(&mut *tx, cycle.id, &ids).await?;
    if found.len() != ids.len() {
        return Err(ApiError::invalid_field(
            "execution_ids",
            format!(
                "{} of the executions are not in this cycle",
                ids.len() - found.len()
            ),
        ));
    }

    let mut updated = HashSet::new();
    if let Some(assignee_id) = body.assignee_id {
        let before =
            db::test_executions::list(&mut *tx, cycle.id, &ExecutionFilter::default()).await?;
        db::test_executions::set_assignee(&mut *tx, cycle.id, &ids, assignee_id).await?;
        updated.extend(
            before
                .iter()
                .filter(|row| ids.contains(&row.id) && row.assignee_id != assignee_id)
                .map(|row| row.id),
        );
    }
    if let Some(status) = body.status {
        for id in &ids {
            let Some(execution) = db::test_executions::find(&mut *tx, project.id, *id).await?
            else {
                continue;
            };
            let (run, _) = ensure_run(&mut tx, &cycle, &execution, user.id).await?;
            if run.status == status {
                continue;
            }
            let steps = steps_of_version(&mut tx, execution.case_id, run.case_version).await?;
            let results = step_statuses(&mut tx, run.id, steps.len()).await?;
            write_result(
                &mut tx,
                &run,
                ResultChange {
                    status: Some(status),
                    comment: None,
                    duration_seconds: None,
                },
                &results,
                user.id,
            )
            .await?;
            db::test_executions::sync_summary(&mut *tx, execution.id).await?;
            updated.insert(*id);
        }
    }

    db::audit::record(
        &mut *tx,
        AuditEntry {
            workspace_id,
            actor_id: user.id,
            action: "test_executions.bulk_updated",
            entity_type: "test_cycle",
            entity_id: cycle.id,
            metadata: json!({
                "key": cycle.key,
                "execution_ids": ids,
                "assignee_id": body.assignee_id,
                "status": body.status,
                "updated": updated.len(),
            }),
        },
    )
    .await?;
    tx.commit().await?;
    Ok(Json(BulkExecutionsResult {
        updated: updated.len(),
    }))
}

/// The cycle an execution belongs to, as shown in the player's header.
#[derive(Debug, Serialize, ToSchema)]
pub struct CycleRef {
    pub id: Uuid,
    #[schema(example = "CHK-C3")]
    pub key: String,
    pub name: String,
    pub status: CycleStatus,
    pub environment: String,
    pub build: String,
    pub archived: bool,
}

/// The case as it was at the version an attempt runs.
#[derive(Debug, Serialize, ToSchema)]
pub struct PinnedCase {
    pub version: i32,
    pub title: String,
    pub objective: String,
    pub preconditions: String,
    pub priority: Priority,
    pub steps: Vec<Step>,
    /// Requirements and issues the case covers.
    pub links: Vec<Link>,
}

/// The result of one step in an attempt.
#[derive(Debug, Serialize, ToSchema)]
pub struct StepResult {
    /// From 1.
    pub position: i32,
    pub status: StepStatus,
    pub actual_result: String,
}

/// One attempt at an execution.
#[derive(Debug, Serialize, ToSchema)]
pub struct TestRun {
    pub id: Uuid,
    /// From 1; a re-run adds one.
    pub attempt: i32,
    /// The case version this attempt runs.
    pub case_version: i32,
    pub status: ExecutionStatus,
    /// What the step results point to now; `null` while they point nowhere.
    pub suggested_status: Option<ExecutionStatus>,
    /// The recorded status differs from what the steps suggested when it was set.
    pub status_overridden: bool,
    pub comment: String,
    pub duration_seconds: Option<i32>,
    pub started_by: Option<UserRef>,
    #[serde(with = "time::serde::rfc3339")]
    pub started_at: OffsetDateTime,
    pub executed_by: Option<UserRef>,
    #[serde(with = "time::serde::rfc3339::option")]
    pub executed_at: Option<OffsetDateTime>,
    /// One entry per step of `case_version`, in order. Empty in `history`.
    pub step_results: Vec<StepResult>,
}

impl TestRun {
    fn from_row(row: RunRow, step_results: Vec<StepResult>) -> Self {
        let statuses: Vec<StepStatus> = step_results.iter().map(|r| r.status).collect();
        Self {
            id: row.id,
            attempt: row.attempt,
            case_version: row.case_version,
            status: row.status,
            suggested_status: if step_results.is_empty() {
                row.suggested_status
            } else {
                suggest_status(&statuses)
            },
            status_overridden: row.status_overridden,
            comment: row.comment,
            duration_seconds: row.duration_seconds,
            started_by: UserRef::from_parts(row.started_by, row.started_by_name),
            started_at: row.started_at,
            executed_by: UserRef::from_parts(row.executed_by, row.executed_by_name),
            executed_at: row.executed_at,
            step_results,
        }
    }
}

/// Everything the execution player shows.
#[derive(Debug, Serialize, ToSchema)]
pub struct TestExecution {
    #[serde(flatten)]
    pub summary: TestExecutionSummary,
    pub cycle: CycleRef,
    /// The case at the version of the latest attempt (or the pinned version
    /// before the first attempt).
    pub case: PinnedCase,
    /// The latest attempt with its step results; `null` before the first.
    pub run: Option<TestRun>,
    /// Every attempt, newest first, without step results.
    pub history: Vec<TestRun>,
    /// Files of every attempt, oldest first.
    pub evidence: Vec<Evidence>,
    /// 1-based place of this execution in the cycle, and the cycle's size.
    pub position: usize,
    pub cycle_size: usize,
    pub previous_id: Option<Uuid>,
    pub next_id: Option<Uuid>,
}

/// The content of a case at a version, from its snapshot.
async fn content_at(
    conn: &mut PgConnection,
    case_id: Uuid,
    version: i32,
) -> ApiResult<CaseContent> {
    let (_, snapshot) = db::test_cases::version(&mut *conn, case_id, version)
        .await?
        .ok_or(ApiError::NotFound("version"))?;
    serde_json::from_value(snapshot)
        .map_err(|e| ApiError::Internal(anyhow::anyhow!("unreadable snapshot: {e}")))
}

async fn steps_of_version(
    conn: &mut PgConnection,
    case_id: Uuid,
    version: i32,
) -> ApiResult<Vec<Step>> {
    Ok(content_at(conn, case_id, version).await?.steps)
}

/// One status per step, `not_run` where nothing was recorded.
async fn step_statuses(
    conn: &mut PgConnection,
    run_id: Uuid,
    step_count: usize,
) -> ApiResult<Vec<StepStatus>> {
    let mut statuses = vec![StepStatus::NotRun; step_count];
    for row in db::test_executions::step_results(&mut *conn, run_id).await? {
        if let Some(slot) = usize::try_from(row.position - 1)
            .ok()
            .and_then(|index| statuses.get_mut(index))
        {
            *slot = row.status;
        }
    }
    Ok(statuses)
}

/// The latest attempt, or a first one started now. Starting the first
/// attempt of a planned cycle moves the cycle to `in_progress`.
async fn ensure_run(
    conn: &mut PgConnection,
    cycle: &CycleRow,
    execution: &ExecutionRow,
    actor_id: Uuid,
) -> ApiResult<(RunRow, bool)> {
    if let Some(run) = db::test_executions::latest_run(&mut *conn, execution.id).await? {
        return Ok((run, false));
    }
    db::test_executions::insert_run(
        &mut *conn,
        execution.id,
        1,
        execution.case_version,
        actor_id,
        None,
    )
    .await?;
    db::test_executions::sync_summary(&mut *conn, execution.id).await?;
    db::test_cycles::start_if_planned(&mut *conn, cycle.id).await?;
    let run = db::test_executions::latest_run(&mut *conn, execution.id)
        .await?
        .ok_or(ApiError::NotFound("execution"))?;
    Ok((run, true))
}

/// What a result request changes on the current attempt.
#[derive(Debug, Clone, Default)]
struct ResultChange {
    status: Option<ExecutionStatus>,
    comment: Option<String>,
    duration_seconds: Option<Option<i32>>,
}

/// Writes a result on an attempt. A final status records who and when; the
/// suggestion from `step_statuses` is stored, and so is whether the person
/// chose something else. Returns `(suggested, overridden)`.
async fn write_result(
    conn: &mut PgConnection,
    run: &RunRow,
    change: ResultChange,
    step_statuses: &[StepStatus],
    actor_id: Uuid,
) -> ApiResult<(Option<ExecutionStatus>, bool)> {
    let status = change.status.unwrap_or(run.status);
    let suggested = suggest_status(step_statuses);
    let overridden = status.is_final() && suggested.is_some_and(|s| s != status);
    let status_changed = status != run.status;
    let (executed_by, executed_at) = if !status.is_final() {
        (None, None)
    } else if status_changed || run.executed_at.is_none() {
        (Some(actor_id), Some(OffsetDateTime::now_utc()))
    } else {
        (run.executed_by, run.executed_at)
    };
    db::test_executions::update_run(
        &mut *conn,
        run.id,
        &RunResult {
            status,
            suggested_status: if status_changed || change.status.is_some() {
                suggested
            } else {
                run.suggested_status
            },
            status_overridden: if status_changed || change.status.is_some() {
                overridden
            } else {
                run.status_overridden
            },
            comment: change.comment.unwrap_or_else(|| run.comment.clone()),
            duration_seconds: change.duration_seconds.unwrap_or(run.duration_seconds),
            executed_by,
            executed_at,
        },
    )
    .await?;
    Ok((suggested, overridden))
}

/// Loads everything the player shows, with `conn` (inside the caller's
/// transaction when there is one).
pub(crate) async fn load_detail(
    conn: &mut PgConnection,
    project_id: Uuid,
    execution_id: Uuid,
) -> ApiResult<TestExecution> {
    let row = db::test_executions::find(&mut *conn, project_id, execution_id)
        .await?
        .ok_or(ApiError::NotFound("execution"))?;
    let cycle = db::test_cycles::find(&mut *conn, project_id, row.cycle_id)
        .await?
        .ok_or(ApiError::NotFound("execution"))?;
    let runs = db::test_executions::runs(&mut *conn, row.id).await?;
    let latest = runs.first().cloned();
    let shown_version = latest
        .as_ref()
        .map_or(row.case_version, |run| run.case_version);
    let content = content_at(conn, row.case_id, shown_version).await?;

    let run = match latest {
        Some(run) => {
            let recorded: HashMap<i32, (StepStatus, String)> =
                db::test_executions::step_results(&mut *conn, run.id)
                    .await?
                    .into_iter()
                    .map(|r| (r.position, (r.status, r.actual_result)))
                    .collect();
            let step_results = (1..)
                .take(content.steps.len())
                .map(|position| {
                    let (status, actual_result) =
                        recorded.get(&position).cloned().unwrap_or_default();
                    StepResult {
                        position,
                        status,
                        actual_result,
                    }
                })
                .collect();
            Some(TestRun::from_row(run, step_results))
        }
        None => None,
    };
    let history = runs
        .into_iter()
        .map(|run| TestRun::from_row(run, Vec::new()))
        .collect();
    let evidence = db::evidence::list(&mut *conn, row.id)
        .await?
        .into_iter()
        .map(|file| Evidence::from_row(file, project_id))
        .collect();
    let order = db::test_executions::ids_in_order(&mut *conn, cycle.id).await?;
    let index = order.iter().position(|id| *id == row.id).unwrap_or(0);
    let defects = db::test_executions::defects(&mut *conn, row.id).await?;

    Ok(TestExecution {
        cycle: CycleRef {
            id: cycle.id,
            key: cycle.key,
            name: cycle.name,
            status: cycle.status,
            environment: cycle.environment,
            build: cycle.build,
            archived: cycle.archived_at.is_some(),
        },
        case: PinnedCase {
            version: shown_version,
            title: content.title,
            objective: content.objective,
            preconditions: content.preconditions,
            priority: content.priority,
            steps: content.steps,
            links: content.links,
        },
        run,
        history,
        evidence,
        position: index + 1,
        cycle_size: order.len(),
        previous_id: index.checked_sub(1).and_then(|i| order.get(i).copied()),
        next_id: order.get(index + 1).copied(),
        summary: TestExecutionSummary::from_parts(row, defects),
    })
}

/// Loads the detail after a change and commits.
pub(crate) async fn finish(
    mut tx: sqlx::Transaction<'_, sqlx::Postgres>,
    project_id: Uuid,
    execution_id: Uuid,
) -> ApiResult<Json<TestExecution>> {
    let detail = load_detail(&mut tx, project_id, execution_id).await?;
    tx.commit().await?;
    Ok(Json(detail))
}

/// Starts a transaction with the execution locked.
pub(crate) async fn locked(
    state: &AppState,
    project: &ProjectRow,
    execution_id: Uuid,
) -> ApiResult<sqlx::Transaction<'static, sqlx::Postgres>> {
    let mut tx = state.db.begin().await?;
    if !db::test_executions::lock(&mut *tx, project.id, execution_id).await? {
        return Err(ApiError::NotFound("execution"));
    }
    Ok(tx)
}

/// An execution with everything the player needs: the case at the version
/// being run, the current attempt and its step results, earlier attempts,
/// evidence, defects and its neighbours in the cycle.
#[utoipa::path(
    get,
    path = "/v1/workspaces/{workspace_id}/projects/{project_id}/executions/{execution_id}",
    tag = tags::TEST_CYCLES,
    security(("session" = [])),
    params(
        ("workspace_id" = Uuid, Path, description = "Workspace id"),
        ("project_id" = Uuid, Path, description = "Project id"),
        ("execution_id" = Uuid, Path, description = "Execution id"),
    ),
    responses(
        (status = 200, description = "The execution", body = TestExecution),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 404, description = "Workspace, project or execution not found", body = ErrorBody),
    )
)]
pub async fn get(
    State(state): State<AppState>,
    user: CurrentUser,
    Path((workspace_id, project_id, execution_id)): Path<(Uuid, Uuid, Uuid)>,
) -> ApiResult<Json<TestExecution>> {
    let project = project_for(&state, &user, workspace_id, project_id, Permission::Read).await?;
    let mut conn = state.db.acquire().await?;
    Ok(Json(
        load_detail(&mut conn, project.id, execution_id).await?,
    ))
}

#[derive(Debug, Deserialize, Validate, ToSchema)]
pub struct UpdateExecutionRequest {
    /// A member of the workspace; `null` unassigns.
    #[serde(default, deserialize_with = "double_option")]
    #[schema(value_type = Option<Uuid>)]
    pub assignee_id: Option<Option<Uuid>>,
}

/// Assign an execution to a member of the workspace.
#[utoipa::path(
    patch,
    path = "/v1/workspaces/{workspace_id}/projects/{project_id}/executions/{execution_id}",
    tag = tags::TEST_CYCLES,
    security(("session" = [])),
    params(
        ("workspace_id" = Uuid, Path, description = "Workspace id"),
        ("project_id" = Uuid, Path, description = "Project id"),
        ("execution_id" = Uuid, Path, description = "Execution id"),
    ),
    request_body = UpdateExecutionRequest,
    responses(
        (status = 200, description = "The execution after the change", body = TestExecution),
        (status = 400, description = "Malformed request body", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "Caller may not plan cycles", body = ErrorBody),
        (status = 404, description = "Workspace, project or execution not found", body = ErrorBody),
        (status = 409, description = "The project or the cycle is archived", body = ErrorBody),
        (status = 422, description = "The assignee is not a member", body = ErrorBody),
    )
)]
pub async fn update(
    State(state): State<AppState>,
    user: CurrentUser,
    Path((workspace_id, project_id, execution_id)): Path<(Uuid, Uuid, Uuid)>,
    ValidatedJson(body): ValidatedJson<UpdateExecutionRequest>,
) -> ApiResult<Json<TestExecution>> {
    let (project, cycle, execution) = execution_for(
        &state,
        &user,
        workspace_id,
        project_id,
        execution_id,
        Permission::ManageCycles,
    )
    .await?;
    let mut tx = locked(&state, &project, execution_id).await?;
    if let Some(assignee_id) = body.assignee_id
        && assignee_id != execution.assignee_id
    {
        if let Some(id) = assignee_id
            && db::workspaces::find_role(&mut *tx, workspace_id, id)
                .await?
                .is_none()
        {
            return Err(ApiError::invalid_field(
                "assignee_id",
                "must be a member of the workspace",
            ));
        }
        db::test_executions::set_assignee(&mut *tx, cycle.id, &[execution.id], assignee_id).await?;
        db::audit::record(
            &mut *tx,
            AuditEntry {
                workspace_id,
                actor_id: user.id,
                action: "test_execution.assigned",
                entity_type: "test_execution",
                entity_id: execution.id,
                metadata: json!({ "cycle": cycle.key, "case": execution.case_key, "assignee_id": assignee_id }),
            },
        )
        .await?;
    }
    finish(tx, project.id, execution_id).await
}

#[derive(Debug, Default, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct RemoveQuery {
    /// Required to remove an execution that already has results.
    pub force: Option<bool>,
}

/// Remove a case from a cycle. An execution with results is only removed
/// with `force=true`; its attempts and evidence go with it.
#[utoipa::path(
    delete,
    path = "/v1/workspaces/{workspace_id}/projects/{project_id}/executions/{execution_id}",
    tag = tags::TEST_CYCLES,
    security(("session" = [])),
    params(
        ("workspace_id" = Uuid, Path, description = "Workspace id"),
        ("project_id" = Uuid, Path, description = "Project id"),
        ("execution_id" = Uuid, Path, description = "Execution id"),
        RemoveQuery,
    ),
    responses(
        (status = 204, description = "Removed from the cycle"),
        (status = 400, description = "Malformed query string", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "Caller may not plan cycles", body = ErrorBody),
        (status = 404, description = "Workspace, project or execution not found", body = ErrorBody),
        (status = 409, description = "The execution has results and `force` was not set (`execution_has_results`), or the cycle is archived", body = ErrorBody),
    )
)]
pub async fn remove(
    State(state): State<AppState>,
    user: CurrentUser,
    Path((workspace_id, project_id, execution_id)): Path<(Uuid, Uuid, Uuid)>,
    query: Result<Query<RemoveQuery>, QueryRejection>,
) -> ApiResult<StatusCode> {
    let Query(query) = query.map_err(|rejection| ApiError::BadRequest(rejection.body_text()))?;
    let (project, cycle, execution) = execution_for(
        &state,
        &user,
        workspace_id,
        project_id,
        execution_id,
        Permission::ManageCycles,
    )
    .await?;
    let mut tx = locked(&state, &project, execution_id).await?;
    let runs = db::test_executions::runs(&mut *tx, execution.id).await?;
    if !runs.is_empty() && !query.force.unwrap_or(false) {
        return Err(ApiError::ExecutionHasResults);
    }
    let keys = db::evidence::keys_of_executions(&mut *tx, &[execution.id]).await?;
    db::test_executions::delete(&mut *tx, execution.id).await?;
    db::audit::record(
        &mut *tx,
        AuditEntry {
            workspace_id,
            actor_id: user.id,
            action: "test_cycle.case_removed",
            entity_type: "test_cycle",
            entity_id: cycle.id,
            metadata: json!({
                "key": cycle.key,
                "case": execution.case_key,
                "attempts": runs.len(),
                "evidence_files": keys.len(),
            }),
        },
    )
    .await?;
    tx.commit().await?;
    super::evidence::delete_objects(&state, keys).await;
    Ok(StatusCode::NO_CONTENT)
}

/// Move an execution to the case's latest version.
///
/// Attempts already finished keep the version they ran; the next attempt
/// runs the new one. An attempt still in progress switches to the new
/// version and loses its step results, which belonged to the old steps.
#[utoipa::path(
    post,
    path = "/v1/workspaces/{workspace_id}/projects/{project_id}/executions/{execution_id}/refresh",
    tag = tags::TEST_CYCLES,
    security(("session" = [])),
    params(
        ("workspace_id" = Uuid, Path, description = "Workspace id"),
        ("project_id" = Uuid, Path, description = "Project id"),
        ("execution_id" = Uuid, Path, description = "Execution id"),
    ),
    responses(
        (status = 200, description = "The execution, pinned to the latest version", body = TestExecution),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "Caller may not plan cycles", body = ErrorBody),
        (status = 404, description = "Workspace, project or execution not found", body = ErrorBody),
        (status = 409, description = "The project or the cycle is archived", body = ErrorBody),
    )
)]
pub async fn refresh(
    State(state): State<AppState>,
    user: CurrentUser,
    Path((workspace_id, project_id, execution_id)): Path<(Uuid, Uuid, Uuid)>,
) -> ApiResult<Json<TestExecution>> {
    let (project, cycle, _) = execution_for(
        &state,
        &user,
        workspace_id,
        project_id,
        execution_id,
        Permission::ManageCycles,
    )
    .await?;
    let mut tx = locked(&state, &project, execution_id).await?;
    let execution = db::test_executions::find(&mut *tx, project.id, execution_id)
        .await?
        .ok_or(ApiError::NotFound("execution"))?;
    let latest = execution.latest_case_version;
    if execution.case_version != latest {
        db::test_executions::set_case_version(&mut *tx, execution.id, latest).await?;
        let mut cleared = false;
        if let Some(run) = db::test_executions::latest_run(&mut *tx, execution.id).await?
            && !run.status.is_final()
            && run.case_version != latest
        {
            db::test_executions::repin_run(&mut tx, run.id, latest).await?;
            cleared = true;
        }
        db::audit::record(
            &mut *tx,
            AuditEntry {
                workspace_id,
                actor_id: user.id,
                action: "test_execution.refreshed",
                entity_type: "test_execution",
                entity_id: execution.id,
                metadata: json!({
                    "cycle": cycle.key,
                    "case": execution.case_key,
                    "from_version": execution.case_version,
                    "to_version": latest,
                    "step_results_cleared": cleared,
                }),
            },
        )
        .await?;
    }
    finish(tx, project.id, execution_id).await
}

/// Start another attempt ("run again"). The latest attempt must have a
/// final result; it stays in the history. The new attempt runs the pinned
/// case version.
#[utoipa::path(
    post,
    path = "/v1/workspaces/{workspace_id}/projects/{project_id}/executions/{execution_id}/runs",
    tag = tags::TEST_CYCLES,
    security(("session" = [])),
    params(
        ("workspace_id" = Uuid, Path, description = "Workspace id"),
        ("project_id" = Uuid, Path, description = "Project id"),
        ("execution_id" = Uuid, Path, description = "Execution id"),
    ),
    responses(
        (status = 201, description = "The execution with its new attempt", body = TestExecution),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "Caller may not execute tests", body = ErrorBody),
        (status = 404, description = "Workspace, project or execution not found", body = ErrorBody),
        (status = 409, description = "The current attempt has no final result yet, or the cycle is archived", body = ErrorBody),
    )
)]
pub async fn rerun(
    State(state): State<AppState>,
    user: CurrentUser,
    Path((workspace_id, project_id, execution_id)): Path<(Uuid, Uuid, Uuid)>,
) -> ApiResult<(StatusCode, Json<TestExecution>)> {
    let (project, cycle, _) = execution_for(
        &state,
        &user,
        workspace_id,
        project_id,
        execution_id,
        Permission::ExecuteTests,
    )
    .await?;
    let mut tx = locked(&state, &project, execution_id).await?;
    let execution = db::test_executions::find(&mut *tx, project.id, execution_id)
        .await?
        .ok_or(ApiError::NotFound("execution"))?;
    let latest = db::test_executions::latest_run(&mut *tx, execution.id).await?;
    let attempt = match &latest {
        Some(run) if !run.status.is_final() => {
            return Err(ApiError::Conflict(
                "the current attempt has no result yet; record one before running again".into(),
            ));
        }
        Some(run) => run.attempt + 1,
        None => 1,
    };
    db::test_executions::insert_run(
        &mut *tx,
        execution.id,
        attempt,
        execution.case_version,
        user.id,
        None,
    )
    .await?;
    db::test_executions::sync_summary(&mut *tx, execution.id).await?;
    db::test_cycles::start_if_planned(&mut *tx, cycle.id).await?;
    db::audit::record(
        &mut *tx,
        AuditEntry {
            workspace_id,
            actor_id: user.id,
            action: "test_execution.rerun",
            entity_type: "test_execution",
            entity_id: execution.id,
            metadata: json!({ "cycle": cycle.key, "case": execution.case_key, "attempt": attempt }),
        },
    )
    .await?;
    let Json(detail) = finish(tx, project.id, execution_id).await?;
    Ok((StatusCode::CREATED, Json(detail)))
}

#[derive(Debug, Deserialize, Validate, ToSchema)]
pub struct RecordStepRequest {
    pub status: StepStatus,
    /// What actually happened. Omitted keeps the text already recorded.
    pub actual_result: Option<String>,
}

/// Record the result of one step on the current attempt, starting the first
/// attempt if there is none.
#[utoipa::path(
    put,
    path = "/v1/workspaces/{workspace_id}/projects/{project_id}/executions/{execution_id}/steps/{position}",
    tag = tags::TEST_CYCLES,
    security(("session" = [])),
    params(
        ("workspace_id" = Uuid, Path, description = "Workspace id"),
        ("project_id" = Uuid, Path, description = "Project id"),
        ("execution_id" = Uuid, Path, description = "Execution id"),
        ("position" = i32, Path, description = "Step number, from 1"),
    ),
    request_body = RecordStepRequest,
    responses(
        (status = 200, description = "The execution after the change", body = TestExecution),
        (status = 400, description = "Malformed request body", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "Caller may not execute tests", body = ErrorBody),
        (status = 404, description = "Workspace, project, execution or step not found", body = ErrorBody),
        (status = 409, description = "The project or the cycle is archived", body = ErrorBody),
        (status = 422, description = "Actual result too long", body = ErrorBody),
    )
)]
pub async fn record_step(
    State(state): State<AppState>,
    user: CurrentUser,
    Path((workspace_id, project_id, execution_id, position)): Path<(Uuid, Uuid, Uuid, i32)>,
    ValidatedJson(body): ValidatedJson<RecordStepRequest>,
) -> ApiResult<Json<TestExecution>> {
    let (project, cycle, _) = execution_for(
        &state,
        &user,
        workspace_id,
        project_id,
        execution_id,
        Permission::ExecuteTests,
    )
    .await?;
    if let Some(actual) = &body.actual_result
        && actual.chars().count() > RESULT_TEXT_MAX
    {
        return Err(ApiError::invalid_field(
            "actual_result",
            "must have at most 10000 characters",
        ));
    }
    let mut tx = locked(&state, &project, execution_id).await?;
    let execution = db::test_executions::find(&mut *tx, project.id, execution_id)
        .await?
        .ok_or(ApiError::NotFound("execution"))?;
    let (run, _) = ensure_run(&mut tx, &cycle, &execution, user.id).await?;
    let steps = steps_of_version(&mut tx, execution.case_id, run.case_version).await?;
    if position < 1 || usize::try_from(position).map_or(true, |p| p > steps.len()) {
        return Err(ApiError::NotFound("step"));
    }
    let actual = match body.actual_result {
        Some(text) => text.trim().to_owned(),
        None => db::test_executions::step_results(&mut *tx, run.id)
            .await?
            .into_iter()
            .find(|r| r.position == position)
            .map(|r| r.actual_result)
            .unwrap_or_default(),
    };
    db::test_executions::upsert_step_result(
        &mut *tx,
        run.id,
        position,
        body.status,
        &actual,
        user.id,
    )
    .await?;
    db::audit::record(
        &mut *tx,
        AuditEntry {
            workspace_id,
            actor_id: user.id,
            action: "test_execution.step_recorded",
            entity_type: "test_execution",
            entity_id: execution.id,
            metadata: json!({
                "cycle": cycle.key,
                "case": execution.case_key,
                "attempt": run.attempt,
                "step": position,
                "status": body.status,
            }),
        },
    )
    .await?;
    finish(tx, project.id, execution_id).await
}

/// Changes to the current attempt's result. Omitted fields keep their value.
#[derive(Debug, Deserialize, Validate, ToSchema)]
pub struct RecordResultRequest {
    /// The overall status. `not_run` is not accepted: an attempt that was
    /// started is at least `in_progress`. When it differs from what the
    /// step results suggest, the override is recorded.
    pub status: Option<ExecutionStatus>,
    pub comment: Option<String>,
    /// Time spent, in seconds (0 to 7 days); `null` clears it.
    #[serde(default, deserialize_with = "double_option")]
    #[schema(value_type = Option<i32>)]
    pub duration_seconds: Option<Option<i32>>,
}

/// Set the overall status, comment or duration of the current attempt,
/// starting the first attempt if there is none.
#[utoipa::path(
    patch,
    path = "/v1/workspaces/{workspace_id}/projects/{project_id}/executions/{execution_id}/result",
    tag = tags::TEST_CYCLES,
    security(("session" = [])),
    params(
        ("workspace_id" = Uuid, Path, description = "Workspace id"),
        ("project_id" = Uuid, Path, description = "Project id"),
        ("execution_id" = Uuid, Path, description = "Execution id"),
    ),
    request_body = RecordResultRequest,
    responses(
        (status = 200, description = "The execution after the change", body = TestExecution),
        (status = 400, description = "Malformed request body", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "Caller may not execute tests", body = ErrorBody),
        (status = 404, description = "Workspace, project or execution not found", body = ErrorBody),
        (status = 409, description = "The project or the cycle is archived", body = ErrorBody),
        (status = 422, description = "`not_run`, a comment too long, or a duration out of range", body = ErrorBody),
    )
)]
pub async fn record_result(
    State(state): State<AppState>,
    user: CurrentUser,
    Path((workspace_id, project_id, execution_id)): Path<(Uuid, Uuid, Uuid)>,
    ValidatedJson(body): ValidatedJson<RecordResultRequest>,
) -> ApiResult<Json<TestExecution>> {
    let mut problems = Vec::new();
    if body.status == Some(ExecutionStatus::NotRun) {
        problems.push(FieldError::new(
            "status",
            "must be in_progress, passed, failed, blocked or skipped",
        ));
    }
    if body
        .comment
        .as_ref()
        .is_some_and(|c| c.chars().count() > RESULT_TEXT_MAX)
    {
        problems.push(FieldError::new(
            "comment",
            "must have at most 10000 characters",
        ));
    }
    if let Some(Some(seconds)) = body.duration_seconds
        && !(0..=604_800).contains(&seconds)
    {
        problems.push(FieldError::new(
            "duration_seconds",
            "must be between 0 and 604800 seconds",
        ));
    }
    if !problems.is_empty() {
        return Err(ApiError::Validation(problems));
    }
    let (project, cycle, _) = execution_for(
        &state,
        &user,
        workspace_id,
        project_id,
        execution_id,
        Permission::ExecuteTests,
    )
    .await?;
    let mut tx = locked(&state, &project, execution_id).await?;
    let execution = db::test_executions::find(&mut *tx, project.id, execution_id)
        .await?
        .ok_or(ApiError::NotFound("execution"))?;
    let (run, _) = ensure_run(&mut tx, &cycle, &execution, user.id).await?;
    let steps = steps_of_version(&mut tx, execution.case_id, run.case_version).await?;
    let statuses = step_statuses(&mut tx, run.id, steps.len()).await?;
    let (suggested, overridden) = write_result(
        &mut tx,
        &run,
        ResultChange {
            status: body.status,
            comment: body.comment.map(|c| c.trim().to_owned()),
            duration_seconds: body.duration_seconds,
        },
        &statuses,
        user.id,
    )
    .await?;
    db::test_executions::sync_summary(&mut *tx, execution.id).await?;
    if body.status.is_some_and(ExecutionStatus::is_final) {
        db::test_cycles::start_if_planned(&mut *tx, cycle.id).await?;
    }
    db::audit::record(
        &mut *tx,
        AuditEntry {
            workspace_id,
            actor_id: user.id,
            action: if body.status.is_some() {
                "test_execution.result_recorded"
            } else {
                "test_execution.result_updated"
            },
            entity_type: "test_execution",
            entity_id: execution.id,
            metadata: json!({
                "cycle": cycle.key,
                "case": execution.case_key,
                "attempt": run.attempt,
                "status": body.status,
                "suggested_status": suggested,
                "overridden": body.status.is_some() && overridden,
            }),
        },
    )
    .await?;
    finish(tx, project.id, execution_id).await
}

#[derive(Debug, Deserialize, Validate, ToSchema)]
pub struct SetDefectsRequest {
    /// The whole list, replacing the current one. Same kinds and rules as
    /// test case links: `jira_issue` (`PAY-123`), `url` or `confluence_page`.
    pub defects: Vec<Link>,
}

/// Replace the defects linked to an execution.
#[utoipa::path(
    put,
    path = "/v1/workspaces/{workspace_id}/projects/{project_id}/executions/{execution_id}/defects",
    tag = tags::TEST_CYCLES,
    security(("session" = [])),
    params(
        ("workspace_id" = Uuid, Path, description = "Workspace id"),
        ("project_id" = Uuid, Path, description = "Project id"),
        ("execution_id" = Uuid, Path, description = "Execution id"),
    ),
    request_body = SetDefectsRequest,
    responses(
        (status = 200, description = "The execution after the change", body = TestExecution),
        (status = 400, description = "Malformed request body", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "Caller may not execute tests", body = ErrorBody),
        (status = 404, description = "Workspace, project or execution not found", body = ErrorBody),
        (status = 409, description = "The project or the cycle is archived", body = ErrorBody),
        (status = 422, description = "A malformed or duplicate link", body = ErrorBody),
    )
)]
pub async fn set_defects(
    State(state): State<AppState>,
    user: CurrentUser,
    Path((workspace_id, project_id, execution_id)): Path<(Uuid, Uuid, Uuid)>,
    ValidatedJson(body): ValidatedJson<SetDefectsRequest>,
) -> ApiResult<Json<TestExecution>> {
    let mut defects: Vec<Link> = body
        .defects
        .into_iter()
        .map(|link| Link {
            kind: link.kind,
            reference: if link.kind == LinkKind::JiraIssue {
                link.reference.trim().to_ascii_uppercase()
            } else {
                link.reference.trim().to_owned()
            },
            title: link.title.trim().to_owned(),
        })
        .collect();
    let mut seen = HashSet::new();
    defects.retain(|link| seen.insert((link.kind, link.reference.clone())));
    let mut problems = Vec::new();
    if defects.len() > DEFECTS_MAX {
        problems.push(FieldError::new("defects", "must have at most 20 links"));
    }
    for (index, link) in defects.iter().enumerate() {
        if let Err(message) = check_link_ref(link.kind, &link.reference) {
            problems.push(FieldError::new(format!("defects[{index}].ref"), message));
        }
        if link.title.chars().count() > 200 {
            problems.push(FieldError::new(
                format!("defects[{index}].title"),
                "must have at most 200 characters",
            ));
        }
    }
    if !problems.is_empty() {
        return Err(ApiError::Validation(problems));
    }

    let (project, cycle, execution) = execution_for(
        &state,
        &user,
        workspace_id,
        project_id,
        execution_id,
        Permission::ExecuteTests,
    )
    .await?;
    let mut tx = locked(&state, &project, execution_id).await?;
    let current = db::test_executions::defects(&mut *tx, execution.id).await?;
    if current != defects {
        db::test_executions::replace_defects(&mut tx, execution.id, &defects).await?;
        db::audit::record(
            &mut *tx,
            AuditEntry {
                workspace_id,
                actor_id: user.id,
                action: "test_execution.defects_changed",
                entity_type: "test_execution",
                entity_id: execution.id,
                metadata: json!({
                    "cycle": cycle.key,
                    "case": execution.case_key,
                    "defects": defects.iter().map(|d| d.reference.clone()).collect::<Vec<_>>(),
                }),
            },
        )
        .await?;
    }
    finish(tx, project.id, execution_id).await
}

/// The bug report and its Markdown rendering.
#[derive(Debug, Serialize, ToSchema)]
pub struct BugReportResponse {
    pub report: BugReport,
    pub markdown: String,
}

/// A bug report built from the execution's current attempt: title,
/// environment, steps with expected and actual results, notes, evidence and
/// links. What "Create Jira bug" will send once Jira is connected.
#[utoipa::path(
    get,
    path = "/v1/workspaces/{workspace_id}/projects/{project_id}/executions/{execution_id}/bug-report",
    tag = tags::TEST_CYCLES,
    security(("session" = [])),
    params(
        ("workspace_id" = Uuid, Path, description = "Workspace id"),
        ("project_id" = Uuid, Path, description = "Project id"),
        ("execution_id" = Uuid, Path, description = "Execution id"),
    ),
    responses(
        (status = 200, description = "The report as structured data and Markdown", body = BugReportResponse),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 404, description = "Workspace, project or execution not found", body = ErrorBody),
    )
)]
pub async fn bug_report(
    State(state): State<AppState>,
    user: CurrentUser,
    Path((workspace_id, project_id, execution_id)): Path<(Uuid, Uuid, Uuid)>,
) -> ApiResult<Json<BugReportResponse>> {
    let project = project_for(&state, &user, workspace_id, project_id, Permission::Read).await?;
    let mut conn = state.db.acquire().await?;
    let detail = load_detail(&mut conn, project.id, execution_id).await?;
    let report = build_bug_report(&detail);
    let markdown = report.to_markdown();
    Ok(Json(BugReportResponse { report, markdown }))
}

/// The bug report of an execution's latest attempt, as `bug_report` returns
/// it and the Jira integration files it.
pub(crate) fn build_bug_report(detail: &TestExecution) -> BugReport {
    let results: Vec<Option<(StepStatus, &str)>> = match &detail.run {
        Some(run) => run
            .step_results
            .iter()
            .map(|r| {
                (r.status != StepStatus::NotRun || !r.actual_result.is_empty())
                    .then_some((r.status, r.actual_result.as_str()))
            })
            .collect(),
        None => Vec::new(),
    };
    let steps = detail
        .case
        .steps
        .iter()
        .enumerate()
        .map(|(index, step)| (step, results.get(index).copied().flatten()))
        .collect();
    let executed_at = detail
        .run
        .as_ref()
        .and_then(|run| run.executed_at)
        .and_then(|at| at.format(&Rfc3339).ok());
    let attempt = detail.run.as_ref().map(|run| run.attempt);
    let evidence = detail
        .evidence
        .iter()
        .filter(|file| attempt.is_none_or(|attempt| file.attempt == attempt))
        .map(|file| bug_report::BugReportEvidence {
            filename: file.filename.clone(),
            content_type: file.content_type.clone(),
            size_bytes: file.size_bytes,
            url: file.url.clone(),
            step: file.step_position,
        })
        .collect();
    let mut links = vec![BugReportLink {
        title: format!(
            "Execution of {} in {}",
            detail.summary.case_key, detail.cycle.key
        ),
        url: format!(
            "/tests/cycles/{}/executions/{}",
            detail.cycle.key, detail.summary.id
        ),
    }];
    links.extend(
        detail
            .summary
            .defects
            .iter()
            .filter(|d| d.kind != LinkKind::JiraIssue)
            .map(|d| BugReportLink {
                title: if d.title.is_empty() {
                    d.reference.clone()
                } else {
                    d.title.clone()
                },
                url: d.reference.clone(),
            }),
    );
    bug_report::build(&BugReportInput {
        case_key: &detail.summary.case_key,
        case_title: &detail.case.title,
        case_version: detail.case.version,
        preconditions: &detail.case.preconditions,
        cycle_key: Some(&detail.cycle.key),
        cycle_name: Some(&detail.cycle.name),
        environment: &detail.cycle.environment,
        build: &detail.cycle.build,
        status: detail.summary.status,
        executed_by: detail
            .run
            .as_ref()
            .and_then(|run| run.executed_by.as_ref())
            .map(|user| user.name.as_str()),
        executed_at: executed_at.as_deref(),
        steps,
        comment: detail.run.as_ref().map_or("", |run| run.comment.as_str()),
        links,
        evidence,
    })
}
