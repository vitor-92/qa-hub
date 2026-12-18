//! Executions of a cycle, their attempts ("runs"), step results and defects.
//!
//! `test_executions.status`, `attempts`, `executed_by` and `executed_at`
//! repeat the latest attempt so lists and counts read one row per execution.
//! Every function that changes an attempt is followed by [`sync_summary`] in
//! the same transaction; nothing else writes those columns.

use std::collections::HashMap;

use sqlx::{PgConnection, PgExecutor};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::domain::{
    execution::{ExecutionStatus, StepStatus},
    test_case::{Link, LinkKind, Priority},
};

#[derive(Debug, Clone)]
pub struct ExecutionRow {
    pub id: Uuid,
    pub cycle_id: Uuid,
    pub case_id: Uuid,
    pub case_key: String,
    pub case_title: String,
    pub case_priority: Priority,
    pub case_folder_id: Option<Uuid>,
    /// The pinned version.
    pub case_version: i32,
    /// The case's current version, to offer a refresh when newer.
    pub latest_case_version: i32,
    pub position: i32,
    pub assignee_id: Option<Uuid>,
    pub assignee_name: Option<String>,
    pub status: ExecutionStatus,
    pub attempts: i32,
    pub executed_by: Option<Uuid>,
    pub executed_by_name: Option<String>,
    pub executed_at: Option<OffsetDateTime>,
}

/// Which executions of a cycle to list. Empty lists do not filter.
#[derive(Debug, Default, Clone)]
pub struct ExecutionFilter {
    pub statuses: Vec<String>,
    /// Only executions assigned to this user.
    pub assignee_id: Option<Uuid>,
    /// Only executions assigned to nobody.
    pub unassigned: bool,
    /// Text matched against the case key and title.
    pub search: Option<String>,
}

fn like_pattern(search: Option<&str>) -> Option<String> {
    search.map(|text| {
        let escaped = text
            .replace('\\', "\\\\")
            .replace('%', "\\%")
            .replace('_', "\\_");
        format!("%{escaped}%")
    })
}

/// Executions of a cycle in their order.
pub async fn list(
    db: impl PgExecutor<'_>,
    cycle_id: Uuid,
    filter: &ExecutionFilter,
) -> sqlx::Result<Vec<ExecutionRow>> {
    sqlx::query_as!(
        ExecutionRow,
        r#"
        select e.id, e.cycle_id, e.case_id, c.key as case_key, c.title as case_title,
               c.priority as "case_priority: Priority", c.folder_id as case_folder_id,
               e.case_version, c.version as latest_case_version, e.position,
               e.assignee_id, a.name as "assignee_name?",
               e.status as "status: ExecutionStatus", e.attempts,
               e.executed_by, x.name as "executed_by_name?", e.executed_at
        from test_executions e
        join test_cases c on c.id = e.case_id
        left join users a on a.id = e.assignee_id
        left join users x on x.id = e.executed_by
        where e.cycle_id = $1
          and (cardinality($2::text[]) = 0 or e.status::text = any($2))
          and ($3::uuid is null or e.assignee_id = $3)
          and (not $4 or e.assignee_id is null)
          and ($5::text is null or c.key ilike $5 or c.title ilike $5)
        order by e.position, c.number
        "#,
        cycle_id,
        &filter.statuses,
        filter.assignee_id,
        filter.unassigned,
        like_pattern(filter.search.as_deref()),
    )
    .fetch_all(db)
    .await
}

/// One execution of the project.
pub async fn find(
    db: impl PgExecutor<'_>,
    project_id: Uuid,
    execution_id: Uuid,
) -> sqlx::Result<Option<ExecutionRow>> {
    sqlx::query_as!(
        ExecutionRow,
        r#"
        select e.id, e.cycle_id, e.case_id, c.key as case_key, c.title as case_title,
               c.priority as "case_priority: Priority", c.folder_id as case_folder_id,
               e.case_version, c.version as latest_case_version, e.position,
               e.assignee_id, a.name as "assignee_name?",
               e.status as "status: ExecutionStatus", e.attempts,
               e.executed_by, x.name as "executed_by_name?", e.executed_at
        from test_executions e
        join test_cases c on c.id = e.case_id
        left join users a on a.id = e.assignee_id
        left join users x on x.id = e.executed_by
        where e.project_id = $1 and e.id = $2
        "#,
        project_id,
        execution_id,
    )
    .fetch_optional(db)
    .await
}

/// Locks the execution for the rest of the transaction. Returns whether it
/// exists in the project.
pub async fn lock(
    db: impl PgExecutor<'_>,
    project_id: Uuid,
    execution_id: Uuid,
) -> sqlx::Result<bool> {
    Ok(sqlx::query_scalar!(
        "select id from test_executions where project_id = $1 and id = $2 for update",
        project_id,
        execution_id,
    )
    .fetch_optional(db)
    .await?
    .is_some())
}

/// Ids of the executions of a cycle in their order: for "next execution".
pub async fn ids_in_order(db: impl PgExecutor<'_>, cycle_id: Uuid) -> sqlx::Result<Vec<Uuid>> {
    sqlx::query_scalar!(
        r#"
        select e.id from test_executions e
        join test_cases c on c.id = e.case_id
        where e.cycle_id = $1
        order by e.position, c.number
        "#,
        cycle_id,
    )
    .fetch_all(db)
    .await
}

/// Adds the cases to the cycle, each pinned to its current version, after
/// the executions already there and in the order given. Cases already in
/// the cycle are skipped. Returns how many were added.
pub async fn add_cases(
    db: impl PgExecutor<'_>,
    project_id: Uuid,
    cycle_id: Uuid,
    case_ids: &[Uuid],
    actor_id: Uuid,
) -> sqlx::Result<u64> {
    if case_ids.is_empty() {
        return Ok(0);
    }
    let ids: Vec<Uuid> = case_ids.iter().map(|_| Uuid::now_v7()).collect();
    let result = sqlx::query!(
        r#"
        insert into test_executions
            (id, project_id, cycle_id, case_id, case_version, position, added_by)
        select u.id, $1, $2, c.id, c.version,
               (coalesce((select max(position) from test_executions where cycle_id = $2), 0)
                + u.ord)::int,
               $5
        from unnest($3::uuid[], $4::uuid[]) with ordinality as u (case_id, id, ord)
        join test_cases c on c.id = u.case_id and c.project_id = $1
        order by u.ord
        on conflict (cycle_id, case_id) do nothing
        "#,
        project_id,
        cycle_id,
        case_ids,
        &ids,
        actor_id,
    )
    .execute(db)
    .await?;
    Ok(result.rows_affected())
}

/// Removes an execution with its attempts, results, defects and evidence
/// rows. The caller deletes the evidence objects from storage.
pub async fn delete(db: impl PgExecutor<'_>, execution_id: Uuid) -> sqlx::Result<()> {
    sqlx::query!("delete from test_executions where id = $1", execution_id)
        .execute(db)
        .await?;
    Ok(())
}

/// Assigns executions of the cycle to `assignee_id` (`None` to unassign).
/// Returns how many changed.
pub async fn set_assignee(
    db: impl PgExecutor<'_>,
    cycle_id: Uuid,
    ids: &[Uuid],
    assignee_id: Option<Uuid>,
) -> sqlx::Result<u64> {
    let result = sqlx::query!(
        r#"
        update test_executions set assignee_id = $3, updated_at = now()
        where cycle_id = $1 and id = any($2) and assignee_id is distinct from $3
        "#,
        cycle_id,
        ids,
        assignee_id,
    )
    .execute(db)
    .await?;
    Ok(result.rows_affected())
}

/// Ids of the given executions that belong to the cycle.
pub async fn ids_in_cycle(
    db: impl PgExecutor<'_>,
    cycle_id: Uuid,
    ids: &[Uuid],
) -> sqlx::Result<Vec<Uuid>> {
    sqlx::query_scalar!(
        "select id from test_executions where cycle_id = $1 and id = any($2) order by id for update",
        cycle_id,
        ids,
    )
    .fetch_all(db)
    .await
}

/// Pins the execution to `version`.
pub async fn set_case_version(
    db: impl PgExecutor<'_>,
    execution_id: Uuid,
    version: i32,
) -> sqlx::Result<()> {
    sqlx::query!(
        "update test_executions set case_version = $2, updated_at = now() where id = $1",
        execution_id,
        version,
    )
    .execute(db)
    .await?;
    Ok(())
}

/// Copies the latest attempt's status, number and executor to the execution.
pub async fn sync_summary(db: impl PgExecutor<'_>, execution_id: Uuid) -> sqlx::Result<()> {
    sqlx::query!(
        r#"
        with latest as (
            select status, attempt, executed_by, executed_at
            from test_execution_runs
            where execution_id = $1
            order by attempt desc
            limit 1
        )
        update test_executions e
        set status = coalesce((select status from latest), 'not_run'),
            attempts = coalesce((select attempt from latest), 0),
            executed_by = (select executed_by from latest),
            executed_at = (select executed_at from latest),
            updated_at = now()
        where e.id = $1
        "#,
        execution_id,
    )
    .execute(db)
    .await?;
    Ok(())
}

#[derive(Debug, Clone)]
pub struct RunRow {
    pub id: Uuid,
    pub execution_id: Uuid,
    pub attempt: i32,
    pub case_version: i32,
    pub status: ExecutionStatus,
    pub suggested_status: Option<ExecutionStatus>,
    pub status_overridden: bool,
    pub comment: String,
    pub duration_seconds: Option<i32>,
    pub started_by: Option<Uuid>,
    pub started_by_name: Option<String>,
    pub started_at: OffsetDateTime,
    pub executed_by: Option<Uuid>,
    pub executed_by_name: Option<String>,
    pub executed_at: Option<OffsetDateTime>,
}

/// Every attempt at an execution, newest first.
pub async fn runs(db: impl PgExecutor<'_>, execution_id: Uuid) -> sqlx::Result<Vec<RunRow>> {
    sqlx::query_as!(
        RunRow,
        r#"
        select r.id, r.execution_id, r.attempt, r.case_version,
               r.status as "status: ExecutionStatus",
               r.suggested_status as "suggested_status: ExecutionStatus",
               r.status_overridden, r.comment, r.duration_seconds,
               r.started_by, s.name as "started_by_name?", r.started_at,
               r.executed_by, x.name as "executed_by_name?", r.executed_at
        from test_execution_runs r
        left join users s on s.id = r.started_by
        left join users x on x.id = r.executed_by
        where r.execution_id = $1
        order by r.attempt desc
        "#,
        execution_id,
    )
    .fetch_all(db)
    .await
}

/// The latest attempt, if there is one.
pub async fn latest_run(
    db: impl PgExecutor<'_>,
    execution_id: Uuid,
) -> sqlx::Result<Option<RunRow>> {
    Ok(runs(db, execution_id).await?.into_iter().next())
}

/// Starts attempt `attempt` on `case_version`, in progress.
pub async fn insert_run(
    db: impl PgExecutor<'_>,
    execution_id: Uuid,
    attempt: i32,
    case_version: i32,
    actor_id: Uuid,
    at: Option<OffsetDateTime>,
) -> sqlx::Result<Uuid> {
    let id = Uuid::now_v7();
    sqlx::query!(
        r#"
        insert into test_execution_runs
            (id, execution_id, attempt, case_version, status, started_by, started_at, updated_at)
        values ($1, $2, $3, $4, 'in_progress', $5, coalesce($6, now()), coalesce($6, now()))
        "#,
        id,
        execution_id,
        attempt,
        case_version,
        actor_id,
        at,
    )
    .execute(db)
    .await?;
    Ok(id)
}

/// The result of an attempt as a person records it.
#[derive(Debug, Clone)]
pub struct RunResult {
    pub status: ExecutionStatus,
    pub suggested_status: Option<ExecutionStatus>,
    pub status_overridden: bool,
    pub comment: String,
    pub duration_seconds: Option<i32>,
    /// Set together when the status is final; cleared otherwise.
    pub executed_by: Option<Uuid>,
    pub executed_at: Option<OffsetDateTime>,
}

pub async fn update_run(
    db: impl PgExecutor<'_>,
    run_id: Uuid,
    result: &RunResult,
) -> sqlx::Result<()> {
    sqlx::query!(
        r#"
        update test_execution_runs
        set status = $2, suggested_status = $3, status_overridden = $4, comment = $5,
            duration_seconds = $6, executed_by = $7, executed_at = $8, updated_at = now()
        where id = $1
        "#,
        run_id,
        result.status as ExecutionStatus,
        result.suggested_status as Option<ExecutionStatus>,
        result.status_overridden,
        result.comment,
        result.duration_seconds,
        result.executed_by,
        result.executed_at,
    )
    .execute(db)
    .await?;
    Ok(())
}

/// Moves an attempt to another case version and clears its step results,
/// which belonged to the old steps.
pub async fn repin_run(conn: &mut PgConnection, run_id: Uuid, version: i32) -> sqlx::Result<()> {
    sqlx::query!("delete from test_step_results where run_id = $1", run_id)
        .execute(&mut *conn)
        .await?;
    sqlx::query!(
        "update test_execution_runs set case_version = $2, updated_at = now() where id = $1",
        run_id,
        version,
    )
    .execute(&mut *conn)
    .await?;
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StepResultRow {
    pub position: i32,
    pub status: StepStatus,
    pub actual_result: String,
}

/// Recorded step results of an attempt, by position.
pub async fn step_results(
    db: impl PgExecutor<'_>,
    run_id: Uuid,
) -> sqlx::Result<Vec<StepResultRow>> {
    sqlx::query_as!(
        StepResultRow,
        r#"
        select position, status as "status: StepStatus", actual_result
        from test_step_results where run_id = $1 order by position
        "#,
        run_id,
    )
    .fetch_all(db)
    .await
}

pub async fn upsert_step_result(
    db: impl PgExecutor<'_>,
    run_id: Uuid,
    position: i32,
    status: StepStatus,
    actual_result: &str,
    actor_id: Uuid,
) -> sqlx::Result<()> {
    sqlx::query!(
        r#"
        insert into test_step_results (run_id, position, status, actual_result, updated_by)
        values ($1, $2, $3, $4, $5)
        on conflict (run_id, position) do update
            set status = excluded.status, actual_result = excluded.actual_result,
                updated_by = excluded.updated_by, updated_at = now()
        "#,
        run_id,
        position,
        status as StepStatus,
        actual_result,
        actor_id,
    )
    .execute(db)
    .await?;
    Ok(())
}

/// Defect links of an execution, in order.
pub async fn defects(db: impl PgExecutor<'_>, execution_id: Uuid) -> sqlx::Result<Vec<Link>> {
    sqlx::query_as!(
        Link,
        r#"
        select kind as "kind: LinkKind", ref as reference, title
        from test_execution_defects where execution_id = $1 order by position
        "#,
        execution_id,
    )
    .fetch_all(db)
    .await
}

/// Defect links of many executions, by execution id.
pub async fn defects_of_many(
    db: impl PgExecutor<'_>,
    ids: &[Uuid],
) -> sqlx::Result<HashMap<Uuid, Vec<Link>>> {
    let rows = sqlx::query!(
        r#"
        select execution_id, kind as "kind: LinkKind", ref as reference, title
        from test_execution_defects where execution_id = any($1)
        order by execution_id, position
        "#,
        ids,
    )
    .fetch_all(db)
    .await?;
    let mut defects: HashMap<Uuid, Vec<Link>> = HashMap::new();
    for row in rows {
        defects.entry(row.execution_id).or_default().push(Link {
            kind: row.kind,
            reference: row.reference,
            title: row.title,
        });
    }
    Ok(defects)
}

/// Replaces the defect links of an execution.
pub async fn replace_defects(
    conn: &mut PgConnection,
    execution_id: Uuid,
    links: &[Link],
) -> sqlx::Result<()> {
    sqlx::query!(
        "delete from test_execution_defects where execution_id = $1",
        execution_id
    )
    .execute(&mut *conn)
    .await?;
    if links.is_empty() {
        return Ok(());
    }
    let ids: Vec<Uuid> = links.iter().map(|_| Uuid::now_v7()).collect();
    let positions: Vec<i32> = (1..).take(links.len()).collect();
    let kinds: Vec<&str> = links.iter().map(|l| l.kind.as_str()).collect();
    let refs: Vec<&str> = links.iter().map(|l| l.reference.as_str()).collect();
    let titles: Vec<&str> = links.iter().map(|l| l.title.as_str()).collect();
    sqlx::query!(
        r#"
        insert into test_execution_defects (id, execution_id, position, kind, ref, title)
        select u.id, $1, u.position, u.kind::test_link_kind, u.ref, u.title
        from unnest($2::uuid[], $3::int[], $4::text[], $5::text[], $6::text[])
            as u (id, position, kind, ref, title)
        "#,
        execution_id,
        &ids,
        &positions,
        &kinds as &[&str],
        &refs as &[&str],
        &titles as &[&str],
    )
    .execute(&mut *conn)
    .await?;
    Ok(())
}
