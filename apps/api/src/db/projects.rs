use sqlx::PgExecutor;
use time::OffsetDateTime;
use uuid::Uuid;

#[derive(Debug, Clone)]
pub struct ProjectRow {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub key: String,
    pub name: String,
    pub description: String,
    pub created_at: OffsetDateTime,
    pub archived_at: Option<OffsetDateTime>,
}

pub const KEY_UNIQUE: &str = "projects_workspace_key_key";

pub async fn insert(
    db: impl PgExecutor<'_>,
    workspace_id: Uuid,
    key: &str,
    name: &str,
    description: &str,
) -> sqlx::Result<ProjectRow> {
    sqlx::query_as!(
        ProjectRow,
        r#"
        insert into projects (id, workspace_id, key, name, description)
        values ($1, $2, $3, $4, $5)
        returning id, workspace_id, key, name, description, created_at, archived_at
        "#,
        Uuid::now_v7(),
        workspace_id,
        key,
        name,
        description,
    )
    .fetch_one(db)
    .await
}

/// Active (non-archived) projects of a workspace, oldest first.
pub async fn list_active(
    db: impl PgExecutor<'_>,
    workspace_id: Uuid,
) -> sqlx::Result<Vec<ProjectRow>> {
    sqlx::query_as!(
        ProjectRow,
        r#"
        select id, workspace_id, key, name, description, created_at, archived_at
        from projects
        where workspace_id = $1 and archived_at is null
        order by created_at
        "#,
        workspace_id,
    )
    .fetch_all(db)
    .await
}
