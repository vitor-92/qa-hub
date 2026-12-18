//! Integrations with an Atlassian Cloud site: the workspace's connection,
//! per-project settings, and the Jira features built on them (bugs from
//! executions, issue links and statuses, test cases pushed to Jira).
//!
//! Workspace routes live under `/v1/workspaces/{workspace_id}/integrations`.
//! Seeing the connection needs `Permission::Read`; connecting, changing
//! settings and listing Jira projects or Confluence spaces needs
//! `Permission::ManageIntegrations`. Every route answers
//! `503 integrations_disabled` while the server has no encryption key.

pub mod connection;
pub mod jira;

use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use utoipa::{OpenApi, ToSchema};
use utoipa_axum::{router::OpenApiRouter, routes};
use uuid::Uuid;

use crate::{
    db::integrations::{ConnectionRow, ProjectSettingsRow},
    domain::integration::{ConnectionStatus, StatusCategory},
    http::test_cases::UserRef,
    integrations::CachedIssue,
    state::AppState,
};

pub(crate) const TAG: &str = "integrations";

#[derive(OpenApi)]
#[openapi(tags((
    name = TAG,
    description = "The workspace's Atlassian connection (Jira and Confluence), per-project settings, Jira bugs, issue links and statuses"
)))]
struct IntegrationsDoc;

/// The integration routes, merged into the API router as one block.
pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::with_openapi(IntegrationsDoc::openapi())
        .routes(routes!(connection::overview))
        .routes(routes!(
            connection::connect,
            connection::update,
            connection::disconnect
        ))
        .routes(routes!(connection::test))
        .routes(routes!(connection::jira_projects))
        .routes(routes!(connection::jira_issue_types))
        .routes(routes!(connection::confluence_spaces))
        .routes(routes!(connection::project_settings))
        .routes(routes!(jira::issue_statuses))
        .routes(routes!(jira::search_issues))
        .routes(routes!(jira::create_bug))
        .routes(routes!(jira::link_case_issue))
        .routes(routes!(jira::push_case))
}

/// `•••• 1234`, or only the dots when the secret is too short to show any.
fn masked(hint: &str) -> String {
    if hint.is_empty() {
        "••••".into()
    } else {
        format!("•••• {hint}")
    }
}

/// The workspace's Atlassian connection. The API token is never returned:
/// `token_hint` shows its last four characters at most.
#[derive(Debug, Serialize, ToSchema)]
pub struct AtlassianConnection {
    pub id: Uuid,
    #[schema(example = "https://acme.atlassian.net")]
    pub base_url: String,
    #[schema(example = "qa@acme.com")]
    pub account_email: String,
    /// The account's display name, from the last successful check.
    pub account_name: String,
    #[schema(example = "•••• 9f3a")]
    pub token_hint: String,
    pub status: ConnectionStatus,
    #[serde(with = "time::serde::rfc3339::option")]
    pub last_checked_at: Option<OffsetDateTime>,
    /// Why the last check failed; `null` when it passed.
    pub last_check_error: Option<String>,
    pub connected_by: Option<UserRef>,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    pub updated_at: OffsetDateTime,
}

impl From<ConnectionRow> for AtlassianConnection {
    fn from(row: ConnectionRow) -> Self {
        Self {
            id: row.id,
            base_url: row.base_url,
            account_email: row.account_email,
            account_name: row.account_name,
            token_hint: masked(&row.secret_hint),
            status: row.status,
            last_checked_at: row.last_checked_at,
            last_check_error: row.last_check_error,
            connected_by: UserRef::from_parts(row.created_by, row.created_by_name),
            created_at: row.created_at,
            updated_at: row.updated_at,
        }
    }
}

/// A Jira issue type chosen for a project.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct IssueTypeRef {
    #[schema(example = "10004")]
    pub id: String,
    #[schema(example = "Bug")]
    pub name: String,
}

/// A Confluence space chosen for a project.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct SpaceRef {
    #[schema(example = "98304")]
    pub id: String,
    #[schema(example = "QA")]
    pub key: String,
}

/// Where a project files Jira issues and publishes Confluence pages.
#[derive(Debug, Serialize, ToSchema)]
pub struct ProjectIntegrationSettings {
    pub project_id: Uuid,
    #[schema(example = "CHK")]
    pub project_key: String,
    pub project_name: String,
    /// The Jira project issues are created in.
    #[schema(example = "PAY")]
    pub jira_project_key: Option<String>,
    pub jira_bug_issue_type: Option<IssueTypeRef>,
    pub jira_test_issue_type: Option<IssueTypeRef>,
    pub confluence_space: Option<SpaceRef>,
    /// The page new documents are published under; `null` for the space root.
    pub confluence_parent_page_id: Option<String>,
    /// Bugs can be filed from this project's executions.
    pub jira_bugs_ready: bool,
    /// Test cases can be pushed to Jira.
    pub jira_tests_ready: bool,
    /// Documents of this project can be published.
    pub confluence_ready: bool,
}

impl ProjectIntegrationSettings {
    pub(crate) fn from_parts(
        project_id: Uuid,
        project_key: String,
        project_name: String,
        row: Option<ProjectSettingsRow>,
    ) -> Self {
        let row = row.unwrap_or_default();
        let pair = |id: Option<String>, name: Option<String>| match (id, name) {
            (Some(id), Some(name)) => Some(IssueTypeRef { id, name }),
            _ => None,
        };
        let jira_bug_issue_type = pair(row.jira_bug_issue_type_id, row.jira_bug_issue_type_name);
        let jira_test_issue_type = pair(row.jira_test_issue_type_id, row.jira_test_issue_type_name);
        let confluence_space = match (row.confluence_space_id, row.confluence_space_key) {
            (Some(id), key) => Some(SpaceRef {
                id,
                key: key.unwrap_or_default(),
            }),
            _ => None,
        };
        let has_project = row.jira_project_key.is_some();
        Self {
            project_id,
            project_key,
            project_name,
            jira_bugs_ready: has_project && jira_bug_issue_type.is_some(),
            jira_tests_ready: has_project && jira_test_issue_type.is_some(),
            confluence_ready: confluence_space.is_some(),
            jira_project_key: row.jira_project_key,
            jira_bug_issue_type,
            jira_test_issue_type,
            confluence_space,
            confluence_parent_page_id: row.confluence_parent_page_id,
        }
    }
}

/// The live state of a Jira issue, for status chips.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct JiraIssueStatus {
    #[schema(example = "PAY-123")]
    pub key: String,
    /// `false` when Jira has no such issue, or the account cannot see it;
    /// the other fields are then empty.
    pub found: bool,
    pub summary: String,
    /// The status name, e.g. `In Review`.
    #[schema(example = "In Progress")]
    pub status: String,
    /// Colors the chip: to do, in progress, done.
    pub category: StatusCategory,
    pub assignee: Option<String>,
    #[schema(example = "Bug")]
    pub issue_type: String,
    /// Where the issue opens in Jira.
    pub url: String,
}

impl JiraIssueStatus {
    pub(crate) fn from_cached(
        key: String,
        cached: Option<CachedIssue>,
        browse_url: String,
    ) -> Self {
        match cached {
            Some(issue) => Self {
                key,
                found: true,
                summary: issue.summary,
                status: issue.status,
                category: issue.category,
                assignee: issue.assignee,
                issue_type: issue.issue_type,
                url: issue.url,
            },
            None => Self {
                key,
                found: false,
                summary: String::new(),
                status: String::new(),
                category: StatusCategory::Unknown,
                assignee: None,
                issue_type: String::new(),
                url: browse_url,
            },
        }
    }
}

/// A Jira issue QA Hub created.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct JiraIssueRef {
    pub id: String,
    #[schema(example = "PAY-124")]
    pub key: String,
    pub url: String,
}
