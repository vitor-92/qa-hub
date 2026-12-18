//! QA documents and their Confluence sync state.

use serde_json::Value;
use sqlx::PgExecutor;
use time::OffsetDateTime;
use uuid::Uuid;

use crate::domain::document::{DocumentKind, DocumentSource};

#[derive(Debug, Clone)]
pub struct DocumentRow {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub project_id: Option<Uuid>,
    pub project_key: Option<String>,
    pub title: String,
    pub kind: DocumentKind,
    pub body: String,
    pub source: DocumentSource,
    pub source_meta: Option<Value>,
    pub version: i32,
    pub created_by: Option<Uuid>,
    pub created_by_name: Option<String>,
    pub updated_by: Option<Uuid>,
    pub updated_by_name: Option<String>,
    pub created_at: OffsetDateTime,
    pub updated_at: OffsetDateTime,
    pub confluence_page_id: Option<String>,
    pub confluence_space_id: Option<String>,
    pub confluence_page_url: Option<String>,
    pub published_version: Option<i32>,
    pub remote_version: Option<i32>,
    pub published_at: Option<OffsetDateTime>,
    pub published_by: Option<Uuid>,
    pub published_by_name: Option<String>,
    pub last_sync_error: Option<String>,
}

/// List filters; `None` matches everything.
#[derive(Debug, Default, Clone)]
pub struct DocumentFilter {
    pub kinds: Vec<DocumentKind>,
    pub project_id: Option<Uuid>,
}

pub async fn list(
    db: impl PgExecutor<'_>,
    workspace_id: Uuid,
    filter: &DocumentFilter,
) -> sqlx::Result<Vec<DocumentRow>> {
    sqlx::query_as!(
        DocumentRow,
        r#"
        select d.id, d.workspace_id, d.project_id, p.key as "project_key?", d.title,
               d.kind as "kind: DocumentKind", d.body, d.source as "source: DocumentSource",
               d.source_meta, d.version, d.created_by, cu.name as "created_by_name?",
               d.updated_by, uu.name as "updated_by_name?", d.created_at, d.updated_at,
               d.confluence_page_id, d.confluence_space_id, d.confluence_page_url,
               d.published_version, d.remote_version, d.published_at, d.published_by,
               pu.name as "published_by_name?", d.last_sync_error
        from documents d
        left join projects p on p.id = d.project_id
        left join users cu on cu.id = d.created_by
        left join users uu on uu.id = d.updated_by
        left join users pu on pu.id = d.published_by
        where d.workspace_id = $1
          and (cardinality($2::document_kind[]) = 0 or d.kind = any($2))
          and ($3::uuid is null or d.project_id = $3)
        order by d.updated_at desc, d.id desc
        "#,
        workspace_id,
        &filter.kinds as &[DocumentKind],
        filter.project_id,
    )
    .fetch_all(db)
    .await
}

pub async fn find(
    db: impl PgExecutor<'_>,
    workspace_id: Uuid,
    id: Uuid,
) -> sqlx::Result<Option<DocumentRow>> {
    sqlx::query_as!(
        DocumentRow,
        r#"
        select d.id, d.workspace_id, d.project_id, p.key as "project_key?", d.title,
               d.kind as "kind: DocumentKind", d.body, d.source as "source: DocumentSource",
               d.source_meta, d.version, d.created_by, cu.name as "created_by_name?",
               d.updated_by, uu.name as "updated_by_name?", d.created_at, d.updated_at,
               d.confluence_page_id, d.confluence_space_id, d.confluence_page_url,
               d.published_version, d.remote_version, d.published_at, d.published_by,
               pu.name as "published_by_name?", d.last_sync_error
        from documents d
        left join projects p on p.id = d.project_id
        left join users cu on cu.id = d.created_by
        left join users uu on uu.id = d.updated_by
        left join users pu on pu.id = d.published_by
        where d.workspace_id = $1 and d.id = $2
        "#,
        workspace_id,
        id,
    )
    .fetch_optional(db)
    .await
}

/// Locks the document's row for the rest of the transaction and returns its
/// version, or `None` when it does not exist.
pub async fn lock(
    db: impl PgExecutor<'_>,
    workspace_id: Uuid,
    id: Uuid,
) -> sqlx::Result<Option<i32>> {
    sqlx::query_scalar!(
        "select version from documents where workspace_id = $1 and id = $2 for update",
        workspace_id,
        id,
    )
    .fetch_optional(db)
    .await
}

#[derive(Debug)]
pub struct NewDocument<'a> {
    pub workspace_id: Uuid,
    pub project_id: Option<Uuid>,
    pub title: &'a str,
    pub kind: DocumentKind,
    pub body: &'a str,
    pub source: DocumentSource,
    pub source_meta: Option<Value>,
    pub created_by: Option<Uuid>,
    /// When it was written; `None` for now. Only the seed backdates.
    pub at: Option<OffsetDateTime>,
}

pub async fn insert(db: impl PgExecutor<'_>, new: NewDocument<'_>) -> sqlx::Result<Uuid> {
    let id = Uuid::now_v7();
    sqlx::query!(
        r#"
        insert into documents (
            id, workspace_id, project_id, title, kind, body, source, source_meta,
            created_by, updated_by, created_at, updated_at
        )
        values ($1, $2, $3, $4, $5, $6, $7, $8, $9, $9, coalesce($10, now()), coalesce($10, now()))
        "#,
        id,
        new.workspace_id,
        new.project_id,
        new.title,
        new.kind as DocumentKind,
        new.body,
        new.source as DocumentSource,
        new.source_meta,
        new.created_by,
        new.at,
    )
    .execute(db)
    .await?;
    Ok(id)
}

/// The editable fields of a document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocumentFields {
    pub project_id: Option<Uuid>,
    pub title: String,
    pub kind: DocumentKind,
    pub body: String,
}

/// Writes the fields as version `version + 1`. The caller holds the lock.
pub async fn update(
    db: impl PgExecutor<'_>,
    id: Uuid,
    version: i32,
    fields: &DocumentFields,
    updated_by: Uuid,
) -> sqlx::Result<i32> {
    sqlx::query_scalar!(
        r#"
        update documents
        set project_id = $3, title = $4, kind = $5, body = $6, version = $2 + 1,
            updated_by = $7, updated_at = now()
        where id = $1
        returning version
        "#,
        id,
        version,
        fields.project_id,
        fields.title,
        fields.kind as DocumentKind,
        fields.body,
        updated_by,
    )
    .fetch_one(db)
    .await
}

pub async fn delete(db: impl PgExecutor<'_>, id: Uuid) -> sqlx::Result<()> {
    sqlx::query!("delete from documents where id = $1", id)
        .execute(db)
        .await?;
    Ok(())
}

/// What a successful publish left in Confluence.
#[derive(Debug)]
pub struct Published<'a> {
    pub page_id: &'a str,
    pub space_id: &'a str,
    pub page_url: Option<&'a str>,
    pub published_version: i32,
    pub remote_version: i32,
    pub published_by: Uuid,
}

pub async fn record_published(
    db: impl PgExecutor<'_>,
    id: Uuid,
    published: Published<'_>,
) -> sqlx::Result<()> {
    sqlx::query!(
        r#"
        update documents
        set confluence_page_id = $2, confluence_space_id = $3,
            confluence_page_url = coalesce($4, confluence_page_url),
            published_version = $5, remote_version = $6, published_at = now(),
            published_by = $7, last_sync_error = null
        where id = $1
        "#,
        id,
        published.page_id,
        published.space_id,
        published.page_url,
        published.published_version,
        published.remote_version,
        published.published_by,
    )
    .execute(db)
    .await?;
    Ok(())
}

pub async fn record_sync_error(db: impl PgExecutor<'_>, id: Uuid, error: &str) -> sqlx::Result<()> {
    sqlx::query!(
        "update documents set last_sync_error = $2 where id = $1",
        id,
        error,
    )
    .execute(db)
    .await?;
    Ok(())
}
