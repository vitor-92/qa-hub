use sqlx::PgExecutor;
use time::OffsetDateTime;
use uuid::Uuid;

use crate::auth::CurrentUser;

pub async fn insert(
    db: impl PgExecutor<'_>,
    user_id: Uuid,
    token_hash: &[u8],
    user_agent: Option<&str>,
    expires_at: OffsetDateTime,
) -> sqlx::Result<Uuid> {
    let id = Uuid::now_v7();
    sqlx::query!(
        r#"
        insert into sessions (id, user_id, token_hash, user_agent, expires_at)
        values ($1, $2, $3, $4, $5)
        "#,
        id,
        user_id,
        token_hash,
        user_agent,
        expires_at,
    )
    .execute(db)
    .await?;
    Ok(id)
}

/// Resolves a session token hash to its user, ignoring expired sessions.
pub async fn find_user_by_token_hash(
    db: impl PgExecutor<'_>,
    token_hash: &[u8],
) -> sqlx::Result<Option<CurrentUser>> {
    sqlx::query_as!(
        CurrentUser,
        r#"
        select u.id, u.email, u.name, s.id as session_id
        from sessions s
        join users u on u.id = s.user_id
        where s.token_hash = $1
          and s.expires_at > now()
        "#,
        token_hash,
    )
    .fetch_optional(db)
    .await
}

pub async fn delete(db: impl PgExecutor<'_>, session_id: Uuid) -> sqlx::Result<()> {
    sqlx::query!("delete from sessions where id = $1", session_id)
        .execute(db)
        .await?;
    Ok(())
}
