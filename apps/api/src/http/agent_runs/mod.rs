//! AI agent runs: start a task on the agents service, follow it, stream its
//! progress to the browser and save generated cases to the library.
//!
//! Routes live under `/v1/workspaces/{workspace_id}`. Viewing needs
//! `Permission::Read`; starting and cancelling need `Permission::RunAgents`;
//! saving generated cases needs `Permission::WriteTests` on the target
//! project. The run's `input` and `output` are the agents service's task
//! contracts and keep its camelCase field names.

pub mod events;
pub mod runs;
pub mod save_cases;

use serde::Serialize;
use serde_json::Value;
use time::OffsetDateTime;
use utoipa::ToSchema;
use uuid::Uuid;

use super::test_cases::UserRef;
use crate::{
    agents::{AgentsClient, RunContext},
    db::agent_runs::{EventRow, RunRow, RunSummaryRow},
    domain::agent_run::{AgentRunStatus, AgentTask},
    error::{ApiError, ApiResult},
    state::AppState,
};

/// Why a run failed or was refused.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct AgentRunError {
    /// `interrupted`, `agents_unreachable`, `max_turns`, `timeout`,
    /// `invalid_output`, `validation_failed`…
    pub code: String,
    pub message: String,
}

/// What the run spent, as the provider reported it.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct AgentRunUsage {
    pub input_tokens: Option<i64>,
    pub output_tokens: Option<i64>,
    /// The provider's own estimate. `0` for replayed runs.
    pub cost_usd: Option<f64>,
}

fn user_ref(id: Option<Uuid>, name: Option<String>) -> Option<UserRef> {
    Some(UserRef {
        id: id?,
        name: name?,
    })
}

fn run_error(code: Option<String>, message: Option<String>) -> Option<AgentRunError> {
    message.map(|message| AgentRunError {
        code: code.unwrap_or_else(|| "failed".to_owned()),
        message,
    })
}

/// A row of the run list.
#[derive(Debug, Serialize, ToSchema)]
pub struct AgentRunSummary {
    pub id: Uuid,
    pub project_id: Option<Uuid>,
    pub task: AgentTask,
    /// `claude-code`, `codex`, `ollama` or `replay`: the provider that ran it.
    #[schema(example = "claude-code")]
    pub provider: String,
    pub status: AgentRunStatus,
    /// The requirement's title, the document's title or the repository.
    pub label: String,
    /// `https://github.com/owner/repo` in lower case, for repository tasks.
    pub repository_url: Option<String>,
    /// The 0-100 score of a succeeded audit.
    pub reliability_score: Option<i32>,
    pub error: Option<AgentRunError>,
    pub created_by: Option<UserRef>,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339::option")]
    pub finished_at: Option<OffsetDateTime>,
}

impl From<RunSummaryRow> for AgentRunSummary {
    fn from(row: RunSummaryRow) -> Self {
        Self {
            id: row.id,
            project_id: row.project_id,
            task: row.task,
            provider: row.provider,
            status: row.status,
            label: row.label,
            repository_url: row.repository_url,
            reliability_score: row.reliability_score,
            error: run_error(row.error_code, row.error_message),
            created_by: user_ref(row.created_by, row.created_by_name),
            created_at: row.created_at,
            finished_at: row.finished_at,
        }
    }
}

impl From<RunRow> for AgentRunSummary {
    fn from(row: RunRow) -> Self {
        let reliability_score = (row.task == AgentTask::AuditRepository)
            .then(|| row.output.as_ref()?.get("reliabilityScore")?.as_i64())
            .flatten()
            .and_then(|score| i32::try_from(score).ok());
        Self {
            id: row.id,
            project_id: row.project_id,
            task: row.task,
            provider: row.provider,
            status: row.status,
            label: row.label,
            repository_url: row.repository_url,
            reliability_score,
            error: run_error(row.error_code, row.error_message),
            created_by: user_ref(row.created_by, row.created_by_name),
            created_at: row.created_at,
            finished_at: row.finished_at,
        }
    }
}

/// A run with its input and, once it succeeded, its output.
#[derive(Debug, Serialize, ToSchema)]
pub struct AgentRun {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub project_id: Option<Uuid>,
    pub task: AgentTask,
    #[schema(example = "claude-code")]
    pub provider: String,
    pub status: AgentRunStatus,
    pub label: String,
    pub repository_url: Option<String>,
    /// The task input that was sent, as the agents service defines it.
    #[schema(value_type = Object)]
    pub input: Value,
    /// The validated task output: a `TestCaseSet`, `RepoAudit`, `TestPlan` or
    /// `TestDocument` (with `markdown`). Model-written text: render it as
    /// text, never as HTML.
    #[schema(value_type = Option<Object>)]
    pub output: Option<Value>,
    /// Deterministic facts from `qa-analyze` for repository tasks:
    /// `{ status: "ok", facts }`, or `{ status, reason }` when unavailable.
    #[schema(value_type = Option<Object>)]
    pub static_analysis: Option<Value>,
    pub error: Option<AgentRunError>,
    /// Model reported by the provider, e.g. `claude-sonnet-4-5` or `replay`.
    pub model: Option<String>,
    pub usage: Option<AgentRunUsage>,
    pub turns: Option<i32>,
    pub duration_ms: Option<i64>,
    pub created_by: Option<UserRef>,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339::option")]
    pub started_at: Option<OffsetDateTime>,
    #[serde(with = "time::serde::rfc3339::option")]
    pub finished_at: Option<OffsetDateTime>,
}

impl From<RunRow> for AgentRun {
    fn from(row: RunRow) -> Self {
        let usage =
            (row.input_tokens.is_some() || row.output_tokens.is_some() || row.cost_usd.is_some())
                .then_some(AgentRunUsage {
                    input_tokens: row.input_tokens,
                    output_tokens: row.output_tokens,
                    cost_usd: row.cost_usd,
                });
        Self {
            id: row.id,
            workspace_id: row.workspace_id,
            project_id: row.project_id,
            task: row.task,
            provider: row.provider,
            status: row.status,
            label: row.label,
            repository_url: row.repository_url,
            input: row.input,
            output: row.output,
            static_analysis: row.static_analysis,
            error: run_error(row.error_code, row.error_message),
            model: row.model,
            usage,
            turns: row.turns,
            duration_ms: row.duration_ms,
            created_by: user_ref(row.created_by, row.created_by_name),
            created_at: row.created_at,
            started_at: row.started_at,
            finished_at: row.finished_at,
        }
    }
}

/// One progress event, as sent in the `data` of an SSE `progress` event.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct AgentRunEvent {
    /// 1, 2, 3… Also the SSE event id, sent back as `Last-Event-ID`.
    pub seq: i32,
    /// `status`, `text`, `tool`, `subagent` or `denied`.
    #[serde(rename = "type")]
    pub event_type: String,
    /// The event as the agents service sent it: `{ type, message }`,
    /// `{ type, tool, summary }`, `{ type, text }`…
    #[schema(value_type = Object)]
    pub payload: Value,
    #[serde(with = "time::serde::rfc3339")]
    pub at: OffsetDateTime,
}

impl From<EventRow> for AgentRunEvent {
    fn from(row: EventRow) -> Self {
        Self {
            seq: row.seq,
            event_type: row.event_type,
            payload: row.payload,
            at: row.at,
        }
    }
}

/// The agents client, or `503 agents_unavailable` when it is not configured.
fn agents_client(state: &AppState) -> ApiResult<AgentsClient> {
    state.agents.client.clone().ok_or_else(|| {
        ApiError::AgentsUnavailable(
            "AI features are not configured: set AGENTS_TOKEN on the API and start the agents service."
                .to_owned(),
        )
    })
}

fn run_context(state: &AppState, client: AgentsClient) -> RunContext {
    RunContext {
        db: state.db.clone(),
        client,
        hub: state.agents.hub.clone(),
    }
}

async fn load_run(state: &AppState, workspace_id: Uuid, run_id: Uuid) -> ApiResult<RunRow> {
    crate::db::agent_runs::find(&state.db, workspace_id, run_id)
        .await?
        .ok_or(ApiError::NotFound("agent run"))
}
