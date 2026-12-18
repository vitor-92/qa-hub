use serde_json::Value;
use sqlx::PgExecutor;
use uuid::Uuid;

/// One audit entry. Pass the open transaction as `db` so the entry commits or
/// rolls back together with the change it records.
#[derive(Debug)]
pub struct AuditEntry<'a> {
    pub workspace_id: Uuid,
    pub actor_id: Uuid,
    /// Dotted verb such as `project.created`.
    pub action: &'a str,
    pub entity_type: &'a str,
    pub entity_id: Uuid,
    pub metadata: Value,
}

pub async fn record(db: impl PgExecutor<'_>, entry: AuditEntry<'_>) -> sqlx::Result<()> {
    sqlx::query!(
        r#"
        insert into audit_log (id, workspace_id, actor_id, action, entity_type, entity_id, metadata)
        values ($1, $2, $3, $4, $5, $6, $7)
        "#,
        Uuid::now_v7(),
        entry.workspace_id,
        entry.actor_id,
        entry.action,
        entry.entity_type,
        entry.entity_id,
        entry.metadata,
    )
    .execute(db)
    .await?;
    Ok(())
}
