//! Test cases, their steps, links and versions.
//!
//! The functions that write content ([`insert`], [`save_content`]) keep the
//! case row, its steps and links, and the version history in step: call them
//! inside a transaction, after locking the case with [`lock`] when updating.

use std::collections::HashMap;

use serde_json::Value;
use sqlx::{PgConnection, PgExecutor};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::domain::test_case::{
    Automation, CaseContent, CaseType, ChangeKind, Link, LinkKind, Priority, Source, Status, Step,
    case_key,
};

#[derive(Debug, Clone)]
pub struct CaseRow {
    pub id: Uuid,
    pub project_id: Uuid,
    pub number: i32,
    pub key: String,
    pub folder_id: Option<Uuid>,
    pub title: String,
    pub objective: String,
    pub preconditions: String,
    pub priority: Priority,
    pub status: Status,
    pub case_type: CaseType,
    pub automation: Automation,
    pub labels: Vec<String>,
    pub estimated_minutes: Option<i32>,
    pub owner_id: Option<Uuid>,
    pub owner_name: Option<String>,
    pub source: Source,
    pub source_meta: Option<Value>,
    pub version: i32,
    pub created_by: Option<Uuid>,
    pub created_by_name: Option<String>,
    pub updated_by: Option<Uuid>,
    pub updated_by_name: Option<String>,
    pub created_at: OffsetDateTime,
    pub updated_at: OffsetDateTime,
    pub archived_at: Option<OffsetDateTime>,
}

impl CaseRow {
    /// The case's content, given its steps and links.
    #[must_use]
    pub fn content(&self, steps: Vec<Step>, links: Vec<Link>) -> CaseContent {
        CaseContent {
            title: self.title.clone(),
            objective: self.objective.clone(),
            preconditions: self.preconditions.clone(),
            priority: self.priority,
            status: self.status,
            case_type: self.case_type,
            automation: self.automation,
            labels: self.labels.clone(),
            estimated_minutes: self.estimated_minutes,
            owner_id: self.owner_id,
            steps,
            links,
        }
    }
}

/// A row of the case list: no text bodies, steps or links.
#[derive(Debug, Clone)]
pub struct CaseSummaryRow {
    pub id: Uuid,
    pub key: String,
    pub title: String,
    pub folder_id: Option<Uuid>,
    pub priority: Priority,
    pub status: Status,
    pub case_type: CaseType,
    pub automation: Automation,
    pub labels: Vec<String>,
    pub owner_id: Option<Uuid>,
    pub owner_name: Option<String>,
    pub step_count: i64,
    pub source: Source,
    pub version: i32,
    pub updated_at: OffsetDateTime,
    pub archived_at: Option<OffsetDateTime>,
}

/// Which cases to list. Empty lists do not filter.
#[derive(Debug, Default, Clone)]
pub struct CaseFilter {
    /// `true` lists only archived cases, `false` only the others.
    pub archived: bool,
    /// Only cases in one of these folders; `None` for any folder.
    pub folder_ids: Option<Vec<Uuid>>,
    /// Only cases outside every folder.
    pub root_only: bool,
    pub statuses: Vec<String>,
    pub priorities: Vec<String>,
    pub types: Vec<String>,
    pub automations: Vec<String>,
    /// Cases with at least one of these labels.
    pub labels: Vec<String>,
    pub owner_id: Option<Uuid>,
    /// Text matched against the key and the title, ignoring case.
    pub search: Option<String>,
}

/// List order. `field` is one of `key`, `title`, `priority`, `status`,
/// `created_at` or `updated_at`; ties are broken by key.
#[derive(Debug, Clone, Copy)]
pub struct CaseSort {
    pub field: &'static str,
    pub ascending: bool,
}

fn like_pattern(search: Option<&str>) -> Option<String> {
    search.map(|text| {
        let escaped = text
            .replace('\\', "\\\\")
            .replace('%', "\\%")
            .replace('_', "\\_");
        format!("%{escaped}%")
    })
}

pub async fn list(
    db: impl PgExecutor<'_>,
    project_id: Uuid,
    filter: &CaseFilter,
    sort: CaseSort,
    limit: i64,
    offset: i64,
) -> sqlx::Result<Vec<CaseSummaryRow>> {
    sqlx::query_as!(
        CaseSummaryRow,
        r#"
        select c.id, c.key, c.title, c.folder_id,
               c.priority as "priority: Priority", c.status as "status: Status",
               c.type as "case_type: CaseType", c.automation as "automation: Automation",
               c.labels, c.owner_id, o.name as "owner_name?",
               (select count(*) from test_case_steps s where s.case_id = c.id) as "step_count!",
               c.source as "source: Source",
               c.version, c.updated_at, c.archived_at
        from test_cases c
        left join users o on o.id = c.owner_id
        where c.project_id = $1
          and (c.archived_at is not null) = $2
          and ($3::uuid[] is null or c.folder_id = any($3))
          and (not $4 or c.folder_id is null)
          and (cardinality($5::text[]) = 0 or c.status::text = any($5))
          and (cardinality($6::text[]) = 0 or c.priority::text = any($6))
          and (cardinality($7::text[]) = 0 or c.type::text = any($7))
          and (cardinality($8::text[]) = 0 or c.automation::text = any($8))
          and (cardinality($9::text[]) = 0 or c.labels && $9)
          and ($10::uuid is null or c.owner_id = $10)
          and ($11::text is null or c.key ilike $11 or c.title ilike $11)
        order by
            case when $12::text = 'key' and $13 then c.number end asc,
            case when $12 = 'key' and not $13 then c.number end desc,
            case when $12 = 'title' and $13 then lower(c.title) end asc,
            case when $12 = 'title' and not $13 then lower(c.title) end desc,
            case when $12 = 'priority' and $13 then c.priority end asc,
            case when $12 = 'priority' and not $13 then c.priority end desc,
            case when $12 = 'status' and $13 then c.status end asc,
            case when $12 = 'status' and not $13 then c.status end desc,
            case when $12 = 'created_at' and $13 then c.created_at end asc,
            case when $12 = 'created_at' and not $13 then c.created_at end desc,
            case when $12 = 'updated_at' and $13 then c.updated_at end asc,
            case when $12 = 'updated_at' and not $13 then c.updated_at end desc,
            c.number
        limit $14 offset $15
        "#,
        project_id,
        filter.archived,
        filter.folder_ids.as_deref(),
        filter.root_only,
        &filter.statuses,
        &filter.priorities,
        &filter.types,
        &filter.automations,
        &filter.labels,
        filter.owner_id,
        like_pattern(filter.search.as_deref()),
        sort.field,
        sort.ascending,
        limit,
        offset,
    )
    .fetch_all(db)
    .await
}

/// How many cases [`list`] would return without paging.
pub async fn count(
    db: impl PgExecutor<'_>,
    project_id: Uuid,
    filter: &CaseFilter,
) -> sqlx::Result<i64> {
    sqlx::query_scalar!(
        r#"
        select count(*) as "count!"
        from test_cases c
        where c.project_id = $1
          and (c.archived_at is not null) = $2
          and ($3::uuid[] is null or c.folder_id = any($3))
          and (not $4 or c.folder_id is null)
          and (cardinality($5::text[]) = 0 or c.status::text = any($5))
          and (cardinality($6::text[]) = 0 or c.priority::text = any($6))
          and (cardinality($7::text[]) = 0 or c.type::text = any($7))
          and (cardinality($8::text[]) = 0 or c.automation::text = any($8))
          and (cardinality($9::text[]) = 0 or c.labels && $9)
          and ($10::uuid is null or c.owner_id = $10)
          and ($11::text is null or c.key ilike $11 or c.title ilike $11)
        "#,
        project_id,
        filter.archived,
        filter.folder_ids.as_deref(),
        filter.root_only,
        &filter.statuses,
        &filter.priorities,
        &filter.types,
        &filter.automations,
        &filter.labels,
        filter.owner_id,
        like_pattern(filter.search.as_deref()),
    )
    .fetch_one(db)
    .await
}

/// Full rows of the given cases, in no particular order.
pub async fn find_many(
    db: impl PgExecutor<'_>,
    project_id: Uuid,
    ids: &[Uuid],
) -> sqlx::Result<Vec<CaseRow>> {
    sqlx::query_as!(
        CaseRow,
        r#"
        select c.id, c.project_id, c.number, c.key, c.folder_id, c.title, c.objective,
               c.preconditions,
               c.priority as "priority: Priority", c.status as "status: Status",
               c.type as "case_type: CaseType", c.automation as "automation: Automation",
               c.labels, c.estimated_minutes, c.owner_id, o.name as "owner_name?",
               c.source as "source: Source", c.source_meta, c.version,
               c.created_by, cb.name as "created_by_name?",
               c.updated_by, ub.name as "updated_by_name?",
               c.created_at, c.updated_at, c.archived_at
        from test_cases c
        left join users o on o.id = c.owner_id
        left join users cb on cb.id = c.created_by
        left join users ub on ub.id = c.updated_by
        where c.project_id = $1 and c.id = any($2)
        "#,
        project_id,
        ids,
    )
    .fetch_all(db)
    .await
}

pub async fn find(
    db: impl PgExecutor<'_>,
    project_id: Uuid,
    case_id: Uuid,
) -> sqlx::Result<Option<CaseRow>> {
    Ok(find_many(db, project_id, &[case_id]).await?.pop())
}

/// The id of the case with this key in the project.
pub async fn find_id_by_key(
    db: impl PgExecutor<'_>,
    project_id: Uuid,
    key: &str,
) -> sqlx::Result<Option<Uuid>> {
    sqlx::query_scalar!(
        "select id from test_cases where project_id = $1 and key = $2",
        project_id,
        key,
    )
    .fetch_optional(db)
    .await
}

/// Ids of the cases with these keys, by key.
pub async fn ids_by_key(
    db: impl PgExecutor<'_>,
    project_id: Uuid,
    keys: &[String],
) -> sqlx::Result<HashMap<String, Uuid>> {
    let rows = sqlx::query!(
        "select id, key from test_cases where project_id = $1 and key = any($2)",
        project_id,
        keys,
    )
    .fetch_all(db)
    .await?;
    Ok(rows.into_iter().map(|row| (row.key, row.id)).collect())
}

/// Locks the cases for the rest of the transaction, in id order so that two
/// bulk edits cannot deadlock. Returns the ids that exist in the project.
pub async fn lock(
    db: impl PgExecutor<'_>,
    project_id: Uuid,
    ids: &[Uuid],
) -> sqlx::Result<Vec<Uuid>> {
    sqlx::query_scalar!(
        r#"
        select id from test_cases
        where project_id = $1 and id = any($2)
        order by id
        for update
        "#,
        project_id,
        ids,
    )
    .fetch_all(db)
    .await
}

pub async fn steps(db: impl PgExecutor<'_>, case_id: Uuid) -> sqlx::Result<Vec<Step>> {
    sqlx::query_as!(
        Step,
        r#"
        select action, test_data, expected_result
        from test_case_steps where case_id = $1 order by position
        "#,
        case_id,
    )
    .fetch_all(db)
    .await
}

pub async fn links(db: impl PgExecutor<'_>, case_id: Uuid) -> sqlx::Result<Vec<Link>> {
    sqlx::query_as!(
        Link,
        r#"
        select kind as "kind: LinkKind", ref as reference, title
        from test_case_links where case_id = $1 order by position
        "#,
        case_id,
    )
    .fetch_all(db)
    .await
}

/// Steps of many cases, by case id, in order.
pub async fn steps_of_many(
    db: impl PgExecutor<'_>,
    ids: &[Uuid],
) -> sqlx::Result<HashMap<Uuid, Vec<Step>>> {
    let rows = sqlx::query!(
        r#"
        select case_id, action, test_data, expected_result
        from test_case_steps where case_id = any($1) order by case_id, position
        "#,
        ids,
    )
    .fetch_all(db)
    .await?;
    let mut steps: HashMap<Uuid, Vec<Step>> = HashMap::new();
    for row in rows {
        steps.entry(row.case_id).or_default().push(Step {
            action: row.action,
            test_data: row.test_data,
            expected_result: row.expected_result,
        });
    }
    Ok(steps)
}

/// Links of many cases, by case id, in order.
pub async fn links_of_many(
    db: impl PgExecutor<'_>,
    ids: &[Uuid],
) -> sqlx::Result<HashMap<Uuid, Vec<Link>>> {
    let rows = sqlx::query!(
        r#"
        select case_id, kind as "kind: LinkKind", ref as reference, title
        from test_case_links where case_id = any($1) order by case_id, position
        "#,
        ids,
    )
    .fetch_all(db)
    .await?;
    let mut links: HashMap<Uuid, Vec<Link>> = HashMap::new();
    for row in rows {
        links.entry(row.case_id).or_default().push(Link {
            kind: row.kind,
            reference: row.reference,
            title: row.title,
        });
    }
    Ok(links)
}

/// Reserves `count` consecutive case numbers in the project and returns the
/// first. The counter row is created on first use and stays locked until the
/// transaction ends, so concurrent creates queue instead of colliding.
pub async fn allocate_numbers(
    db: impl PgExecutor<'_>,
    project_id: Uuid,
    count: i32,
) -> sqlx::Result<i32> {
    sqlx::query_scalar!(
        r#"
        insert into test_case_counters as counter (project_id, next_number)
        values ($1, 1 + $2)
        on conflict (project_id)
            do update set next_number = counter.next_number + $2
        returning next_number - $2 as "first!"
        "#,
        project_id,
        count,
    )
    .fetch_one(db)
    .await
}

/// A case to create.
#[derive(Debug)]
pub struct NewCase<'a> {
    pub project_id: Uuid,
    pub project_key: &'a str,
    /// From [`allocate_numbers`].
    pub number: i32,
    pub folder_id: Option<Uuid>,
    pub content: &'a CaseContent,
    pub source: Source,
    pub source_meta: Option<Value>,
    /// Recorded on version 1: `created` or `imported`.
    pub change: ChangeKind,
    pub actor_id: Option<Uuid>,
    /// When it happened; `None` for now. Only the seed backdates.
    pub at: Option<OffsetDateTime>,
}

/// Creates a case at version 1 with its steps, links and first snapshot.
/// Returns its id and key.
pub async fn insert(conn: &mut PgConnection, case: NewCase<'_>) -> sqlx::Result<(Uuid, String)> {
    let id = Uuid::now_v7();
    let key = case_key(case.project_key, case.number);
    let content = case.content;

    sqlx::query!(
        r#"
        insert into test_cases (
            id, project_id, number, key, folder_id, title, objective, preconditions,
            priority, status, type, automation, labels, estimated_minutes, owner_id,
            source, source_meta, version, created_by, updated_by, created_at, updated_at
        )
        values ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17, 1, $18, $18,
                coalesce($19, now()), coalesce($19, now()))
        "#,
        id,
        case.project_id,
        case.number,
        key,
        case.folder_id,
        content.title,
        content.objective,
        content.preconditions,
        content.priority as Priority,
        content.status as Status,
        content.case_type as CaseType,
        content.automation as Automation,
        &content.labels,
        content.estimated_minutes,
        content.owner_id,
        case.source as Source,
        case.source_meta,
        case.actor_id,
        case.at,
    )
    .execute(&mut *conn)
    .await?;

    replace_steps(&mut *conn, id, &content.steps).await?;
    replace_links(&mut *conn, id, &content.links).await?;
    insert_version(
        &mut *conn,
        id,
        1,
        content,
        VersionMeta {
            change: case.change,
            restored_from: None,
            author_id: case.actor_id,
            at: case.at,
        },
    )
    .await?;
    Ok((id, key))
}

/// Why and by whom a version is written.
#[derive(Debug, Clone, Copy)]
pub struct VersionMeta {
    pub change: ChangeKind,
    /// For [`ChangeKind::Restored`], the version brought back.
    pub restored_from: Option<i32>,
    pub author_id: Option<Uuid>,
    /// When it happened; `None` for now. Only the seed backdates.
    pub at: Option<OffsetDateTime>,
}

impl VersionMeta {
    /// A change made now by `author_id`.
    #[must_use]
    pub const fn now(change: ChangeKind, author_id: Uuid) -> Self {
        Self {
            change,
            restored_from: None,
            author_id: Some(author_id),
            at: None,
        }
    }
}

/// Writes `next` as version `current_version + 1`. The caller has locked the
/// case and checked that `next` differs from `current`.
pub async fn save_content(
    conn: &mut PgConnection,
    case_id: Uuid,
    current_version: i32,
    current: &CaseContent,
    next: &CaseContent,
    meta: VersionMeta,
) -> sqlx::Result<i32> {
    let version = current_version + 1;
    sqlx::query!(
        r#"
        update test_cases
        set title = $2, objective = $3, preconditions = $4, priority = $5, status = $6,
            type = $7, automation = $8, labels = $9, estimated_minutes = $10, owner_id = $11,
            version = $12, updated_by = $13, updated_at = coalesce($14, now())
        where id = $1
        "#,
        case_id,
        next.title,
        next.objective,
        next.preconditions,
        next.priority as Priority,
        next.status as Status,
        next.case_type as CaseType,
        next.automation as Automation,
        &next.labels,
        next.estimated_minutes,
        next.owner_id,
        version,
        meta.author_id,
        meta.at,
    )
    .execute(&mut *conn)
    .await?;

    if next.steps != current.steps {
        replace_steps(&mut *conn, case_id, &next.steps).await?;
    }
    if next.links != current.links {
        replace_links(&mut *conn, case_id, &next.links).await?;
    }
    insert_version(&mut *conn, case_id, version, next, meta).await?;
    Ok(version)
}

async fn replace_steps(conn: &mut PgConnection, case_id: Uuid, steps: &[Step]) -> sqlx::Result<()> {
    sqlx::query!("delete from test_case_steps where case_id = $1", case_id)
        .execute(&mut *conn)
        .await?;
    if steps.is_empty() {
        return Ok(());
    }

    let ids: Vec<Uuid> = steps.iter().map(|_| Uuid::now_v7()).collect();
    let positions: Vec<i32> = (1..).take(steps.len()).collect();
    let actions: Vec<&str> = steps.iter().map(|s| s.action.as_str()).collect();
    let data: Vec<&str> = steps.iter().map(|s| s.test_data.as_str()).collect();
    let expected: Vec<&str> = steps.iter().map(|s| s.expected_result.as_str()).collect();
    sqlx::query!(
        r#"
        insert into test_case_steps (id, case_id, position, action, test_data, expected_result)
        select u.id, $1, u.position, u.action, u.test_data, u.expected_result
        from unnest($2::uuid[], $3::int[], $4::text[], $5::text[], $6::text[])
            as u (id, position, action, test_data, expected_result)
        "#,
        case_id,
        &ids,
        &positions,
        &actions as &[&str],
        &data as &[&str],
        &expected as &[&str],
    )
    .execute(&mut *conn)
    .await?;
    Ok(())
}

async fn replace_links(conn: &mut PgConnection, case_id: Uuid, links: &[Link]) -> sqlx::Result<()> {
    sqlx::query!("delete from test_case_links where case_id = $1", case_id)
        .execute(&mut *conn)
        .await?;
    if links.is_empty() {
        return Ok(());
    }

    let ids: Vec<Uuid> = links.iter().map(|_| Uuid::now_v7()).collect();
    let positions: Vec<i32> = (1..).take(links.len()).collect();
    let kinds: Vec<&str> = links.iter().map(|l| l.kind.as_str()).collect();
    let refs: Vec<&str> = links.iter().map(|l| l.reference.as_str()).collect();
    let titles: Vec<&str> = links.iter().map(|l| l.title.as_str()).collect();
    sqlx::query!(
        r#"
        insert into test_case_links (id, case_id, position, kind, ref, title)
        select u.id, $1, u.position, u.kind::test_link_kind, u.ref, u.title
        from unnest($2::uuid[], $3::int[], $4::text[], $5::text[], $6::text[])
            as u (id, position, kind, ref, title)
        "#,
        case_id,
        &ids,
        &positions,
        &kinds as &[&str],
        &refs as &[&str],
        &titles as &[&str],
    )
    .execute(&mut *conn)
    .await?;
    Ok(())
}

async fn insert_version(
    db: impl PgExecutor<'_>,
    case_id: Uuid,
    version: i32,
    content: &CaseContent,
    meta: VersionMeta,
) -> sqlx::Result<()> {
    let snapshot = serde_json::to_value(content).map_err(|e| sqlx::Error::Encode(e.into()))?;
    sqlx::query!(
        r#"
        insert into test_case_versions
            (case_id, version, snapshot, change, restored_from, author_id, created_at)
        values ($1, $2, $3, $4, $5, $6, coalesce($7, now()))
        "#,
        case_id,
        version,
        snapshot,
        meta.change as ChangeKind,
        meta.restored_from,
        meta.author_id,
        meta.at,
    )
    .execute(db)
    .await?;
    Ok(())
}

/// Files the given cases in `folder_id` (`None` for the root). Returns how
/// many actually moved.
pub async fn set_folder(
    db: impl PgExecutor<'_>,
    project_id: Uuid,
    ids: &[Uuid],
    folder_id: Option<Uuid>,
    actor_id: Uuid,
) -> sqlx::Result<u64> {
    let result = sqlx::query!(
        r#"
        update test_cases
        set folder_id = $3, updated_by = $4, updated_at = now()
        where project_id = $1 and id = any($2) and folder_id is distinct from $3
        "#,
        project_id,
        ids,
        folder_id,
        actor_id,
    )
    .execute(db)
    .await?;
    Ok(result.rows_affected())
}

/// Archives or restores a case. Archiving an archived case keeps its date.
pub async fn set_archived(
    db: impl PgExecutor<'_>,
    project_id: Uuid,
    case_id: Uuid,
    archived: bool,
    actor_id: Uuid,
) -> sqlx::Result<()> {
    sqlx::query!(
        r#"
        update test_cases
        set archived_at = case when $3 then coalesce(archived_at, now()) else null end,
            updated_by = $4, updated_at = now()
        where project_id = $1 and id = $2
        "#,
        project_id,
        case_id,
        archived,
        actor_id,
    )
    .execute(db)
    .await?;
    Ok(())
}

#[derive(Debug, Clone)]
pub struct VersionRow {
    pub version: i32,
    pub change: ChangeKind,
    pub restored_from: Option<i32>,
    pub author_id: Option<Uuid>,
    pub author_name: Option<String>,
    pub created_at: OffsetDateTime,
}

/// Every version of a case, newest first.
pub async fn versions(db: impl PgExecutor<'_>, case_id: Uuid) -> sqlx::Result<Vec<VersionRow>> {
    sqlx::query_as!(
        VersionRow,
        r#"
        select v.version, v.change as "change: ChangeKind", v.restored_from, v.author_id,
               u.name as "author_name?", v.created_at
        from test_case_versions v
        left join users u on u.id = v.author_id
        where v.case_id = $1
        order by v.version desc
        "#,
        case_id,
    )
    .fetch_all(db)
    .await
}

/// One version with its snapshot.
pub async fn version(
    db: impl PgExecutor<'_>,
    case_id: Uuid,
    version: i32,
) -> sqlx::Result<Option<(VersionRow, Value)>> {
    let row = sqlx::query!(
        r#"
        select v.version, v.change as "change: ChangeKind", v.restored_from, v.author_id,
               u.name as "author_name?", v.created_at, v.snapshot
        from test_case_versions v
        left join users u on u.id = v.author_id
        where v.case_id = $1 and v.version = $2
        "#,
        case_id,
        version,
    )
    .fetch_optional(db)
    .await?;
    Ok(row.map(|row| {
        (
            VersionRow {
                version: row.version,
                change: row.change,
                restored_from: row.restored_from,
                author_id: row.author_id,
                author_name: row.author_name,
                created_at: row.created_at,
            },
            row.snapshot,
        )
    }))
}

/// Test cases that are not archived, in the workspace's active projects.
pub async fn count_active_in_workspace(
    db: impl PgExecutor<'_>,
    workspace_id: Uuid,
) -> sqlx::Result<i64> {
    sqlx::query_scalar!(
        r#"
        select count(*) as "count!"
        from test_cases c
        join projects p on p.id = c.project_id
        where p.workspace_id = $1 and p.archived_at is null and c.archived_at is null
        "#,
        workspace_id,
    )
    .fetch_one(db)
    .await
}

/// Whether the project has any test case, archived or not.
pub async fn project_has_cases(db: impl PgExecutor<'_>, project_id: Uuid) -> sqlx::Result<bool> {
    sqlx::query_scalar!(
        r#"select exists(select 1 from test_cases where project_id = $1) as "exists!""#,
        project_id,
    )
    .fetch_one(db)
    .await
}
