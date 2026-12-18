//! Read-only queries behind the reports and the dashboard. The arithmetic on
//! their rows (pass rates, flaky scores, coverage) is in
//! [`crate::domain::reports`].

use serde_json::Value;
use sqlx::PgExecutor;
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use crate::domain::{
    execution::ExecutionStatus,
    reports::StatusCounts,
    test_case::{LinkKind, Priority},
};

/// Status counts of a cycle per assignee (`None` for unassigned).
pub async fn cycle_by_assignee(
    db: impl PgExecutor<'_>,
    cycle_id: Uuid,
) -> sqlx::Result<Vec<(Option<Uuid>, Option<String>, StatusCounts)>> {
    let rows = sqlx::query!(
        r#"
        select e.assignee_id, u.name as "name?", e.status as "status: ExecutionStatus",
               count(*) as "count!"
        from test_executions e
        left join users u on u.id = e.assignee_id
        where e.cycle_id = $1
        group by e.assignee_id, u.name, e.status
        order by u.name nulls last
        "#,
        cycle_id,
    )
    .fetch_all(db)
    .await?;
    let mut groups: Vec<(Option<Uuid>, Option<String>, StatusCounts)> = Vec::new();
    for row in rows {
        if let Some(group) = groups.iter_mut().find(|g| g.0 == row.assignee_id) {
            group.2.add(row.status, row.count);
        } else {
            let mut counts = StatusCounts::default();
            counts.add(row.status, row.count);
            groups.push((row.assignee_id, row.name, counts));
        }
    }
    Ok(groups)
}

/// Status counts of a cycle per case priority, most important first.
pub async fn cycle_by_priority(
    db: impl PgExecutor<'_>,
    cycle_id: Uuid,
) -> sqlx::Result<Vec<(Priority, StatusCounts)>> {
    let rows = sqlx::query!(
        r#"
        select c.priority as "priority: Priority", e.status as "status: ExecutionStatus",
               count(*) as "count!"
        from test_executions e
        join test_cases c on c.id = e.case_id
        where e.cycle_id = $1
        group by c.priority, e.status
        order by c.priority
        "#,
        cycle_id,
    )
    .fetch_all(db)
    .await?;
    let mut groups: Vec<(Priority, StatusCounts)> = Vec::new();
    for row in rows {
        if let Some(group) = groups.iter_mut().find(|g| g.0 == row.priority) {
            group.1.add(row.status, row.count);
        } else {
            let mut counts = StatusCounts::default();
            counts.add(row.status, row.count);
            groups.push((row.priority, counts));
        }
    }
    Ok(groups)
}

/// Results recorded per day (UTC) and status, for a cycle or a whole project.
#[derive(Debug, Clone)]
pub struct DailyResults {
    pub day: Date,
    pub counts: StatusCounts,
}

fn group_days(rows: Vec<(Date, ExecutionStatus, i64)>) -> Vec<DailyResults> {
    let mut days: Vec<DailyResults> = Vec::new();
    for (day, status, count) in rows {
        match days.last_mut() {
            Some(last) if last.day == day => last.counts.add(status, count),
            _ => {
                let mut counts = StatusCounts::default();
                counts.add(status, count);
                days.push(DailyResults { day, counts });
            }
        }
    }
    days
}

/// Every attempt with a final result in the cycle, per day it was recorded.
pub async fn cycle_timeline(
    db: impl PgExecutor<'_>,
    cycle_id: Uuid,
) -> sqlx::Result<Vec<DailyResults>> {
    let rows = sqlx::query!(
        r#"
        select (r.executed_at at time zone 'UTC')::date as "day!",
               r.status as "status: ExecutionStatus", count(*) as "count!"
        from test_execution_runs r
        join test_executions e on e.id = r.execution_id
        where e.cycle_id = $1 and r.executed_at is not null
        group by 1, 2
        order by 1
        "#,
        cycle_id,
    )
    .fetch_all(db)
    .await?;
    Ok(group_days(
        rows.into_iter()
            .map(|r| (r.day, r.status, r.count))
            .collect(),
    ))
}

/// Attempts with a final result in the project's cycles, per day, from `since`.
pub async fn project_daily(
    db: impl PgExecutor<'_>,
    project_id: Uuid,
    since: OffsetDateTime,
) -> sqlx::Result<Vec<DailyResults>> {
    let rows = sqlx::query!(
        r#"
        select (r.executed_at at time zone 'UTC')::date as "day!",
               r.status as "status: ExecutionStatus", count(*) as "count!"
        from test_execution_runs r
        join test_executions e on e.id = r.execution_id
        join test_cycles cy on cy.id = e.cycle_id
        where e.project_id = $1 and r.executed_at >= $2 and cy.archived_at is null
        group by 1, 2
        order by 1
        "#,
        project_id,
        since,
    )
    .fetch_all(db)
    .await?;
    Ok(group_days(
        rows.into_iter()
            .map(|r| (r.day, r.status, r.count))
            .collect(),
    ))
}

/// A link on an active case, with that case's latest final result in any cycle.
#[derive(Debug, Clone)]
pub struct CoverageRow {
    pub kind: LinkKind,
    pub reference: String,
    pub title: String,
    pub case_id: Uuid,
    pub case_key: String,
    pub case_title: String,
    pub latest_status: Option<ExecutionStatus>,
    pub latest_at: Option<OffsetDateTime>,
}

pub async fn coverage(db: impl PgExecutor<'_>, project_id: Uuid) -> sqlx::Result<Vec<CoverageRow>> {
    sqlx::query_as!(
        CoverageRow,
        r#"
        select l.kind as "kind: LinkKind", l.ref as reference, l.title,
               c.id as case_id, c.key as case_key, c.title as case_title,
               latest.status as "latest_status?: ExecutionStatus",
               latest.executed_at as "latest_at?"
        from test_case_links l
        join test_cases c on c.id = l.case_id
        left join lateral (
            select r.status, r.executed_at
            from test_execution_runs r
            join test_executions e on e.id = r.execution_id
            where e.case_id = c.id and r.executed_at is not null
            order by r.executed_at desc, r.attempt desc
            limit 1
        ) latest on true
        where c.project_id = $1 and c.archived_at is null
        order by l.kind, l.ref, c.number
        "#,
        project_id,
    )
    .fetch_all(db)
    .await
}

/// One passed or failed attempt, for the flaky-test report.
#[derive(Debug, Clone)]
pub struct AttemptRow {
    pub case_id: Uuid,
    pub case_key: String,
    pub case_title: String,
    pub project_key: String,
    pub cycle_key: String,
    pub status: ExecutionStatus,
    pub executed_at: OffsetDateTime,
}

/// Passed and failed attempts of active cases, per case, oldest first. For a
/// project, or for every active project of a workspace.
pub async fn verdict_attempts(
    db: impl PgExecutor<'_>,
    workspace_id: Uuid,
    project_id: Option<Uuid>,
) -> sqlx::Result<Vec<AttemptRow>> {
    sqlx::query_as!(
        AttemptRow,
        r#"
        select c.id as case_id, c.key as case_key, c.title as case_title,
               p.key as project_key, cy.key as cycle_key,
               r.status as "status: ExecutionStatus", r.executed_at as "executed_at!"
        from test_execution_runs r
        join test_executions e on e.id = r.execution_id
        join test_cases c on c.id = e.case_id
        join test_cycles cy on cy.id = e.cycle_id
        join projects p on p.id = e.project_id
        where p.workspace_id = $1
          and ($2::uuid is null or p.id = $2)
          -- Workspace-wide (the dashboard) leaves archived projects out; a
          -- project asked for by id is reported even when archived.
          and ($2::uuid is not null or p.archived_at is null)
          and c.archived_at is null
          and r.executed_at is not null
          and r.status in ('passed', 'failed')
        order by c.id, r.executed_at, r.attempt
        "#,
        workspace_id,
        project_id,
    )
    .fetch_all(db)
    .await
}

/// Cycles that are neither done nor archived, in active projects.
pub async fn active_cycle_count(db: impl PgExecutor<'_>, workspace_id: Uuid) -> sqlx::Result<i64> {
    sqlx::query_scalar!(
        r#"
        select count(*) as "count!"
        from test_cycles cy
        join projects p on p.id = cy.project_id
        where p.workspace_id = $1 and p.archived_at is null
          and cy.archived_at is null and cy.status <> 'done'
        "#,
        workspace_id,
    )
    .fetch_one(db)
    .await
}

/// The most recently created cycle with at least one execution, in an
/// active project: what "pass rate of the latest cycle" refers to.
pub async fn latest_cycle(
    db: impl PgExecutor<'_>,
    workspace_id: Uuid,
) -> sqlx::Result<Option<(Uuid, String, String)>> {
    let row = sqlx::query!(
        r#"
        select cy.id, cy.key, cy.name
        from test_cycles cy
        join projects p on p.id = cy.project_id
        where p.workspace_id = $1 and p.archived_at is null and cy.archived_at is null
          and exists (select 1 from test_executions e where e.cycle_id = cy.id)
        order by cy.created_at desc
        limit 1
        "#,
        workspace_id,
    )
    .fetch_optional(db)
    .await?;
    Ok(row.map(|row| (row.id, row.key, row.name)))
}

#[derive(Debug, Clone)]
pub struct ActivityRow {
    pub id: Uuid,
    pub action: String,
    pub entity_type: String,
    pub entity_id: Uuid,
    pub metadata: Value,
    pub actor_name: Option<String>,
    pub created_at: OffsetDateTime,
}

/// The latest audit entries of a workspace, leaving out `quiet` actions.
pub async fn recent_activity(
    db: impl PgExecutor<'_>,
    workspace_id: Uuid,
    quiet: &[String],
    limit: i64,
) -> sqlx::Result<Vec<ActivityRow>> {
    sqlx::query_as!(
        ActivityRow,
        r#"
        select a.id, a.action, a.entity_type, a.entity_id, a.metadata,
               u.name as "actor_name?", a.created_at
        from audit_log a
        left join users u on u.id = a.actor_id
        where a.workspace_id = $1 and a.action <> all($2)
        order by a.created_at desc, a.id desc
        limit $3
        "#,
        workspace_id,
        quiet,
        limit,
    )
    .fetch_all(db)
    .await
}
