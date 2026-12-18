//! Integration connections, per-project integration settings and the Jira
//! issues QA Hub created. Secrets arrive here already encrypted.

use sqlx::PgExecutor;
use time::OffsetDateTime;
use uuid::Uuid;

use crate::domain::integration::{ConnectionStatus, IntegrationKind, JiraIssuePurpose};

#[derive(Debug, Clone)]
pub struct ConnectionRow {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub kind: IntegrationKind,
    pub base_url: String,
    pub account_email: String,
    pub account_name: String,
    pub secret_ciphertext: Vec<u8>,
    pub key_version: i16,
    pub secret_hint: String,
    pub status: ConnectionStatus,
    pub last_checked_at: Option<OffsetDateTime>,
    pub last_check_error: Option<String>,
    pub created_by: Option<Uuid>,
    pub created_by_name: Option<String>,
    pub created_at: OffsetDateTime,
    pub updated_at: OffsetDateTime,
}

pub const CONNECTION_UNIQUE: &str = "integration_connections_workspace_kind_key";

pub async fn find_connection(
    db: impl PgExecutor<'_>,
    workspace_id: Uuid,
    kind: IntegrationKind,
) -> sqlx::Result<Option<ConnectionRow>> {
    sqlx::query_as!(
        ConnectionRow,
        r#"
        select c.id, c.workspace_id, c.kind as "kind: IntegrationKind", c.base_url,
               c.account_email, c.account_name, c.secret_ciphertext, c.key_version,
               c.secret_hint, c.status as "status: ConnectionStatus", c.last_checked_at,
               c.last_check_error, c.created_by, u.name as "created_by_name?",
               c.created_at, c.updated_at
        from integration_connections c
        left join users u on u.id = c.created_by
        where c.workspace_id = $1 and c.kind = $2
        "#,
        workspace_id,
        kind as IntegrationKind,
    )
    .fetch_optional(db)
    .await
}

/// A new connection. The id is chosen by the caller because it is part of
/// the secret's associated data.
#[derive(Debug)]
pub struct NewConnection<'a> {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub kind: IntegrationKind,
    pub base_url: &'a str,
    pub account_email: &'a str,
    pub account_name: &'a str,
    pub secret_ciphertext: &'a [u8],
    pub key_version: i16,
    pub secret_hint: &'a str,
    pub created_by: Uuid,
}

pub async fn insert_connection(
    db: impl PgExecutor<'_>,
    new: NewConnection<'_>,
) -> sqlx::Result<()> {
    sqlx::query!(
        r#"
        insert into integration_connections (
            id, workspace_id, kind, base_url, account_email, account_name,
            secret_ciphertext, key_version, secret_hint, status, last_checked_at, created_by
        )
        values ($1, $2, $3, $4, $5, $6, $7, $8, $9, 'connected', now(), $10)
        "#,
        new.id,
        new.workspace_id,
        new.kind as IntegrationKind,
        new.base_url,
        new.account_email,
        new.account_name,
        new.secret_ciphertext,
        new.key_version,
        new.secret_hint,
        new.created_by,
    )
    .execute(db)
    .await?;
    Ok(())
}

/// New credentials for a connection, already checked against Atlassian.
#[derive(Debug)]
pub struct ConnectionUpdate<'a> {
    pub base_url: &'a str,
    pub account_email: &'a str,
    pub account_name: &'a str,
    pub secret_ciphertext: &'a [u8],
    pub key_version: i16,
    pub secret_hint: &'a str,
}

pub async fn update_connection(
    db: impl PgExecutor<'_>,
    connection_id: Uuid,
    update: ConnectionUpdate<'_>,
) -> sqlx::Result<()> {
    sqlx::query!(
        r#"
        update integration_connections
        set base_url = $2, account_email = $3, account_name = $4, secret_ciphertext = $5,
            key_version = $6, secret_hint = $7, status = 'connected', last_checked_at = now(),
            last_check_error = null, updated_at = now()
        where id = $1
        "#,
        connection_id,
        update.base_url,
        update.account_email,
        update.account_name,
        update.secret_ciphertext,
        update.key_version,
        update.secret_hint,
    )
    .execute(db)
    .await?;
    Ok(())
}

/// Records the outcome of a check: `error` is `None` when it passed.
pub async fn record_check(
    db: impl PgExecutor<'_>,
    connection_id: Uuid,
    account_name: Option<&str>,
    error: Option<&str>,
) -> sqlx::Result<()> {
    let status = if error.is_none() {
        ConnectionStatus::Connected
    } else {
        ConnectionStatus::Failing
    };
    sqlx::query!(
        r#"
        update integration_connections
        set status = $2, last_checked_at = now(), last_check_error = $3,
            account_name = coalesce($4, account_name)
        where id = $1
        "#,
        connection_id,
        status as ConnectionStatus,
        error,
        account_name,
    )
    .execute(db)
    .await?;
    Ok(())
}

pub async fn delete_connection(db: impl PgExecutor<'_>, connection_id: Uuid) -> sqlx::Result<()> {
    sqlx::query!(
        "delete from integration_connections where id = $1",
        connection_id
    )
    .execute(db)
    .await?;
    Ok(())
}

/// Where a project files Jira issues and publishes Confluence pages.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ProjectSettingsRow {
    pub project_id: Uuid,
    pub jira_project_key: Option<String>,
    pub jira_bug_issue_type_id: Option<String>,
    pub jira_bug_issue_type_name: Option<String>,
    pub jira_test_issue_type_id: Option<String>,
    pub jira_test_issue_type_name: Option<String>,
    pub confluence_space_id: Option<String>,
    pub confluence_space_key: Option<String>,
    pub confluence_parent_page_id: Option<String>,
    pub updated_at: Option<OffsetDateTime>,
}

pub async fn project_settings(
    db: impl PgExecutor<'_>,
    project_id: Uuid,
) -> sqlx::Result<Option<ProjectSettingsRow>> {
    sqlx::query_as!(
        ProjectSettingsRow,
        r#"
        select project_id, jira_project_key, jira_bug_issue_type_id, jira_bug_issue_type_name,
               jira_test_issue_type_id, jira_test_issue_type_name, confluence_space_id,
               confluence_space_key, confluence_parent_page_id,
               updated_at as "updated_at?"
        from project_integration_settings
        where project_id = $1
        "#,
        project_id,
    )
    .fetch_optional(db)
    .await
}

pub async fn workspace_project_settings(
    db: impl PgExecutor<'_>,
    workspace_id: Uuid,
) -> sqlx::Result<Vec<ProjectSettingsRow>> {
    sqlx::query_as!(
        ProjectSettingsRow,
        r#"
        select project_id, jira_project_key, jira_bug_issue_type_id, jira_bug_issue_type_name,
               jira_test_issue_type_id, jira_test_issue_type_name, confluence_space_id,
               confluence_space_key, confluence_parent_page_id,
               updated_at as "updated_at?"
        from project_integration_settings
        where workspace_id = $1
        "#,
        workspace_id,
    )
    .fetch_all(db)
    .await
}

pub async fn upsert_project_settings(
    db: impl PgExecutor<'_>,
    workspace_id: Uuid,
    settings: &ProjectSettingsRow,
    updated_by: Uuid,
) -> sqlx::Result<()> {
    sqlx::query!(
        r#"
        insert into project_integration_settings (
            project_id, workspace_id, jira_project_key, jira_bug_issue_type_id,
            jira_bug_issue_type_name, jira_test_issue_type_id, jira_test_issue_type_name,
            confluence_space_id, confluence_space_key, confluence_parent_page_id, updated_by
        )
        values ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)
        on conflict (project_id) do update
        set jira_project_key = excluded.jira_project_key,
            jira_bug_issue_type_id = excluded.jira_bug_issue_type_id,
            jira_bug_issue_type_name = excluded.jira_bug_issue_type_name,
            jira_test_issue_type_id = excluded.jira_test_issue_type_id,
            jira_test_issue_type_name = excluded.jira_test_issue_type_name,
            confluence_space_id = excluded.confluence_space_id,
            confluence_space_key = excluded.confluence_space_key,
            confluence_parent_page_id = excluded.confluence_parent_page_id,
            updated_by = excluded.updated_by,
            updated_at = now()
        "#,
        settings.project_id,
        workspace_id,
        settings.jira_project_key,
        settings.jira_bug_issue_type_id,
        settings.jira_bug_issue_type_name,
        settings.jira_test_issue_type_id,
        settings.jira_test_issue_type_name,
        settings.confluence_space_id,
        settings.confluence_space_key,
        settings.confluence_parent_page_id,
        updated_by,
    )
    .execute(db)
    .await?;
    Ok(())
}

#[derive(Debug, Clone)]
pub struct CreatedIssueRow {
    pub issue_key: String,
    pub issue_url: String,
    pub created_at: OffsetDateTime,
}

/// A Jira issue QA Hub created.
#[derive(Debug)]
pub struct NewCreatedIssue<'a> {
    pub workspace_id: Uuid,
    pub project_id: Uuid,
    pub purpose: JiraIssuePurpose,
    pub issue_id: &'a str,
    pub issue_key: &'a str,
    pub issue_url: &'a str,
    pub execution_id: Option<Uuid>,
    pub run_id: Option<Uuid>,
    pub case_id: Option<Uuid>,
    pub created_by: Uuid,
}

pub async fn insert_created_issue(
    db: impl PgExecutor<'_>,
    new: NewCreatedIssue<'_>,
) -> sqlx::Result<()> {
    sqlx::query!(
        r#"
        insert into jira_issues_created (
            id, workspace_id, project_id, purpose, issue_id, issue_key, issue_url,
            execution_id, run_id, case_id, created_by
        )
        values ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)
        "#,
        Uuid::now_v7(),
        new.workspace_id,
        new.project_id,
        new.purpose as JiraIssuePurpose,
        new.issue_id,
        new.issue_key,
        new.issue_url,
        new.execution_id,
        new.run_id,
        new.case_id,
        new.created_by,
    )
    .execute(db)
    .await?;
    Ok(())
}

/// The bugs already filed for one attempt, newest first.
pub async fn bugs_of_run(
    db: impl PgExecutor<'_>,
    run_id: Uuid,
) -> sqlx::Result<Vec<CreatedIssueRow>> {
    sqlx::query_as!(
        CreatedIssueRow,
        r#"
        select issue_key, issue_url, created_at
        from jira_issues_created
        where run_id = $1 and purpose = 'bug'
        order by created_at desc
        "#,
        run_id,
    )
    .fetch_all(db)
    .await
}

/// The issues a case was pushed to, newest first.
pub async fn issues_of_case(
    db: impl PgExecutor<'_>,
    case_id: Uuid,
) -> sqlx::Result<Vec<CreatedIssueRow>> {
    sqlx::query_as!(
        CreatedIssueRow,
        r#"
        select issue_key, issue_url, created_at
        from jira_issues_created
        where case_id = $1 and purpose = 'test_case'
        order by created_at desc
        "#,
        case_id,
    )
    .fetch_all(db)
    .await
}
