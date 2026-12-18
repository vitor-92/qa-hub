//! AI agent runs and their progress events.

use serde_json::Value;
use sqlx::{PgConnection, PgExecutor};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::domain::agent_run::{AgentRunStatus, AgentTask};

/// A run with everything the detail view shows.
#[derive(Debug, Clone)]
pub struct RunRow {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub project_id: Option<Uuid>,
    pub task: AgentTask,
    pub provider: String,
    pub status: AgentRunStatus,
    pub label: String,
    pub repository_url: Option<String>,
    pub input: Value,
    pub output: Option<Value>,
    pub static_analysis: Option<Value>,
    pub error_code: Option<String>,
    pub error_message: Option<String>,
    pub model: Option<String>,
    pub input_tokens: Option<i64>,
    pub output_tokens: Option<i64>,
    pub cost_usd: Option<f64>,
    pub turns: Option<i32>,
    pub duration_ms: Option<i64>,
    pub remote_run_id: Option<String>,
    pub created_by: Option<Uuid>,
    pub created_by_name: Option<String>,
    pub created_at: OffsetDateTime,
    pub started_at: Option<OffsetDateTime>,
    pub finished_at: Option<OffsetDateTime>,
}

/// A row of the run list: no input or output bodies.
#[derive(Debug, Clone)]
pub struct RunSummaryRow {
    pub id: Uuid,
    pub project_id: Option<Uuid>,
    pub task: AgentTask,
    pub provider: String,
    pub status: AgentRunStatus,
    pub label: String,
    pub repository_url: Option<String>,
    /// `reliabilityScore` of an audit's output.
    pub reliability_score: Option<i32>,
    pub error_code: Option<String>,
    pub error_message: Option<String>,
    pub created_by: Option<Uuid>,
    pub created_by_name: Option<String>,
    pub created_at: OffsetDateTime,
    pub finished_at: Option<OffsetDateTime>,
}

/// A run to create, in status `queued`.
#[derive(Debug)]
pub struct NewRun<'a> {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub project_id: Option<Uuid>,
    pub task: AgentTask,
    pub provider: &'a str,
    pub label: &'a str,
    pub repository_url: Option<&'a str>,
    pub input: &'a Value,
    pub created_by: Uuid,
}

/// Which runs to list. `None` does not filter.
#[derive(Debug, Default, Clone)]
pub struct RunFilter {
    pub tasks: Vec<String>,
    pub statuses: Vec<String>,
    pub project_id: Option<Uuid>,
    pub repository_url: Option<String>,
}

/// How a run ended.
#[derive(Debug, Default)]
pub struct RunResult {
    pub output: Option<Value>,
    pub static_analysis: Option<Value>,
    pub error_code: Option<String>,
    pub error_message: Option<String>,
    pub model: Option<String>,
    pub input_tokens: Option<i64>,
    pub output_tokens: Option<i64>,
    pub cost_usd: Option<f64>,
    pub turns: Option<i32>,
    pub duration_ms: Option<i64>,
}

#[derive(Debug, Clone)]
pub struct EventRow {
    pub seq: i32,
    pub event_type: String,
    pub payload: Value,
    pub at: OffsetDateTime,
}

/// Serializes run creation per workspace until the transaction ends, so two
/// concurrent requests cannot both slip under the concurrency limit.
pub async fn lock_workspace(conn: &mut PgConnection, workspace_id: Uuid) -> sqlx::Result<()> {
    sqlx::query!(
        "select pg_advisory_xact_lock(hashtextextended('agent_runs:' || $1::text, 0))",
        workspace_id.to_string(),
    )
    .execute(&mut *conn)
    .await?;
    Ok(())
}

/// Runs of the workspace that are queued or running.
pub async fn count_active(db: impl PgExecutor<'_>, workspace_id: Uuid) -> sqlx::Result<i64> {
    sqlx::query_scalar!(
        r#"
        select count(*) as "count!"
        from agent_runs
        where workspace_id = $1 and status in ('queued', 'running')
        "#,
        workspace_id,
    )
    .fetch_one(db)
    .await
}

pub async fn insert(db: impl PgExecutor<'_>, run: NewRun<'_>) -> sqlx::Result<()> {
    sqlx::query!(
        r#"
        insert into agent_runs (id, workspace_id, project_id, task, provider, label, repository_url, input, created_by)
        values ($1, $2, $3, $4, $5, $6, $7, $8, $9)
        "#,
        run.id,
        run.workspace_id,
        run.project_id,
        run.task as AgentTask,
        run.provider,
        run.label,
        run.repository_url,
        run.input,
        run.created_by,
    )
    .execute(db)
    .await?;
    Ok(())
}

/// The agents service accepted the run. `provider` is the one it will use.
pub async fn mark_running(
    db: impl PgExecutor<'_>,
    id: Uuid,
    remote_run_id: &str,
    provider: &str,
) -> sqlx::Result<()> {
    sqlx::query!(
        r#"
        update agent_runs
        set status = 'running', remote_run_id = $2, provider = $3, started_at = now()
        where id = $1 and status = 'queued'
        "#,
        id,
        remote_run_id,
        provider,
    )
    .execute(db)
    .await?;
    Ok(())
}

/// Records the final state of an active run. A run that already ended keeps
/// its first final state, so a late result cannot overwrite a cancellation.
/// Returns whether the run was still active.
pub async fn finish(
    db: impl PgExecutor<'_>,
    id: Uuid,
    status: AgentRunStatus,
    result: RunResult,
) -> sqlx::Result<bool> {
    let updated = sqlx::query!(
        r#"
        update agent_runs
        set status = $2, output = $3, static_analysis = $4, error_code = $5, error_message = $6,
            model = $7, input_tokens = $8, output_tokens = $9, cost_usd = $10, turns = $11,
            duration_ms = $12, finished_at = now()
        where id = $1 and status in ('queued', 'running')
        "#,
        id,
        status as AgentRunStatus,
        result.output,
        result.static_analysis,
        result.error_code,
        result.error_message,
        result.model,
        result.input_tokens,
        result.output_tokens,
        result.cost_usd,
        result.turns,
        result.duration_ms,
    )
    .execute(db)
    .await?;
    Ok(updated.rows_affected() == 1)
}

pub async fn find(
    db: impl PgExecutor<'_>,
    workspace_id: Uuid,
    id: Uuid,
) -> sqlx::Result<Option<RunRow>> {
    sqlx::query_as!(
        RunRow,
        r#"
        select r.id, r.workspace_id, r.project_id, r.task as "task: AgentTask", r.provider,
               r.status as "status: AgentRunStatus", r.label, r.repository_url, r.input, r.output,
               r.static_analysis, r.error_code, r.error_message, r.model, r.input_tokens,
               r.output_tokens, r.cost_usd, r.turns, r.duration_ms, r.remote_run_id, r.created_by,
               u.name as "created_by_name?", r.created_at, r.started_at, r.finished_at
        from agent_runs r
        left join users u on u.id = r.created_by
        where r.workspace_id = $1 and r.id = $2
        "#,
        workspace_id,
        id,
    )
    .fetch_optional(db)
    .await
}

pub async fn status(db: impl PgExecutor<'_>, id: Uuid) -> sqlx::Result<Option<AgentRunStatus>> {
    sqlx::query_scalar!(
        r#"select status as "status: AgentRunStatus" from agent_runs where id = $1"#,
        id,
    )
    .fetch_optional(db)
    .await
}

pub async fn list(
    db: impl PgExecutor<'_>,
    workspace_id: Uuid,
    filter: &RunFilter,
    limit: i64,
    offset: i64,
) -> sqlx::Result<Vec<RunSummaryRow>> {
    sqlx::query_as!(
        RunSummaryRow,
        r#"
        select r.id, r.project_id, r.task as "task: AgentTask", r.provider,
               r.status as "status: AgentRunStatus", r.label, r.repository_url,
               case when r.task = 'audit-repository' and jsonb_typeof(r.output -> 'reliabilityScore') = 'number'
                    then (r.output ->> 'reliabilityScore')::numeric::int end as "reliability_score?",
               r.error_code, r.error_message, r.created_by, u.name as "created_by_name?",
               r.created_at, r.finished_at
        from agent_runs r
        left join users u on u.id = r.created_by
        where r.workspace_id = $1
          and (cardinality($2::text[]) = 0 or r.task::text = any($2))
          and (cardinality($3::text[]) = 0 or r.status::text = any($3))
          and ($4::uuid is null or r.project_id = $4)
          and ($5::text is null or r.repository_url = $5)
        order by r.created_at desc, r.id desc
        limit $6 offset $7
        "#,
        workspace_id,
        &filter.tasks,
        &filter.statuses,
        filter.project_id,
        filter.repository_url,
        limit,
        offset,
    )
    .fetch_all(db)
    .await
}

pub async fn count(
    db: impl PgExecutor<'_>,
    workspace_id: Uuid,
    filter: &RunFilter,
) -> sqlx::Result<i64> {
    sqlx::query_scalar!(
        r#"
        select count(*) as "count!"
        from agent_runs r
        where r.workspace_id = $1
          and (cardinality($2::text[]) = 0 or r.task::text = any($2))
          and (cardinality($3::text[]) = 0 or r.status::text = any($3))
          and ($4::uuid is null or r.project_id = $4)
          and ($5::text is null or r.repository_url = $5)
        "#,
        workspace_id,
        &filter.tasks,
        &filter.statuses,
        filter.project_id,
        filter.repository_url,
    )
    .fetch_one(db)
    .await
}

/// A run left active, for recovery at startup.
#[derive(Debug, Clone)]
pub struct ActiveRun {
    pub id: Uuid,
    pub remote_run_id: Option<String>,
}

/// Every queued or running run, oldest first.
pub async fn active(db: impl PgExecutor<'_>) -> sqlx::Result<Vec<ActiveRun>> {
    sqlx::query_as!(
        ActiveRun,
        r#"
        select id, remote_run_id
        from agent_runs
        where status in ('queued', 'running')
        order by created_at
        "#,
    )
    .fetch_all(db)
    .await
}

/// Removes a run the agents service refused to start.
pub async fn delete(db: impl PgExecutor<'_>, id: Uuid) -> sqlx::Result<()> {
    sqlx::query!("delete from agent_runs where id = $1", id)
        .execute(db)
        .await?;
    Ok(())
}

/// The remote id of a run, if it was handed to the agents service.
pub async fn remote_id(db: impl PgExecutor<'_>, id: Uuid) -> sqlx::Result<Option<String>> {
    Ok(
        sqlx::query_scalar!("select remote_run_id from agent_runs where id = $1", id)
            .fetch_optional(db)
            .await?
            .flatten(),
    )
}

pub async fn insert_event(
    db: impl PgExecutor<'_>,
    run_id: Uuid,
    seq: i32,
    event_type: &str,
    payload: &Value,
    at: Option<OffsetDateTime>,
) -> sqlx::Result<()> {
    sqlx::query!(
        r#"
        insert into agent_run_events (run_id, seq, type, payload, at)
        values ($1, $2, $3, $4, coalesce($5, now()))
        on conflict (run_id, seq) do nothing
        "#,
        run_id,
        seq,
        event_type,
        payload,
        at,
    )
    .execute(db)
    .await?;
    Ok(())
}

/// Events after `after_seq`, in order.
pub async fn events_after(
    db: impl PgExecutor<'_>,
    run_id: Uuid,
    after_seq: i32,
) -> sqlx::Result<Vec<EventRow>> {
    sqlx::query_as!(
        EventRow,
        r#"
        select seq, type as event_type, payload, at
        from agent_run_events
        where run_id = $1 and seq > $2
        order by seq
        "#,
        run_id,
        after_seq,
    )
    .fetch_all(db)
    .await
}

/// The highest `seq` stored for a run, 0 when it has none.
pub async fn last_seq(db: impl PgExecutor<'_>, run_id: Uuid) -> sqlx::Result<i32> {
    sqlx::query_scalar!(
        r#"select coalesce(max(seq), 0) as "seq!" from agent_run_events where run_id = $1"#,
        run_id,
    )
    .fetch_one(db)
    .await
}
