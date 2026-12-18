use axum::{
    Json,
    extract::{Path, Query, State, rejection::QueryRejection},
    http::StatusCode,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;
use validator::Validate;

use super::{AgentRun, AgentRunSummary, agents_client, load_run, run_context};
use crate::{
    agents::{AgentsError, client::CancelOutcome, follow},
    auth::CurrentUser,
    db::{
        self,
        agent_runs::{NewRun, RunFilter, RunResult},
        audit::AuditEntry,
    },
    domain::{
        Permission,
        agent_run::{
            AgentRunStatus, AgentTask, DEFAULT_PROVIDER, LABEL_MAX, PROVIDERS,
            canonical_repository_url, prepare_input,
        },
    },
    error::{ApiError, ApiResult, ErrorBody, FieldError},
    http::{tags, validation::ValidatedJson},
    state::AppState,
};

pub const PER_PAGE_DEFAULT: i64 = 20;
pub const PER_PAGE_MAX: i64 = 100;

/// A provider the agents service can run tasks on.
#[derive(Debug, Serialize, ToSchema)]
pub struct AgentProvider {
    #[schema(example = "claude-code")]
    pub id: String,
    #[schema(example = "Claude Code (Agent SDK)")]
    pub label: String,
    /// Whether it can run now (signed in, model pulled…).
    pub available: bool,
    /// Version detected, or why it is unavailable.
    pub detail: String,
    /// Can run repository tasks.
    pub repository_access: bool,
    pub subagents: bool,
}

/// The providers of the agents service and whether each can run now.
#[utoipa::path(
    get,
    path = "/v1/workspaces/{workspace_id}/agents/providers",
    operation_id = "list_agent_providers",
    tag = tags::AGENTS,
    security(("session" = [])),
    params(("workspace_id" = Uuid, Path, description = "Workspace id")),
    responses(
        (status = 200, description = "Providers; in demo mode only `replay`", body = [AgentProvider]),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 404, description = "Workspace not found", body = ErrorBody),
        (status = 503, description = "The agents service is not configured or not reachable (`agents_unavailable`)", body = ErrorBody),
    )
)]
pub async fn providers(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(workspace_id): Path<Uuid>,
) -> ApiResult<Json<Vec<AgentProvider>>> {
    user.authorize(&state, workspace_id, Permission::Read)
        .await?;
    let client = agents_client(&state)?;
    let providers = client.providers().await.map_err(unavailable)?;
    Ok(Json(
        providers
            .into_iter()
            .map(|provider| AgentProvider {
                id: provider.id,
                label: provider.label,
                available: provider.status.available,
                detail: provider.status.detail,
                repository_access: provider.capabilities.repository_access,
                subagents: provider.capabilities.subagents,
            })
            .collect(),
    ))
}

fn unavailable(error: AgentsError) -> ApiError {
    tracing::warn!(%error, "agents service call failed");
    ApiError::AgentsUnavailable(
        "The agents service could not be reached. Start it with `pnpm --filter @qa-hub/agents dev`."
            .to_owned(),
    )
}

/// Start an AI task. `input` follows the task's input schema
/// (`GenerateTestCasesInput`, `DesignTestsFromRepositoryInput`,
/// `AuditRepositoryInput`, `PlanTestGapsInput`, `WriteTestDocumentationInput`).
#[derive(Debug, Deserialize, Validate, ToSchema)]
pub struct StartAgentRunRequest {
    #[schema(value_type = AgentTask)]
    pub task: String,
    /// `claude-code` (default), `codex`, `ollama` or `replay`.
    #[serde(default)]
    pub provider: Option<String>,
    /// A project of the workspace the run is about. Optional.
    #[serde(default)]
    pub project_id: Option<Uuid>,
    /// A name for the run list; derived from the input when omitted.
    #[serde(default)]
    pub label: Option<String>,
    #[schema(value_type = Object)]
    pub input: Value,
}

/// Start an agent run. The run is created, handed to the agents service and
/// followed in the background; watch it on `/events`.
#[utoipa::path(
    post,
    path = "/v1/workspaces/{workspace_id}/agent-runs",
    operation_id = "start_agent_run",
    tag = tags::AGENTS,
    security(("session" = [])),
    params(("workspace_id" = Uuid, Path, description = "Workspace id")),
    request_body = StartAgentRunRequest,
    responses(
        (status = 201, description = "Run started", body = AgentRun),
        (status = 400, description = "Malformed request body", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "Caller may not run agents", body = ErrorBody),
        (status = 404, description = "Workspace not found", body = ErrorBody),
        (status = 422, description = "Unknown task or provider, or input that does not fit the task; repository tasks accept only GitHub URLs", body = ErrorBody),
        (status = 429, description = "The workspace has as many runs in progress as allowed (`too_many_runs`)", body = ErrorBody),
        (status = 503, description = "The agents service is not configured or not reachable (`agents_unavailable`)", body = ErrorBody),
    )
)]
pub async fn start(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(workspace_id): Path<Uuid>,
    ValidatedJson(body): ValidatedJson<StartAgentRunRequest>,
) -> ApiResult<(StatusCode, Json<AgentRun>)> {
    user.authorize(&state, workspace_id, Permission::RunAgents)
        .await?;
    let client = agents_client(&state)?;

    let mut fields = Vec::new();
    let task = AgentTask::parse(body.task.trim());
    if task.is_none() {
        fields.push(FieldError::new(
            "task",
            format!(
                "must be one of {}",
                AgentTask::ALL.map(AgentTask::as_str).join(", ")
            ),
        ));
    }
    let provider = body
        .provider
        .as_deref()
        .map(str::trim)
        .filter(|provider| !provider.is_empty())
        .unwrap_or(DEFAULT_PROVIDER)
        .to_owned();
    if !PROVIDERS.contains(&provider.as_str()) {
        fields.push(FieldError::new(
            "provider",
            format!("must be one of {}", PROVIDERS.join(", ")),
        ));
    }
    let label = body
        .label
        .as_deref()
        .map(str::trim)
        .filter(|label| !label.is_empty())
        .map(ToOwned::to_owned);
    if label
        .as_ref()
        .is_some_and(|label| label.chars().count() > LABEL_MAX)
    {
        fields.push(FieldError::new(
            "label",
            format!("must have at most {LABEL_MAX} characters"),
        ));
    }
    if let Some(project_id) = body.project_id
        && db::projects::find(&state.db, workspace_id, project_id)
            .await?
            .is_none()
    {
        fields.push(FieldError::new(
            "project_id",
            "is not a project of this workspace",
        ));
    }
    let Some(task) = task else {
        return Err(ApiError::Validation(fields));
    };
    let prepared = match prepare_input(task, body.input) {
        Ok(prepared) => Some(prepared),
        Err(problems) => {
            fields.extend(
                problems
                    .into_iter()
                    .map(|problem| FieldError::new(problem.field, problem.message)),
            );
            None
        }
    };
    let Some(prepared) = prepared.filter(|_| fields.is_empty()) else {
        return Err(ApiError::Validation(fields));
    };
    let label = label.unwrap_or_else(|| {
        if prepared.default_label.is_empty() {
            task.as_str().to_owned()
        } else {
            prepared.default_label.clone()
        }
    });

    // One transaction from the limit check to the audit entry: the limit is
    // checked under a per-workspace lock, so concurrent starts cannot both
    // slip under it, and a run the agents service refuses leaves no row. The
    // lock is held for the start call, which answers at once (202).
    let run_id = Uuid::now_v7();
    let mut tx = state.db.begin().await?;
    db::agent_runs::lock_workspace(&mut tx, workspace_id).await?;
    let active = db::agent_runs::count_active(&mut *tx, workspace_id).await?;
    if active >= state.agents.max_active_runs {
        return Err(ApiError::TooManyRuns(format!(
            "This workspace already has {active} AI runs in progress, the most allowed. Wait for one to finish or cancel it."
        )));
    }
    db::agent_runs::insert(
        &mut *tx,
        NewRun {
            id: run_id,
            workspace_id,
            project_id: body.project_id,
            task,
            provider: &provider,
            label: &label,
            repository_url: prepared.repository_url.as_deref(),
            input: &prepared.input,
            created_by: user.id,
        },
    )
    .await?;

    let remote = match client
        .start(task.as_str(), &provider, &prepared.input)
        .await
    {
        Ok(remote) => remote,
        Err(error) => {
            // The run never started: dropping the transaction discards it.
            return Err(match error {
                AgentsError::Rejected {
                    status, message, ..
                } if status.is_client_error() => {
                    ApiError::Validation(vec![FieldError::new("input", message)])
                }
                other => unavailable(other),
            });
        }
    };

    db::agent_runs::mark_running(&mut *tx, run_id, &remote.id, &remote.provider).await?;
    db::audit::record(
        &mut *tx,
        AuditEntry {
            workspace_id,
            actor_id: user.id,
            action: "agent_run.started",
            entity_type: "agent_run",
            entity_id: run_id,
            metadata: json!({ "task": task, "provider": remote.provider, "project_id": body.project_id }),
        },
    )
    .await?;
    if let Err(error) = tx.commit().await {
        // Nothing records the run, so nothing should run it.
        let _ = client.cancel(&remote.id).await;
        return Err(error.into());
    }

    follow::spawn(run_context(&state, client), run_id, remote.id);
    let run = load_run(&state, workspace_id, run_id).await?;
    Ok((StatusCode::CREATED, Json(run.into())))
}

/// Filters and page of the run list. List values are comma-separated.
#[derive(Debug, Default, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct AgentRunQuery {
    /// Tasks, e.g. `audit-repository`.
    pub task: Option<String>,
    /// Statuses, e.g. `queued,running`.
    pub status: Option<String>,
    pub project_id: Option<Uuid>,
    /// Only runs on this GitHub repository (any case, with or without `.git`).
    pub repository: Option<String>,
    /// From 1. Default 1.
    pub page: Option<i64>,
    /// 1 to 100. Default 20.
    pub per_page: Option<i64>,
}

/// One page of runs, newest first.
#[derive(Debug, Serialize, ToSchema)]
pub struct AgentRunPage {
    pub items: Vec<AgentRunSummary>,
    pub total: i64,
    pub page: i64,
    pub per_page: i64,
}

fn list_values(field: &str, raw: Option<&str>, known: &[&str]) -> ApiResult<Vec<String>> {
    raw.unwrap_or_default()
        .split(',')
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(|value| {
            if known.contains(&value) {
                Ok(value.to_owned())
            } else {
                Err(ApiError::invalid_field(
                    field,
                    format!("{value:?} is not a known value"),
                ))
            }
        })
        .collect()
}

/// List the agent runs of a workspace, newest first.
#[utoipa::path(
    get,
    path = "/v1/workspaces/{workspace_id}/agent-runs",
    operation_id = "list_agent_runs",
    tag = tags::AGENTS,
    security(("session" = [])),
    params(("workspace_id" = Uuid, Path, description = "Workspace id"), AgentRunQuery),
    responses(
        (status = 200, description = "A page of runs, without input or output", body = AgentRunPage),
        (status = 400, description = "Malformed query string", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 404, description = "Workspace not found", body = ErrorBody),
        (status = 422, description = "Unknown filter value", body = ErrorBody),
    )
)]
pub async fn list(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(workspace_id): Path<Uuid>,
    query: Result<Query<AgentRunQuery>, QueryRejection>,
) -> ApiResult<Json<AgentRunPage>> {
    let Query(query) = query.map_err(|rejection| ApiError::BadRequest(rejection.body_text()))?;
    user.authorize(&state, workspace_id, Permission::Read)
        .await?;

    let per_page = query.per_page.unwrap_or(PER_PAGE_DEFAULT);
    if !(1..=PER_PAGE_MAX).contains(&per_page) {
        return Err(ApiError::invalid_field(
            "per_page",
            "must be between 1 and 100",
        ));
    }
    let page = query.page.unwrap_or(1);
    if page < 1 {
        return Err(ApiError::invalid_field("page", "must be at least 1"));
    }
    let filter = RunFilter {
        tasks: list_values(
            "task",
            query.task.as_deref(),
            &AgentTask::ALL.map(AgentTask::as_str),
        )?,
        statuses: list_values("status", query.status.as_deref(), &AgentRunStatus::NAMES)?,
        project_id: query.project_id,
        repository_url: query
            .repository
            .as_deref()
            .map(str::trim)
            .filter(|url| !url.is_empty())
            .map(canonical_repository_url),
    };

    let total = db::agent_runs::count(&state.db, workspace_id, &filter).await?;
    let items = db::agent_runs::list(
        &state.db,
        workspace_id,
        &filter,
        per_page,
        (page - 1).saturating_mul(per_page),
    )
    .await?
    .into_iter()
    .map(AgentRunSummary::from)
    .collect();
    Ok(Json(AgentRunPage {
        items,
        total,
        page,
        per_page,
    }))
}

/// An agent run with its input and output.
#[utoipa::path(
    get,
    path = "/v1/workspaces/{workspace_id}/agent-runs/{run_id}",
    operation_id = "get_agent_run",
    tag = tags::AGENTS,
    security(("session" = [])),
    params(
        ("workspace_id" = Uuid, Path, description = "Workspace id"),
        ("run_id" = Uuid, Path, description = "Agent run id"),
    ),
    responses(
        (status = 200, description = "The run", body = AgentRun),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 404, description = "Workspace or run not found", body = ErrorBody),
    )
)]
pub async fn get(
    State(state): State<AppState>,
    user: CurrentUser,
    Path((workspace_id, run_id)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<AgentRun>> {
    user.authorize(&state, workspace_id, Permission::Read)
        .await?;
    Ok(Json(load_run(&state, workspace_id, run_id).await?.into()))
}

/// Cancel a queued or running run. The agents service stops it and the run
/// ends as `cancelled`; when the agents service no longer runs it, it is
/// marked cancelled at once.
#[utoipa::path(
    post,
    path = "/v1/workspaces/{workspace_id}/agent-runs/{run_id}/cancel",
    operation_id = "cancel_agent_run",
    tag = tags::AGENTS,
    security(("session" = [])),
    params(
        ("workspace_id" = Uuid, Path, description = "Workspace id"),
        ("run_id" = Uuid, Path, description = "Agent run id"),
    ),
    responses(
        (status = 202, description = "Cancellation requested; the run as it is now", body = AgentRun),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "Caller may not run agents", body = ErrorBody),
        (status = 404, description = "Workspace or run not found", body = ErrorBody),
        (status = 409, description = "The run has already finished", body = ErrorBody),
    )
)]
pub async fn cancel(
    State(state): State<AppState>,
    user: CurrentUser,
    Path((workspace_id, run_id)): Path<(Uuid, Uuid)>,
) -> ApiResult<(StatusCode, Json<AgentRun>)> {
    user.authorize(&state, workspace_id, Permission::RunAgents)
        .await?;
    let run = load_run(&state, workspace_id, run_id).await?;
    if run.status.is_finished() {
        return Err(ApiError::Conflict(
            "the run has already finished".to_owned(),
        ));
    }

    let accepted = match (&state.agents.client, &run.remote_run_id) {
        (Some(client), Some(remote_id)) => {
            matches!(client.cancel(remote_id).await, Ok(CancelOutcome::Accepted))
        }
        _ => false,
    };
    let mut tx = state.db.begin().await?;
    if !accepted {
        // Nothing runs it any more: end it here, unless it finished in the
        // meantime, in which case there is nothing to cancel.
        let ended = db::agent_runs::finish(
            &mut *tx,
            run_id,
            AgentRunStatus::Cancelled,
            RunResult::default(),
        )
        .await?;
        if !ended {
            return Err(ApiError::Conflict(
                "the run has already finished".to_owned(),
            ));
        }
    }
    db::audit::record(
        &mut *tx,
        AuditEntry {
            workspace_id,
            actor_id: user.id,
            action: "agent_run.cancelled",
            entity_type: "agent_run",
            entity_id: run_id,
            metadata: json!({ "task": run.task }),
        },
    )
    .await?;
    tx.commit().await?;
    if !accepted {
        state.agents.hub.finish(run_id);
    }

    let run = load_run(&state, workspace_id, run_id).await?;
    Ok((StatusCode::ACCEPTED, Json(run.into())))
}
