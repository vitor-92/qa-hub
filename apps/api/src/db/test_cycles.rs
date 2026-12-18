//! Test cycles. Their executions are in [`super::test_executions`].

use sqlx::PgExecutor;
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use crate::domain::{
    execution::{CycleStatus, ExecutionStatus, cycle_key},
    reports::StatusCounts,
};

#[derive(Debug, Clone)]
pub struct CycleRow {
    pub id: Uuid,
    pub project_id: Uuid,
    pub number: i32,
    pub key: String,
    pub name: String,
    pub description: String,
    pub status: CycleStatus,
    pub environment: String,
    pub build: String,
    pub planned_start: Option<Date>,
    pub planned_end: Option<Date>,
    pub owner_id: Option<Uuid>,
    pub owner_name: Option<String>,
    pub created_at: OffsetDateTime,
    pub updated_at: OffsetDateTime,
    pub archived_at: Option<OffsetDateTime>,
}

/// Reserves the next cycle number of the project, like
/// [`super::test_cases::allocate_numbers`] does for cases.
pub async fn allocate_number(db: impl PgExecutor<'_>, project_id: Uuid) -> sqlx::Result<i32> {
    sqlx::query_scalar!(
        r#"
        insert into test_cycle_counters as counter (project_id, next_number)
        values ($1, 2)
        on conflict (project_id)
            do update set next_number = counter.next_number + 1
        returning next_number - 1 as "number!"
        "#,
        project_id,
    )
    .fetch_one(db)
    .await
}

/// The fields of a cycle that people edit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CycleFields {
    pub name: String,
    pub description: String,
    pub status: CycleStatus,
    pub environment: String,
    pub build: String,
    pub planned_start: Option<Date>,
    pub planned_end: Option<Date>,
    pub owner_id: Option<Uuid>,
}

impl From<&CycleRow> for CycleFields {
    fn from(row: &CycleRow) -> Self {
        Self {
            name: row.name.clone(),
            description: row.description.clone(),
            status: row.status,
            environment: row.environment.clone(),
            build: row.build.clone(),
            planned_start: row.planned_start,
            planned_end: row.planned_end,
            owner_id: row.owner_id,
        }
    }
}

/// Creates a cycle and returns its id and key. `at` backdates it (seed only).
pub async fn insert(
    db: impl PgExecutor<'_>,
    project_id: Uuid,
    project_key: &str,
    number: i32,
    fields: &CycleFields,
    actor_id: Uuid,
    at: Option<OffsetDateTime>,
) -> sqlx::Result<(Uuid, String)> {
    let id = Uuid::now_v7();
    let key = cycle_key(project_key, number);
    sqlx::query!(
        r#"
        insert into test_cycles (
            id, project_id, number, key, name, description, status, environment, build,
            planned_start, planned_end, owner_id, created_by, updated_by, created_at, updated_at
        )
        values ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $13,
                coalesce($14, now()), coalesce($14, now()))
        "#,
        id,
        project_id,
        number,
        key,
        fields.name,
        fields.description,
        fields.status as CycleStatus,
        fields.environment,
        fields.build,
        fields.planned_start,
        fields.planned_end,
        fields.owner_id,
        actor_id,
        at,
    )
    .execute(db)
    .await?;
    Ok((id, key))
}

pub async fn update(
    db: impl PgExecutor<'_>,
    cycle_id: Uuid,
    fields: &CycleFields,
    actor_id: Uuid,
) -> sqlx::Result<()> {
    sqlx::query!(
        r#"
        update test_cycles
        set name = $2, description = $3, status = $4, environment = $5, build = $6,
            planned_start = $7, planned_end = $8, owner_id = $9, updated_by = $10,
            updated_at = now()
        where id = $1
        "#,
        cycle_id,
        fields.name,
        fields.description,
        fields.status as CycleStatus,
        fields.environment,
        fields.build,
        fields.planned_start,
        fields.planned_end,
        fields.owner_id,
        actor_id,
    )
    .execute(db)
    .await?;
    Ok(())
}

/// Moves a `planned` cycle to `in_progress`; any other status is left alone.
/// Called when a result is recorded. Returns whether it changed.
pub async fn start_if_planned(db: impl PgExecutor<'_>, cycle_id: Uuid) -> sqlx::Result<bool> {
    let result = sqlx::query!(
        r#"
        update test_cycles set status = 'in_progress', updated_at = now()
        where id = $1 and status = 'planned'
        "#,
        cycle_id,
    )
    .execute(db)
    .await?;
    Ok(result.rows_affected() > 0)
}

pub async fn set_archived(
    db: impl PgExecutor<'_>,
    cycle_id: Uuid,
    archived: bool,
    actor_id: Uuid,
) -> sqlx::Result<()> {
    sqlx::query!(
        r#"
        update test_cycles
        set archived_at = case when $2 then coalesce(archived_at, now()) else null end,
            updated_by = $3, updated_at = now()
        where id = $1
        "#,
        cycle_id,
        archived,
        actor_id,
    )
    .execute(db)
    .await?;
    Ok(())
}

pub async fn find(
    db: impl PgExecutor<'_>,
    project_id: Uuid,
    cycle_id: Uuid,
) -> sqlx::Result<Option<CycleRow>> {
    sqlx::query_as!(
        CycleRow,
        r#"
        select c.id, c.project_id, c.number, c.key, c.name, c.description,
               c.status as "status: CycleStatus", c.environment, c.build,
               c.planned_start, c.planned_end, c.owner_id, o.name as "owner_name?",
               c.created_at, c.updated_at, c.archived_at
        from test_cycles c
        left join users o on o.id = c.owner_id
        where c.project_id = $1 and c.id = $2
        "#,
        project_id,
        cycle_id,
    )
    .fetch_optional(db)
    .await
}

/// Locks the cycle row for the rest of the transaction. Returns whether it
/// exists in the project.
pub async fn lock(db: impl PgExecutor<'_>, project_id: Uuid, cycle_id: Uuid) -> sqlx::Result<bool> {
    Ok(sqlx::query_scalar!(
        "select id from test_cycles where project_id = $1 and id = $2 for update",
        project_id,
        cycle_id,
    )
    .fetch_optional(db)
    .await?
    .is_some())
}

pub async fn find_id_by_key(
    db: impl PgExecutor<'_>,
    project_id: Uuid,
    key: &str,
) -> sqlx::Result<Option<Uuid>> {
    sqlx::query_scalar!(
        "select id from test_cycles where project_id = $1 and key = $2",
        project_id,
        key,
    )
    .fetch_optional(db)
    .await
}

/// Which cycles to list.
#[derive(Debug, Default, Clone)]
pub struct CycleFilter {
    pub archived: bool,
    pub statuses: Vec<String>,
    /// Matched against the key and the name, ignoring case.
    pub search: Option<String>,
}

/// A cycle with how many of its executions are in each status.
#[derive(Debug, Clone)]
pub struct CycleWithCounts {
    pub cycle: CycleRow,
    pub counts: StatusCounts,
}

/// Cycles of a project, newest first, with their status counts.
pub async fn list(
    db: impl PgExecutor<'_>,
    project_id: Uuid,
    filter: &CycleFilter,
) -> sqlx::Result<Vec<CycleWithCounts>> {
    let search = filter.search.as_deref().map(|text| {
        let escaped = text
            .replace('\\', "\\\\")
            .replace('%', "\\%")
            .replace('_', "\\_");
        format!("%{escaped}%")
    });
    let rows = sqlx::query!(
        r#"
        select c.id, c.project_id, c.number, c.key, c.name, c.description,
               c.status as "status: CycleStatus", c.environment, c.build,
               c.planned_start, c.planned_end, c.owner_id, o.name as "owner_name?",
               c.created_at, c.updated_at, c.archived_at,
               count(e.id) filter (where e.status = 'not_run') as "not_run!",
               count(e.id) filter (where e.status = 'in_progress') as "in_progress!",
               count(e.id) filter (where e.status = 'passed') as "passed!",
               count(e.id) filter (where e.status = 'failed') as "failed!",
               count(e.id) filter (where e.status = 'blocked') as "blocked!",
               count(e.id) filter (where e.status = 'skipped') as "skipped!"
        from test_cycles c
        left join users o on o.id = c.owner_id
        left join test_executions e on e.cycle_id = c.id
        where c.project_id = $1
          and (c.archived_at is not null) = $2
          and (cardinality($3::text[]) = 0 or c.status::text = any($3))
          and ($4::text is null or c.key ilike $4 or c.name ilike $4)
        group by c.id, o.name
        order by c.created_at desc, c.number desc
        "#,
        project_id,
        filter.archived,
        &filter.statuses,
        search,
    )
    .fetch_all(db)
    .await?;
    Ok(rows
        .into_iter()
        .map(|row| CycleWithCounts {
            cycle: CycleRow {
                id: row.id,
                project_id: row.project_id,
                number: row.number,
                key: row.key,
                name: row.name,
                description: row.description,
                status: row.status,
                environment: row.environment,
                build: row.build,
                planned_start: row.planned_start,
                planned_end: row.planned_end,
                owner_id: row.owner_id,
                owner_name: row.owner_name,
                created_at: row.created_at,
                updated_at: row.updated_at,
                archived_at: row.archived_at,
            },
            counts: StatusCounts {
                not_run: row.not_run,
                in_progress: row.in_progress,
                passed: row.passed,
                failed: row.failed,
                blocked: row.blocked,
                skipped: row.skipped,
            },
        })
        .collect())
}

/// How many executions of the cycle are in each status.
pub async fn counts(db: impl PgExecutor<'_>, cycle_id: Uuid) -> sqlx::Result<StatusCounts> {
    let rows = sqlx::query!(
        r#"
        select status as "status: ExecutionStatus", count(*) as "count!"
        from test_executions where cycle_id = $1
        group by status
        "#,
        cycle_id,
    )
    .fetch_all(db)
    .await?;
    let mut counts = StatusCounts::default();
    for row in rows {
        counts.add(row.status, row.count);
    }
    Ok(counts)
}

/// Whether the project already has a cycle with this name, for the seed.
pub async fn find_id_by_name(
    db: impl PgExecutor<'_>,
    project_id: Uuid,
    name: &str,
) -> sqlx::Result<Option<Uuid>> {
    sqlx::query_scalar!(
        "select id from test_cycles where project_id = $1 and name = $2",
        project_id,
        name,
    )
    .fetch_optional(db)
    .await
}
