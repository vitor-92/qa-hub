use sqlx::PgExecutor;
use time::OffsetDateTime;
use uuid::Uuid;

#[derive(Debug, Clone)]
pub struct FolderRow {
    pub id: Uuid,
    pub project_id: Uuid,
    pub parent_id: Option<Uuid>,
    pub name: String,
    pub position: i32,
    pub created_at: OffsetDateTime,
    pub updated_at: OffsetDateTime,
    /// Cases filed directly in this folder that are not archived.
    pub case_count: i64,
}

/// Unique index on sibling names, ignoring case.
pub const SIBLING_NAME_UNIQUE: &str = "test_folders_sibling_name_key";

/// Every folder of a project, siblings in display order.
pub async fn list(db: impl PgExecutor<'_>, project_id: Uuid) -> sqlx::Result<Vec<FolderRow>> {
    sqlx::query_as!(
        FolderRow,
        r#"
        select f.id, f.project_id, f.parent_id, f.name, f.position, f.created_at, f.updated_at,
               (select count(*) from test_cases c
                where c.folder_id = f.id and c.archived_at is null) as "case_count!"
        from test_folders f
        where f.project_id = $1
        order by f.position, lower(f.name), f.id
        "#,
        project_id,
    )
    .fetch_all(db)
    .await
}

pub async fn find(
    db: impl PgExecutor<'_>,
    project_id: Uuid,
    folder_id: Uuid,
) -> sqlx::Result<Option<FolderRow>> {
    sqlx::query_as!(
        FolderRow,
        r#"
        select f.id, f.project_id, f.parent_id, f.name, f.position, f.created_at, f.updated_at,
               (select count(*) from test_cases c
                where c.folder_id = f.id and c.archived_at is null) as "case_count!"
        from test_folders f
        where f.project_id = $1 and f.id = $2
        "#,
        project_id,
        folder_id,
    )
    .fetch_optional(db)
    .await
}

/// Creates a folder at the end of its siblings.
pub async fn insert(
    db: impl PgExecutor<'_>,
    project_id: Uuid,
    parent_id: Option<Uuid>,
    name: &str,
) -> sqlx::Result<FolderRow> {
    sqlx::query_as!(
        FolderRow,
        r#"
        insert into test_folders (id, project_id, parent_id, name, position)
        values ($1, $2, $3, $4, (
            select coalesce(max(position) + 1, 0) from test_folders
            where project_id = $2 and parent_id is not distinct from $3
        ))
        returning id, project_id, parent_id, name, position, created_at, updated_at,
                  0::bigint as "case_count!"
        "#,
        Uuid::now_v7(),
        project_id,
        parent_id,
        name,
    )
    .fetch_one(db)
    .await
}

pub async fn rename(
    db: impl PgExecutor<'_>,
    project_id: Uuid,
    folder_id: Uuid,
    name: &str,
) -> sqlx::Result<()> {
    sqlx::query!(
        r#"
        update test_folders set name = $3, updated_at = now()
        where project_id = $1 and id = $2
        "#,
        project_id,
        folder_id,
        name,
    )
    .execute(db)
    .await?;
    Ok(())
}

/// Serializes changes to the shape of one project's folder tree for the rest
/// of the transaction, so two concurrent moves cannot each pass the cycle
/// check and together create a loop.
pub async fn lock_tree(db: impl PgExecutor<'_>, project_id: Uuid) -> sqlx::Result<()> {
    sqlx::query!(
        r#"
        select true as "locked!"
        from pg_advisory_xact_lock(hashtextextended('test_folders:' || $1::uuid::text, 0))
        "#,
        project_id,
    )
    .fetch_one(db)
    .await?;
    Ok(())
}

/// Whether `folder_id` is `candidate_id` or one of its ancestors, that is,
/// whether moving `folder_id` under `candidate_id` would create a cycle.
pub async fn is_self_or_ancestor(
    db: impl PgExecutor<'_>,
    project_id: Uuid,
    folder_id: Uuid,
    candidate_id: Uuid,
) -> sqlx::Result<bool> {
    sqlx::query_scalar!(
        r#"
        with recursive chain as (
            select id, parent_id from test_folders where project_id = $1 and id = $3
            union all
            select f.id, f.parent_id from test_folders f join chain c on f.id = c.parent_id
        )
        select exists(select 1 from chain where id = $2) as "exists!"
        "#,
        project_id,
        folder_id,
        candidate_id,
    )
    .fetch_one(db)
    .await
}

/// Moves a folder under `parent_id` (`None` for the top level). With a
/// `position` the folder is inserted there and later siblings shift down;
/// without one it goes last.
pub async fn move_to(
    db: &mut sqlx::PgConnection,
    project_id: Uuid,
    folder_id: Uuid,
    parent_id: Option<Uuid>,
    position: Option<i32>,
) -> sqlx::Result<()> {
    let position = match position {
        Some(position) => {
            sqlx::query!(
                r#"
                update test_folders set position = position + 1
                where project_id = $1 and parent_id is not distinct from $2
                  and position >= $3 and id <> $4
                "#,
                project_id,
                parent_id,
                position,
                folder_id,
            )
            .execute(&mut *db)
            .await?;
            position
        }
        None => {
            sqlx::query_scalar!(
                r#"
                select coalesce(max(position) + 1, 0) as "position!" from test_folders
                where project_id = $1 and parent_id is not distinct from $2 and id <> $3
                "#,
                project_id,
                parent_id,
                folder_id,
            )
            .fetch_one(&mut *db)
            .await?
        }
    };

    sqlx::query!(
        r#"
        update test_folders set parent_id = $3, position = $4, updated_at = now()
        where project_id = $1 and id = $2
        "#,
        project_id,
        folder_id,
        parent_id,
        position,
    )
    .execute(&mut *db)
    .await?;
    Ok(())
}

/// Test cases, archived ones included, filed anywhere in the folder's subtree.
pub async fn count_cases_in_subtree(
    db: impl PgExecutor<'_>,
    project_id: Uuid,
    folder_id: Uuid,
) -> sqlx::Result<i64> {
    sqlx::query_scalar!(
        r#"
        with recursive subtree as (
            select id from test_folders where project_id = $1 and id = $2
            union all
            select f.id from test_folders f join subtree s on f.parent_id = s.id
        )
        select count(*) as "count!" from test_cases
        where project_id = $1 and folder_id in (select id from subtree)
        "#,
        project_id,
        folder_id,
    )
    .fetch_one(db)
    .await
}

/// Ids of the folder and every folder below it.
pub async fn subtree_ids(
    db: impl PgExecutor<'_>,
    project_id: Uuid,
    folder_id: Uuid,
) -> sqlx::Result<Vec<Uuid>> {
    sqlx::query_scalar!(
        r#"
        with recursive subtree as (
            select id from test_folders where project_id = $1 and id = $2
            union all
            select f.id from test_folders f join subtree s on f.parent_id = s.id
        )
        select id as "id!" from subtree
        "#,
        project_id,
        folder_id,
    )
    .fetch_all(db)
    .await
}

/// Deletes a folder and, through the cascade, its subfolders.
pub async fn delete(
    db: impl PgExecutor<'_>,
    project_id: Uuid,
    folder_id: Uuid,
) -> sqlx::Result<()> {
    sqlx::query!(
        "delete from test_folders where project_id = $1 and id = $2",
        project_id,
        folder_id,
    )
    .execute(db)
    .await?;
    Ok(())
}
