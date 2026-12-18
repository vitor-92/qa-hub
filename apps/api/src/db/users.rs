use sqlx::PgExecutor;
use time::OffsetDateTime;
use uuid::Uuid;

#[derive(Debug, Clone)]
pub struct UserRow {
    pub id: Uuid,
    pub email: String,
    pub name: String,
    pub password_hash: String,
    pub created_at: OffsetDateTime,
}

/// Name of the unique constraint on `users.email`, matched to report a
/// duplicate registration as a conflict.
pub const EMAIL_UNIQUE: &str = "users_email_key";

pub async fn insert(
    db: impl PgExecutor<'_>,
    email: &str,
    name: &str,
    password_hash: &str,
) -> sqlx::Result<UserRow> {
    sqlx::query_as!(
        UserRow,
        r#"
        insert into users (id, email, name, password_hash)
        values ($1, $2, $3, $4)
        returning id, email, name, password_hash, created_at
        "#,
        Uuid::now_v7(),
        email,
        name,
        password_hash,
    )
    .fetch_one(db)
    .await
}

pub async fn find_by_email(db: impl PgExecutor<'_>, email: &str) -> sqlx::Result<Option<UserRow>> {
    sqlx::query_as!(
        UserRow,
        r#"
        select id, email, name, password_hash, created_at
        from users
        where email = $1
        "#,
        email,
    )
    .fetch_optional(db)
    .await
}

pub async fn update_password(
    db: impl PgExecutor<'_>,
    user_id: Uuid,
    password_hash: &str,
) -> sqlx::Result<()> {
    sqlx::query!(
        "update users set password_hash = $2, updated_at = now() where id = $1",
        user_id,
        password_hash,
    )
    .execute(db)
    .await?;
    Ok(())
}
