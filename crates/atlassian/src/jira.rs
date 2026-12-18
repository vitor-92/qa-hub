//! Jira Cloud REST API v3.

use reqwest::Method;
use reqwest::multipart::{Form, Part};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::adf::Adf;
use crate::client::{AtlassianClient, decode};
use crate::error::{Error, Result};

/// Safety net for paginated listings, so a misbehaving server cannot keep a
/// caller looping forever.
const MAX_PAGES: usize = 200;

/// Jira operations. Get one from [`AtlassianClient::jira`].
#[derive(Clone, Copy, Debug)]
pub struct Jira<'a> {
    client: &'a AtlassianClient,
}

/// The account behind the API token.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct JiraUser {
    pub account_id: String,
    pub display_name: String,
    /// Hidden when the user's profile visibility settings say so.
    #[serde(default)]
    pub email_address: Option<String>,
    #[serde(default)]
    pub active: bool,
    #[serde(default)]
    pub time_zone: Option<String>,
}

/// A Jira project.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Project {
    pub id: String,
    pub key: String,
    pub name: String,
    /// `software`, `service_desk` or `business`.
    #[serde(default)]
    pub project_type_key: Option<String>,
    /// `true` for team-managed projects.
    #[serde(default)]
    pub simplified: Option<bool>,
}

/// An issue type available for creating issues in a project.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IssueType {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub subtask: bool,
    #[serde(default)]
    pub hierarchy_level: Option<i32>,
}

/// An issue type or priority, by id or by name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum IdOrName {
    Id(String),
    Name(String),
}

impl IdOrName {
    fn to_json(&self) -> Value {
        match self {
            Self::Id(id) => json!({ "id": id }),
            Self::Name(name) => json!({ "name": name }),
        }
    }
}

/// A new issue.
#[derive(Clone, Debug, PartialEq)]
pub struct CreateIssue {
    pub project_key: String,
    pub issue_type: IdOrName,
    pub summary: String,
    pub description: Adf,
    pub labels: Vec<String>,
    pub priority: Option<IdOrName>,
    /// Further fields by id, e.g. `{"customfield_10020": 42}`, merged into
    /// `fields`. The typed fields above win over a duplicate key here.
    pub extra_fields: Map<String, Value>,
}

/// The issue Jira created.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct CreatedIssue {
    pub id: String,
    pub key: String,
    /// The browser URL, `<site>/browse/<key>`.
    pub url: String,
}

/// The broad state of a status, which is stable across workflows.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub enum StatusCategory {
    ToDo,
    InProgress,
    Done,
    /// A category key this client does not know, kept verbatim.
    Other(String),
}

impl StatusCategory {
    fn from_key(key: &str) -> Self {
        match key {
            "new" => Self::ToDo,
            "indeterminate" => Self::InProgress,
            "done" => Self::Done,
            other => Self::Other(other.to_owned()),
        }
    }
}

/// An issue status.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Status {
    pub name: String,
    pub category: StatusCategory,
}

/// The parts of an issue QA Hub shows next to a linked case or execution.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Issue {
    pub id: String,
    pub key: String,
    pub summary: String,
    pub status: Status,
    pub issue_type: String,
    pub priority: Option<String>,
    pub assignee: Option<String>,
    pub url: String,
}

/// Which page of search results to fetch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PageRequest {
    /// `None` for the first page, then the previous page's
    /// [`SearchPage::next_page_token`].
    pub token: Option<String>,
    /// Issues per page; Jira caps it (5000 for ids only, fewer with fields).
    pub max_results: u32,
}

impl Default for PageRequest {
    fn default() -> Self {
        Self {
            token: None,
            max_results: 50,
        }
    }
}

impl PageRequest {
    /// The page after the one that returned `token`.
    pub fn next(token: impl Into<String>) -> Self {
        Self {
            token: Some(token.into()),
            ..Self::default()
        }
    }
}

/// An issue in search results, with the requested fields as raw JSON.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
pub struct SearchIssue {
    pub id: String,
    pub key: String,
    #[serde(default)]
    pub fields: Map<String, Value>,
}

/// One page of search results.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct SearchPage {
    pub issues: Vec<SearchIssue>,
    /// `None` on the last page.
    pub next_page_token: Option<String>,
}

/// An uploaded attachment.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Attachment {
    pub id: String,
    pub filename: String,
    #[serde(default)]
    pub size: u64,
    #[serde(default)]
    pub mime_type: Option<String>,
    /// Download URL.
    #[serde(default)]
    pub content: Option<String>,
}

/// A remote link on an issue.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct RemoteLink {
    pub id: u64,
}

/// A comment on an issue.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Comment {
    pub id: String,
}

/// A workflow transition available from an issue's current status.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Transition {
    pub id: String,
    pub name: String,
    pub to: Status,
}

// Wire shapes, kept private so the public types stay flat.

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ProjectPage {
    #[serde(default)]
    values: Vec<Project>,
    #[serde(default)]
    is_last: Option<bool>,
}

#[derive(Deserialize)]
struct IssueTypePage {
    #[serde(default, alias = "values", rename = "issueTypes")]
    issue_types: Vec<IssueType>,
    #[serde(default, rename = "startAt")]
    start_at: u64,
    #[serde(default)]
    total: Option<u64>,
}

#[derive(Deserialize)]
struct CreatedIssueWire {
    id: String,
    key: String,
}

#[derive(Deserialize)]
struct Named {
    name: String,
}

#[derive(Deserialize)]
struct DisplayNamed {
    #[serde(rename = "displayName")]
    display_name: String,
}

#[derive(Deserialize)]
struct CategoryWire {
    key: String,
}

#[derive(Deserialize)]
struct StatusWire {
    name: String,
    #[serde(rename = "statusCategory")]
    status_category: Option<CategoryWire>,
}

impl From<StatusWire> for Status {
    fn from(wire: StatusWire) -> Self {
        Self {
            name: wire.name,
            category: wire
                .status_category
                .map(|c| StatusCategory::from_key(&c.key))
                .unwrap_or_else(|| StatusCategory::Other(String::new())),
        }
    }
}

#[derive(Deserialize)]
struct IssueFieldsWire {
    #[serde(default)]
    summary: String,
    status: StatusWire,
    issuetype: Named,
    #[serde(default)]
    priority: Option<Named>,
    #[serde(default)]
    assignee: Option<DisplayNamed>,
}

#[derive(Deserialize)]
struct IssueWire {
    id: String,
    key: String,
    fields: IssueFieldsWire,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SearchWire {
    #[serde(default)]
    issues: Vec<SearchIssue>,
    #[serde(default)]
    next_page_token: Option<String>,
    #[serde(default)]
    is_last: Option<bool>,
}

#[derive(Deserialize)]
struct CommentWire {
    id: String,
}

#[derive(Deserialize)]
struct TransitionsWire {
    #[serde(default)]
    transitions: Vec<TransitionWire>,
}

#[derive(Deserialize)]
struct TransitionWire {
    id: String,
    name: String,
    to: StatusWire,
}

impl<'a> Jira<'a> {
    pub(crate) fn new(client: &'a AtlassianClient) -> Self {
        Self { client }
    }

    fn api(&self, rest: &[&str]) -> Result<url::Url> {
        let mut segments = vec!["rest", "api", "3"];
        segments.extend_from_slice(rest);
        self.client.url(&segments)
    }

    /// The browser URL of an issue.
    pub fn browse_url(&self, key: &str) -> String {
        match self.client.url(&["browse", key]) {
            Ok(url) => url.to_string(),
            Err(_) => self.client.site().base_url().to_string(),
        }
    }

    /// `GET /rest/api/3/myself`: the account behind the token. Use it as the
    /// connection test.
    pub async fn myself(&self) -> Result<JiraUser> {
        self.client.get_json(self.api(&["myself"])?).await
    }

    /// `GET /rest/api/3/project/search`, following every page.
    pub async fn list_projects(&self) -> Result<Vec<Project>> {
        let mut projects = Vec::new();
        for _ in 0..MAX_PAGES {
            let mut url = self.api(&["project", "search"])?;
            url.query_pairs_mut()
                .append_pair("startAt", &projects.len().to_string())
                .append_pair("maxResults", "50")
                .append_pair("orderBy", "key");
            let page: ProjectPage = self.client.get_json(url).await?;
            let done = page.values.is_empty() || page.is_last.unwrap_or(true);
            projects.extend(page.values);
            if done {
                break;
            }
        }
        Ok(projects)
    }

    /// `GET /rest/api/3/issue/createmeta/{project}/issuetypes`: the issue
    /// types a project accepts, following every page. `project` is a key or
    /// an id.
    pub async fn issue_types(&self, project: &str) -> Result<Vec<IssueType>> {
        let mut types = Vec::new();
        for _ in 0..MAX_PAGES {
            let mut url = self.api(&["issue", "createmeta", project, "issuetypes"])?;
            url.query_pairs_mut()
                .append_pair("startAt", &types.len().to_string())
                .append_pair("maxResults", "50");
            let page: IssueTypePage = self.client.get_json(url).await?;
            let received = page.issue_types.len() as u64;
            types.extend(page.issue_types);
            let total = page.total.unwrap_or(0);
            if received == 0 || page.start_at + received >= total {
                break;
            }
        }
        Ok(types)
    }

    /// `POST /rest/api/3/issue`.
    pub async fn create_issue(&self, issue: &CreateIssue) -> Result<CreatedIssue> {
        if issue.summary.trim().is_empty() {
            return Err(Error::InvalidInput("the summary is empty".into()));
        }
        let mut fields = issue.extra_fields.clone();
        fields.insert("project".into(), json!({ "key": issue.project_key }));
        fields.insert("issuetype".into(), issue.issue_type.to_json());
        fields.insert("summary".into(), Value::String(issue.summary.clone()));
        fields.insert("description".into(), issue.description.to_value());
        if !issue.labels.is_empty() {
            fields.insert("labels".into(), json!(issue.labels));
        }
        if let Some(priority) = &issue.priority {
            fields.insert("priority".into(), priority.to_json());
        }
        let body = json!({ "fields": fields });
        let created: CreatedIssueWire = self
            .client
            .send_json(Method::POST, self.api(&["issue"])?, &body)
            .await?;
        Ok(CreatedIssue {
            url: self.browse_url(&created.key),
            id: created.id,
            key: created.key,
        })
    }

    /// `GET /rest/api/3/issue/{key}` with only the fields [`Issue`] needs.
    pub async fn get_issue(&self, key: &str) -> Result<Issue> {
        let mut url = self.api(&["issue", key])?;
        url.query_pairs_mut()
            .append_pair("fields", "summary,status,issuetype,priority,assignee");
        let wire: IssueWire = self.client.get_json(url).await?;
        Ok(Issue {
            url: self.browse_url(&wire.key),
            id: wire.id,
            key: wire.key,
            summary: wire.fields.summary,
            status: wire.fields.status.into(),
            issue_type: wire.fields.issuetype.name,
            priority: wire.fields.priority.map(|p| p.name),
            assignee: wire.fields.assignee.map(|a| a.display_name),
        })
    }

    /// `POST /rest/api/3/search/jql`, the enhanced search that replaced
    /// `/search` in 2025. Pages are chained with `nextPageToken`; there is no
    /// total count.
    pub async fn search_issues(
        &self,
        jql: &str,
        fields: &[&str],
        page: &PageRequest,
    ) -> Result<SearchPage> {
        let mut body = json!({
            "jql": jql,
            "fields": fields,
            "maxResults": page.max_results,
        });
        if let (Some(token), Some(map)) = (&page.token, body.as_object_mut()) {
            map.insert("nextPageToken".into(), Value::String(token.clone()));
        }
        let wire: SearchWire = self
            .client
            .send_json(Method::POST, self.api(&["search", "jql"])?, &body)
            .await?;
        let next_page_token = if wire.is_last == Some(true) {
            None
        } else {
            wire.next_page_token.filter(|t| !t.is_empty())
        };
        Ok(SearchPage {
            issues: wire.issues,
            next_page_token,
        })
    }

    /// Runs [`Jira::search_issues`] page by page until the results end or
    /// `limit` issues were collected.
    pub async fn search_all_issues(
        &self,
        jql: &str,
        fields: &[&str],
        limit: usize,
    ) -> Result<Vec<SearchIssue>> {
        let mut issues = Vec::new();
        let mut page = PageRequest::default();
        for _ in 0..MAX_PAGES {
            let result = self.search_issues(jql, fields, &page).await?;
            issues.extend(result.issues);
            if issues.len() >= limit {
                issues.truncate(limit);
                break;
            }
            match result.next_page_token {
                Some(token) => page = PageRequest::next(token),
                None => break,
            }
        }
        Ok(issues)
    }

    /// `POST /rest/api/3/issue/{key}/attachments` as multipart, with the
    /// `X-Atlassian-Token: no-check` header Jira requires against XSRF.
    pub async fn add_attachment(
        &self,
        issue_key: &str,
        filename: &str,
        bytes: Vec<u8>,
        content_type: &str,
    ) -> Result<Attachment> {
        if filename.trim().is_empty() {
            return Err(Error::InvalidInput(
                "the attachment file name is empty".into(),
            ));
        }
        // Validate the content type once, before any request.
        Part::bytes(Vec::new())
            .mime_str(content_type)
            .map_err(|_| Error::InvalidInput(format!("invalid content type `{content_type}`")))?;

        let url = self.api(&["issue", issue_key, "attachments"])?;
        let timeout = self.client.options().upload_timeout;
        let response = self
            .client
            .execute(|| {
                let part = Part::bytes(bytes.clone())
                    .file_name(filename.to_owned())
                    .mime_str(content_type)
                    .unwrap_or_else(|_| Part::bytes(bytes.clone()).file_name(filename.to_owned()));
                self.client
                    .request(Method::POST, url.clone())
                    .header("X-Atlassian-Token", "no-check")
                    .timeout(timeout)
                    .multipart(Form::new().part("file", part))
            })
            .await?;
        let mut attachments: Vec<Attachment> = decode(response).await?;
        if attachments.is_empty() {
            return Err(Error::Decode("Jira returned no attachment".into()));
        }
        Ok(attachments.swap_remove(0))
    }

    /// `POST /rest/api/3/issue/{key}/remotelink`: a "web link" back to QA
    /// Hub. The URL doubles as the `globalId`, so linking the same URL twice
    /// updates the existing link instead of adding a duplicate.
    pub async fn add_remote_link(
        &self,
        issue_key: &str,
        url: &str,
        title: &str,
    ) -> Result<RemoteLink> {
        let body = json!({
            "globalId": url,
            "application": { "type": "qa-hub", "name": "QA Hub" },
            "object": { "url": url, "title": title },
        });
        self.client
            .send_json(
                Method::POST,
                self.api(&["issue", issue_key, "remotelink"])?,
                &body,
            )
            .await
    }

    /// `POST /rest/api/3/issue/{key}/comment`.
    pub async fn add_comment(&self, issue_key: &str, body: &Adf) -> Result<Comment> {
        let payload = json!({ "body": body.to_value() });
        let wire: CommentWire = self
            .client
            .send_json(
                Method::POST,
                self.api(&["issue", issue_key, "comment"])?,
                &payload,
            )
            .await?;
        Ok(Comment { id: wire.id })
    }

    /// `GET /rest/api/3/issue/{key}/transitions`: the transitions available
    /// to this account from the issue's current status.
    pub async fn transitions(&self, issue_key: &str) -> Result<Vec<Transition>> {
        let wire: TransitionsWire = self
            .client
            .get_json(self.api(&["issue", issue_key, "transitions"])?)
            .await?;
        Ok(wire
            .transitions
            .into_iter()
            .map(|t| Transition {
                id: t.id,
                name: t.name,
                to: t.to.into(),
            })
            .collect())
    }

    /// `POST /rest/api/3/issue/{key}/transitions`.
    pub async fn transition_issue(&self, issue_key: &str, transition_id: &str) -> Result<()> {
        let body = json!({ "transition": { "id": transition_id } });
        self.client
            .send_json_no_content(
                Method::POST,
                self.api(&["issue", issue_key, "transitions"])?,
                &body,
            )
            .await
    }
}
