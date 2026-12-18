//! Metadata of evidence files. The bytes are in [`crate::storage`].

use sqlx::PgExecutor;
use time::OffsetDateTime;
use uuid::Uuid;

#[derive(Debug, Clone)]
pub struct EvidenceRow {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub execution_id: Uuid,
    pub run_id: Uuid,
    pub attempt: i32,
    pub step_position: Option<i32>,
    pub object_key: String,
    pub filename: String,
    pub content_type: String,
    pub size_bytes: i64,
    pub sha256: String,
    pub uploaded_by: Option<Uuid>,
    pub uploaded_by_name: Option<String>,
    pub created_at: OffsetDateTime,
}

/// A file to record.
#[derive(Debug)]
pub struct NewEvidence<'a> {
    pub workspace_id: Uuid,
    pub execution_id: Uuid,
    pub run_id: Uuid,
    pub step_position: Option<i32>,
    pub object_key: &'a str,
    pub filename: &'a str,
    pub content_type: &'a str,
    pub size_bytes: i64,
    pub sha256: &'a str,
    pub uploaded_by: Uuid,
    pub at: Option<OffsetDateTime>,
}

pub async fn insert(db: impl PgExecutor<'_>, file: NewEvidence<'_>) -> sqlx::Result<Uuid> {
    let id = Uuid::now_v7();
    sqlx::query!(
        r#"
        insert into evidence_files (
            id, workspace_id, execution_id, run_id, step_position, object_key, filename,
            content_type, size_bytes, sha256, uploaded_by, created_at
        )
        values ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, coalesce($12, now()))
        "#,
        id,
        file.workspace_id,
        file.execution_id,
        file.run_id,
        file.step_position,
        file.object_key,
        file.filename,
        file.content_type,
        file.size_bytes,
        file.sha256,
        file.uploaded_by,
        file.at,
    )
    .execute(db)
    .await?;
    Ok(id)
}

/// Every file of an execution, across its attempts, oldest first.
pub async fn list(db: impl PgExecutor<'_>, execution_id: Uuid) -> sqlx::Result<Vec<EvidenceRow>> {
    sqlx::query_as!(
        EvidenceRow,
        r#"
        select f.id, f.workspace_id, f.execution_id, f.run_id, r.attempt, f.step_position,
               f.object_key, f.filename, f.content_type, f.size_bytes, f.sha256,
               f.uploaded_by, u.name as "uploaded_by_name?", f.created_at
        from evidence_files f
        join test_execution_runs r on r.id = f.run_id
        left join users u on u.id = f.uploaded_by
        where f.execution_id = $1
        order by f.created_at, f.id
        "#,
        execution_id,
    )
    .fetch_all(db)
    .await
}

/// One file of an execution.
pub async fn find(
    db: impl PgExecutor<'_>,
    execution_id: Uuid,
    evidence_id: Uuid,
) -> sqlx::Result<Option<EvidenceRow>> {
    sqlx::query_as!(
        EvidenceRow,
        r#"
        select f.id, f.workspace_id, f.execution_id, f.run_id, r.attempt, f.step_position,
               f.object_key, f.filename, f.content_type, f.size_bytes, f.sha256,
               f.uploaded_by, u.name as "uploaded_by_name?", f.created_at
        from evidence_files f
        join test_execution_runs r on r.id = f.run_id
        left join users u on u.id = f.uploaded_by
        where f.execution_id = $1 and f.id = $2
        "#,
        execution_id,
        evidence_id,
    )
    .fetch_optional(db)
    .await
}

pub async fn delete(db: impl PgExecutor<'_>, evidence_id: Uuid) -> sqlx::Result<()> {
    sqlx::query!("delete from evidence_files where id = $1", evidence_id)
        .execute(db)
        .await?;
    Ok(())
}

/// Storage keys of every file of the executions, to delete the objects
/// after the rows are gone.
pub async fn keys_of_executions(
    db: impl PgExecutor<'_>,
    execution_ids: &[Uuid],
) -> sqlx::Result<Vec<String>> {
    sqlx::query_scalar!(
        "select object_key from evidence_files where execution_id = any($1)",
        execution_ids,
    )
    .fetch_all(db)
    .await
}

/// Whether the attempt already has evidence for the execution as a whole
/// or a step: used by the seed to stay idempotent.
pub async fn count_for_execution(db: impl PgExecutor<'_>, execution_id: Uuid) -> sqlx::Result<i64> {
    sqlx::query_scalar!(
        r#"select count(*) as "count!" from evidence_files where execution_id = $1"#,
        execution_id,
    )
    .fetch_one(db)
    .await
}
