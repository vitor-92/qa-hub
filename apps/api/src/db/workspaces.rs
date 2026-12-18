use sqlx::PgExecutor;
use time::OffsetDateTime;
use uuid::Uuid;

use crate::domain::Role;

#[derive(Debug, Clone)]
pub struct WorkspaceRow {
    pub id: Uuid,
    pub name: String,
    pub slug: String,
    pub created_at: OffsetDateTime,
}

/// A workspace together with the caller's role in it.
#[derive(Debug, Clone)]
pub struct MembershipRow {
    pub id: Uuid,
    pub name: String,
    pub slug: String,
    pub created_at: OffsetDateTime,
    pub role: Role,
}

#[derive(Debug, Clone)]
pub struct MemberRow {
    pub user_id: Uuid,
    pub email: String,
    pub name: String,
    pub role: Role,
    pub joined_at: OffsetDateTime,
}

pub const SLUG_UNIQUE: &str = "workspaces_slug_key";

pub async fn insert(db: impl PgExecutor<'_>, name: &str, slug: &str) -> sqlx::Result<WorkspaceRow> {
    sqlx::query_as!(
        WorkspaceRow,
        r#"
        insert into workspaces (id, name, slug)
        values ($1, $2, $3)
        returning id, name, slug, created_at
        "#,
        Uuid::now_v7(),
        name,
        slug,
    )
    .fetch_one(db)
    .await
}

pub async fn slug_exists(db: impl PgExecutor<'_>, slug: &str) -> sqlx::Result<bool> {
    let exists = sqlx::query_scalar!(
        r#"select exists(select 1 from workspaces where slug = $1) as "exists!""#,
        slug,
    )
    .fetch_one(db)
    .await?;
    Ok(exists)
}

/// Adds a member or changes the role of an existing one.
pub async fn upsert_member(
    db: impl PgExecutor<'_>,
    workspace_id: Uuid,
    user_id: Uuid,
    role: Role,
) -> sqlx::Result<()> {
    sqlx::query!(
        r#"
        insert into workspace_members (workspace_id, user_id, role)
        values ($1, $2, $3)
        on conflict (workspace_id, user_id) do update set role = excluded.role
        "#,
        workspace_id,
        user_id,
        role as Role,
    )
    .execute(db)
    .await?;
    Ok(())
}

pub async fn find_role(
    db: impl PgExecutor<'_>,
    workspace_id: Uuid,
    user_id: Uuid,
) -> sqlx::Result<Option<Role>> {
    sqlx::query_scalar!(
        r#"
        select role as "role: Role"
        from workspace_members
        where workspace_id = $1 and user_id = $2
        "#,
        workspace_id,
        user_id,
    )
    .fetch_optional(db)
    .await
}

/// Like [`find_role`], but locks the membership row until the transaction
/// ends, so the role cannot change between this read and the write that
/// depends on it.
pub async fn find_role_for_update(
    db: impl PgExecutor<'_>,
    workspace_id: Uuid,
    user_id: Uuid,
) -> sqlx::Result<Option<Role>> {
    sqlx::query_scalar!(
        r#"
        select role as "role: Role"
        from workspace_members
        where workspace_id = $1 and user_id = $2
        for update
        "#,
        workspace_id,
        user_id,
    )
    .fetch_optional(db)
    .await
}

pub async fn list_for_user(
    db: impl PgExecutor<'_>,
    user_id: Uuid,
) -> sqlx::Result<Vec<MembershipRow>> {
    sqlx::query_as!(
        MembershipRow,
        r#"
        select w.id, w.name, w.slug, w.created_at, m.role as "role: Role"
        from workspace_members m
        join workspaces w on w.id = m.workspace_id
        where m.user_id = $1
        order by w.created_at
        "#,
        user_id,
    )
    .fetch_all(db)
    .await
}

pub async fn list_members(
    db: impl PgExecutor<'_>,
    workspace_id: Uuid,
) -> sqlx::Result<Vec<MemberRow>> {
    sqlx::query_as!(
        MemberRow,
        r#"
        select u.id as user_id, u.email, u.name, m.role as "role: Role", m.created_at as joined_at
        from workspace_members m
        join users u on u.id = m.user_id
        where m.workspace_id = $1
        order by m.created_at
        "#,
        workspace_id,
    )
    .fetch_all(db)
    .await
}

/// Number of owners, locking their membership rows until the transaction
/// ends. Two concurrent demotions of the last two owners then run one after
/// the other, and the second one sees a single owner left.
///
/// Every membership change takes this lock first and then locks its target
/// with [`find_role_for_update`]. The common first lock serializes the
/// changes, so the target's role cannot be read stale and two changes cannot
/// deadlock on each other's rows.
pub async fn find_member(
    db: impl PgExecutor<'_>,
    workspace_id: Uuid,
    user_id: Uuid,
) -> sqlx::Result<Option<MemberRow>> {
    sqlx::query_as!(
        MemberRow,
        r#"
        select u.id as user_id, u.email, u.name, m.role as "role: Role", m.created_at as joined_at
        from workspace_members m
        join users u on u.id = m.user_id
        where m.workspace_id = $1 and m.user_id = $2
        "#,
        workspace_id,
        user_id,
    )
    .fetch_optional(db)
    .await
}

pub async fn count_owners_for_update(
    db: impl PgExecutor<'_>,
    workspace_id: Uuid,
) -> sqlx::Result<i64> {
    sqlx::query_scalar!(
        r#"
        select count(*) as "count!"
        from (
            select 1
            from workspace_members
            where workspace_id = $1 and role = 'owner'
            for update
        ) as owners
        "#,
        workspace_id,
    )
    .fetch_one(db)
    .await
}

pub async fn find(
    db: impl PgExecutor<'_>,
    workspace_id: Uuid,
) -> sqlx::Result<Option<WorkspaceRow>> {
    sqlx::query_as!(
        WorkspaceRow,
        r#"
        select id, name, slug, created_at
        from workspaces
        where id = $1
        "#,
        workspace_id,
    )
    .fetch_optional(db)
    .await
}

pub async fn find_by_slug(
    db: impl PgExecutor<'_>,
    slug: &str,
) -> sqlx::Result<Option<WorkspaceRow>> {
    sqlx::query_as!(
        WorkspaceRow,
        r#"
        select id, name, slug, created_at
        from workspaces
        where slug = $1
        "#,
        slug,
    )
    .fetch_optional(db)
    .await
}

/// Removes a member. Returns whether there was one to remove.
pub async fn remove_member(
    db: impl PgExecutor<'_>,
    workspace_id: Uuid,
    user_id: Uuid,
) -> sqlx::Result<bool> {
    let result = sqlx::query!(
        "delete from workspace_members where workspace_id = $1 and user_id = $2",
        workspace_id,
        user_id,
    )
    .execute(db)
    .await?;
    Ok(result.rows_affected() > 0)
}

pub async fn count_members(db: impl PgExecutor<'_>, workspace_id: Uuid) -> sqlx::Result<i64> {
    sqlx::query_scalar!(
        r#"select count(*) as "count!" from workspace_members where workspace_id = $1"#,
        workspace_id,
    )
    .fetch_one(db)
    .await
}
