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

/// Like [`insert`], but does nothing when the key is already taken in the
/// workspace. Returns the new project, or `None` when it already existed.
pub async fn insert_if_missing(
    db: impl PgExecutor<'_>,
    workspace_id: Uuid,
    key: &str,
    name: &str,
    description: &str,
) -> sqlx::Result<Option<ProjectRow>> {
    sqlx::query_as!(
        ProjectRow,
        r#"
        insert into projects (id, workspace_id, key, name, description)
        values ($1, $2, $3, $4, $5)
        on conflict on constraint projects_workspace_key_key do nothing
        returning id, workspace_id, key, name, description, created_at, archived_at
        "#,
        Uuid::now_v7(),
        workspace_id,
        key,
        name,
        description,
    )
    .fetch_optional(db)
    .await
}

/// Projects of a workspace, oldest first. `archived` filters on the archive
/// state; `None` returns both.
pub async fn list(
    db: impl PgExecutor<'_>,
    workspace_id: Uuid,
    archived: Option<bool>,
) -> sqlx::Result<Vec<ProjectRow>> {
    sqlx::query_as!(
        ProjectRow,
        r#"
        select id, workspace_id, key, name, description, created_at, archived_at
        from projects
        where workspace_id = $1
          and ($2::bool is null or (archived_at is not null) = $2)
        order by created_at
        "#,
        workspace_id,
        archived,
    )
    .fetch_all(db)
    .await
}

pub async fn find(
    db: impl PgExecutor<'_>,
    workspace_id: Uuid,
    project_id: Uuid,
) -> sqlx::Result<Option<ProjectRow>> {
    sqlx::query_as!(
        ProjectRow,
        r#"
        select id, workspace_id, key, name, description, created_at, archived_at
        from projects
        where workspace_id = $1 and id = $2
        "#,
        workspace_id,
        project_id,
    )
    .fetch_optional(db)
    .await
}

/// The fields of a project that can change after creation. `None` keeps the
/// current value.
#[derive(Debug, Default)]
pub struct ProjectChanges<'a> {
    pub name: Option<&'a str>,
    pub description: Option<&'a str>,
    pub archived: Option<bool>,
}

/// Applies `changes` and returns the updated project, or `None` when it does
/// not exist in the workspace. Archiving an archived project keeps its
/// original `archived_at`.
pub async fn update(
    db: impl PgExecutor<'_>,
    workspace_id: Uuid,
    project_id: Uuid,
    changes: ProjectChanges<'_>,
) -> sqlx::Result<Option<ProjectRow>> {
    sqlx::query_as!(
        ProjectRow,
        r#"
        update projects
        set name = coalesce($3, name),
            description = coalesce($4, description),
            archived_at = case
                when $5::bool is null then archived_at
                when $5 then coalesce(archived_at, now())
                else null
            end
        where workspace_id = $1 and id = $2
        returning id, workspace_id, key, name, description, created_at, archived_at
        "#,
        workspace_id,
        project_id,
        changes.name,
        changes.description,
        changes.archived,
    )
    .fetch_optional(db)
    .await
}

pub async fn count_active(db: impl PgExecutor<'_>, workspace_id: Uuid) -> sqlx::Result<i64> {
    sqlx::query_scalar!(
        r#"
        select count(*) as "count!"
        from projects
        where workspace_id = $1 and archived_at is null
        "#,
        workspace_id,
    )
    .fetch_one(db)
    .await
}
