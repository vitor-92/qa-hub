//! Jira features: live issue statuses, the issue picker, bugs filed from
//! executions, issues linked to cases and cases pushed to Jira.

use axum::{
    Json,
    extract::{Path, Query, State, rejection::QueryRejection},
    http::StatusCode,
};
use qa_hub_atlassian::jira::{CreateIssue, IdOrName, PageRequest, SearchIssue};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::task::JoinSet;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;
use validator::Validate;

use super::{JiraIssueRef, JiraIssueStatus, TAG};
use crate::{
    auth::CurrentUser,
    db::{
        self,
        audit::AuditEntry,
        integrations::{NewCreatedIssue, ProjectSettingsRow},
        test_cases::VersionMeta,
    },
    domain::{
        Permission,
        integration::{JiraIssuePurpose, StatusCategory, check_label, is_issue_key, picker_jql},
        test_case::{ChangeKind, LINK_TITLE_MAX, LINKS_MAX, Link, LinkKind},
    },
    error::{ApiError, ApiResult, ErrorBody, FieldError},
    http::{
        test_cases::{TestCase, load_case, load_test_case, project_for, resolve_case, validated},
        test_cycles::{
            execution_for,
            executions::{
                DEFECTS_MAX, TestExecution, build_bug_report, finish, load_detail, locked,
            },
        },
        validation::{ValidatedJson, trimmed, trimmed_option},
    },
    integrations::{
        self, CachedIssue, Connection,
        content::{absolute_url, bug_description, test_case_description},
        errors::{Product, not_configured, upstream},
    },
    state::AppState,
};

/// Most keys one status request may ask for.
pub const STATUS_KEYS_MAX: usize = 50;
/// Most results of the issue picker.
pub const SEARCH_LIMIT: u32 = 20;
/// Most labels added to a bug, besides `qa-hub`.
pub const LABELS_MAX: usize = 10;
/// Most evidence files attached to one bug.
pub const ATTACHMENTS_MAX: usize = 10;

fn truncate(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        text.to_owned()
    } else {
        let mut cut: String = text.chars().take(max.saturating_sub(1)).collect();
        cut.push('…');
        cut
    }
}

/// Fails the request with Atlassian's error, after marking the connection
/// failing when the credentials were refused.
async fn failed(
    state: &AppState,
    connection: &Connection,
    error: qa_hub_atlassian::Error,
) -> ApiError {
    integrations::note_failure(state, connection, &error).await;
    upstream(Product::Jira, error)
}

/// `fields` of a search result as a cache entry.
fn cached_from_search(issue: &SearchIssue, url: String) -> CachedIssue {
    let field = |path: &[&str]| -> Option<String> {
        let mut value = issue.fields.get(path[0])?;
        for key in &path[1..] {
            value = value.get(key)?;
        }
        value.as_str().map(str::to_owned)
    };
    CachedIssue {
        summary: field(&["summary"]).unwrap_or_default(),
        status: field(&["status", "name"]).unwrap_or_default(),
        category: field(&["status", "statusCategory", "key"])
            .map_or(StatusCategory::Unknown, |key| {
                StatusCategory::from_key(&key)
            }),
        assignee: field(&["assignee", "displayName"]),
        issue_type: field(&["issuetype", "name"]).unwrap_or_default(),
        url,
    }
}

fn cached_from_issue(issue: qa_hub_atlassian::jira::Issue) -> CachedIssue {
    use qa_hub_atlassian::jira::StatusCategory as Upstream;
    CachedIssue {
        summary: issue.summary,
        category: match issue.status.category {
            Upstream::ToDo => StatusCategory::ToDo,
            Upstream::InProgress => StatusCategory::InProgress,
            Upstream::Done => StatusCategory::Done,
            _ => StatusCategory::Unknown,
        },
        status: issue.status.name,
        assignee: issue.assignee,
        issue_type: issue.issue_type,
        url: issue.url,
    }
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct IssueKeysQuery {
    /// Comma-separated issue keys, at most 50, e.g. `PAY-1,PAY-7`.
    pub keys: String,
}

/// The live status, category and assignee of Jira issues, for the chips on
/// case and execution pages. Answers come from a 60-second cache per
/// workspace before Jira is asked; unknown keys come back with
/// `found: false`.
#[utoipa::path(
    get,
    path = "/v1/workspaces/{workspace_id}/integrations/jira/issues",
    tag = TAG,
    security(("session" = [])),
    params(("workspace_id" = Uuid, Path, description = "Workspace id"), IssueKeysQuery),
    responses(
        (status = 200, description = "One entry per distinct key, in the order asked", body = [JiraIssueStatus]),
        (status = 400, description = "Malformed query string", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 404, description = "Workspace not found", body = ErrorBody),
        (status = 409, description = "Not connected (`integration_not_connected`)", body = ErrorBody),
        (status = 422, description = "A malformed key, or too many", body = ErrorBody),
        (status = 429, description = "Jira is rate limiting (`jira_rate_limited`)", body = ErrorBody),
        (status = 502, description = "Jira refused the credentials or could not be reached", body = ErrorBody),
        (status = 503, description = "Integrations are turned off on this server", body = ErrorBody),
    )
)]
pub async fn issue_statuses(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(workspace_id): Path<Uuid>,
    query: Result<Query<IssueKeysQuery>, QueryRejection>,
) -> ApiResult<Json<Vec<JiraIssueStatus>>> {
    let Query(query) = query.map_err(|rejection| ApiError::BadRequest(rejection.body_text()))?;
    user.authorize(&state, workspace_id, Permission::Read)
        .await?;
    integrations::keyring(&state.config.integrations)?;
    let mut keys: Vec<String> = Vec::new();
    for raw in query
        .keys
        .split(',')
        .map(str::trim)
        .filter(|k| !k.is_empty())
    {
        let key = raw.to_ascii_uppercase();
        if !is_issue_key(&key) {
            return Err(ApiError::invalid_field(
                "keys",
                format!("{raw:?} is not a Jira issue key"),
            ));
        }
        if !keys.contains(&key) {
            keys.push(key);
        }
    }
    if keys.len() > STATUS_KEYS_MAX {
        return Err(ApiError::invalid_field(
            "keys",
            format!("at most {STATUS_KEYS_MAX} keys per request"),
        ));
    }
    if keys.is_empty() {
        return Ok(Json(Vec::new()));
    }
    let connection = integrations::connection(&state, workspace_id).await?;
    let cache = &state.integrations.issues;

    let misses: Vec<String> = keys
        .iter()
        .filter(|key| cache.get(&(workspace_id, (*key).clone())).is_none())
        .cloned()
        .collect();
    let mut tasks = JoinSet::new();
    for key in misses {
        let client = connection.client.clone();
        tasks.spawn(async move {
            let result = client.jira().get_issue(&key).await;
            (key, result)
        });
    }
    while let Some(joined) = tasks.join_next().await {
        let (key, result) =
            joined.map_err(|e| ApiError::Internal(anyhow::anyhow!("issue lookup task: {e}")))?;
        match result {
            Ok(issue) => cache.insert((workspace_id, key), Some(cached_from_issue(issue))),
            Err(qa_hub_atlassian::Error::NotFound { .. }) => {
                cache.insert((workspace_id, key), None)
            }
            Err(error) => {
                tasks.abort_all();
                return Err(failed(&state, &connection, error).await);
            }
        }
    }

    let jira = connection.client.jira();
    Ok(Json(
        keys.into_iter()
            .map(|key| {
                let cached = cache.get(&(workspace_id, key.clone())).flatten();
                let url = jira.browse_url(&key);
                JiraIssueStatus::from_cached(key, cached, url)
            })
            .collect(),
    ))
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct IssueSearchQuery {
    /// Words of the summary, or an issue key.
    pub q: String,
    /// Search only the Jira project configured for this QA Hub project.
    pub project_id: Option<Uuid>,
}

/// The issue picker: issues whose summary matches the words, or whose key
/// is the one typed, newest first (at most 20).
#[utoipa::path(
    get,
    path = "/v1/workspaces/{workspace_id}/integrations/jira/search",
    tag = TAG,
    security(("session" = [])),
    params(("workspace_id" = Uuid, Path, description = "Workspace id"), IssueSearchQuery),
    responses(
        (status = 200, description = "Matching issues", body = [JiraIssueStatus]),
        (status = 400, description = "Malformed query string", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "Caller may not write tests", body = ErrorBody),
        (status = 404, description = "Workspace or project not found, or Jira answered not found (`jira_not_found`)", body = ErrorBody),
        (status = 409, description = "Not connected", body = ErrorBody),
        (status = 422, description = "Jira rejected the query (`jira_validation`)", body = ErrorBody),
        (status = 429, description = "Jira is rate limiting (`jira_rate_limited`)", body = ErrorBody),
        (status = 502, description = "Jira refused the credentials or could not be reached", body = ErrorBody),
        (status = 503, description = "Integrations are turned off on this server", body = ErrorBody),
    )
)]
pub async fn search_issues(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(workspace_id): Path<Uuid>,
    query: Result<Query<IssueSearchQuery>, QueryRejection>,
) -> ApiResult<Json<Vec<JiraIssueStatus>>> {
    let Query(query) = query.map_err(|rejection| ApiError::BadRequest(rejection.body_text()))?;
    user.authorize(&state, workspace_id, Permission::WriteTests)
        .await?;
    integrations::keyring(&state.config.integrations)?;
    let project_key = match query.project_id {
        Some(project_id) => {
            let project = db::projects::find(&state.db, workspace_id, project_id)
                .await?
                .ok_or(ApiError::NotFound("project"))?;
            db::integrations::project_settings(&state.db, project.id)
                .await?
                .and_then(|s| s.jira_project_key)
        }
        None => None,
    };
    let Some(jql) = picker_jql(&query.q, project_key.as_deref()) else {
        return Ok(Json(Vec::new()));
    };
    let connection = integrations::connection(&state, workspace_id).await?;
    let jira = connection.client.jira();
    let page = PageRequest {
        token: None,
        max_results: SEARCH_LIMIT,
    };
    let found = match jira
        .search_issues(&jql, &["summary", "status", "issuetype", "assignee"], &page)
        .await
    {
        Ok(found) => found,
        Err(error) => return Err(failed(&state, &connection, error).await),
    };
    Ok(Json(
        found
            .issues
            .iter()
            .take(SEARCH_LIMIT as usize)
            .map(|issue| {
                let url = jira.browse_url(&issue.key);
                let cached = cached_from_search(issue, url.clone());
                state
                    .integrations
                    .issues
                    .insert((workspace_id, issue.key.clone()), Some(cached.clone()));
                JiraIssueStatus::from_cached(issue.key.clone(), Some(cached), url)
            })
            .collect(),
    ))
}

/// The project's settings, or `409 integration_not_configured`.
async fn settings_for(
    state: &AppState,
    project_id: Uuid,
    ready: impl Fn(&ProjectSettingsRow) -> bool,
    what: &str,
) -> ApiResult<ProjectSettingsRow> {
    db::integrations::project_settings(&state.db, project_id)
        .await?
        .filter(|settings| ready(settings))
        .ok_or_else(|| not_configured(what))
}

/// Options of a bug filed from an execution.
#[derive(Debug, Default, Deserialize, Validate, ToSchema)]
pub struct CreateJiraBugRequest {
    /// Replaces the suggested summary (the bug report's title).
    #[serde(default, deserialize_with = "trimmed_option")]
    #[validate(length(min = 1, max = 255, message = "must have between 1 and 255 characters"))]
    pub summary: Option<String>,
    /// A Jira priority name, e.g. `High`.
    #[serde(default, deserialize_with = "trimmed_option")]
    #[validate(length(min = 1, max = 60, message = "must have between 1 and 60 characters"))]
    pub priority: Option<String>,
    /// Added to the `qa-hub` label; no spaces.
    #[serde(default)]
    pub labels: Vec<String>,
    /// File another bug even though one exists for this attempt.
    #[serde(default)]
    pub force: bool,
}

/// The bug QA Hub filed.
#[derive(Debug, Serialize, ToSchema)]
pub struct CreatedJiraBug {
    pub issue: JiraIssueRef,
    /// Evidence files of the attempt attached to the issue.
    pub attachments_uploaded: usize,
    /// Evidence files left out, larger than the attachment cap.
    pub attachments_skipped: Vec<String>,
    /// Steps that failed after the issue was created (an attachment, the
    /// remote link); the issue exists regardless.
    pub warnings: Vec<String>,
    /// The execution with the new defect link.
    pub execution: TestExecution,
}

/// File a Jira bug from the execution's latest attempt: the bug report as
/// the description (steps table, expected vs actual, environment), the
/// attempt's evidence as attachments, a remote link back to the execution,
/// and the issue recorded as a defect of the execution. A second bug for
/// the same attempt needs `force: true`.
#[utoipa::path(
    post,
    path = "/v1/workspaces/{workspace_id}/projects/{project_id}/executions/{execution_id}/jira-bug",
    tag = TAG,
    security(("session" = [])),
    params(
        ("workspace_id" = Uuid, Path, description = "Workspace id"),
        ("project_id" = Uuid, Path, description = "Project id"),
        ("execution_id" = Uuid, Path, description = "Execution id"),
    ),
    request_body = CreateJiraBugRequest,
    responses(
        (status = 201, description = "The issue was created", body = CreatedJiraBug),
        (status = 400, description = "Malformed request body", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "Caller may not execute tests", body = ErrorBody),
        (status = 404, description = "Workspace, project or execution not found", body = ErrorBody),
        (status = 409, description = "A bug exists for this attempt (`jira_bug_exists`), no result yet, Jira not connected or not configured for the project, or the cycle is archived", body = ErrorBody),
        (status = 422, description = "Invalid input, or Jira rejected a field (`jira_validation`)", body = ErrorBody),
        (status = 429, description = "Jira is rate limiting (`jira_rate_limited`)", body = ErrorBody),
        (status = 502, description = "Jira refused the credentials or could not be reached", body = ErrorBody),
        (status = 503, description = "Integrations are turned off on this server", body = ErrorBody),
    )
)]
pub async fn create_bug(
    State(state): State<AppState>,
    user: CurrentUser,
    Path((workspace_id, project_id, execution_id)): Path<(Uuid, Uuid, Uuid)>,
    ValidatedJson(body): ValidatedJson<CreateJiraBugRequest>,
) -> ApiResult<(StatusCode, Json<CreatedJiraBug>)> {
    let (project, cycle, execution) = execution_for(
        &state,
        &user,
        workspace_id,
        project_id,
        execution_id,
        Permission::ExecuteTests,
    )
    .await?;

    let labels: Vec<String> = body.labels.iter().map(|l| l.trim().to_owned()).collect();
    let mut problems = Vec::new();
    if labels.len() > LABELS_MAX {
        problems.push(FieldError::new("labels", "must have at most 10 labels"));
    }
    for (index, label) in labels.iter().enumerate() {
        if let Err(message) = check_label(label) {
            problems.push(FieldError::new(format!("labels[{index}]"), message));
        }
    }
    if !problems.is_empty() {
        return Err(ApiError::Validation(problems));
    }
    integrations::keyring(&state.config.integrations)?;
    let settings = settings_for(
        &state,
        project.id,
        |s| s.jira_project_key.is_some() && s.jira_bug_issue_type_id.is_some(),
        "a Jira project and a bug issue type",
    )
    .await?;
    let connection = integrations::connection(&state, workspace_id).await?;

    let detail = {
        let mut conn = state.db.acquire().await?;
        load_detail(&mut conn, project.id, execution.id).await?
    };
    let Some(run) = &detail.run else {
        return Err(ApiError::Conflict(
            "record a result for this execution before filing a bug".into(),
        ));
    };
    let (run_id, attempt) = (run.id, run.attempt);
    if !body.force
        && let Some(existing) = db::integrations::bugs_of_run(&state.db, run_id)
            .await?
            .first()
    {
        return Err(ApiError::Coded {
            status: StatusCode::CONFLICT,
            code: "jira_bug_exists",
            message: format!(
                "{} was already filed for attempt {attempt}; send force=true to file another",
                existing.issue_key
            ),
            fields: Vec::new(),
        });
    }

    let public_web_url = &state.config.integrations.public_web_url;
    let report = build_bug_report(&detail);
    let execution_url = absolute_url(
        public_web_url,
        &format!("/tests/cycles/{}/executions/{}", cycle.key, execution.id),
    );
    let jira = connection.client.jira();
    let mut all_labels = vec!["qa-hub".to_owned()];
    for label in labels {
        if !all_labels.contains(&label) {
            all_labels.push(label);
        }
    }
    let summary = truncate(body.summary.as_deref().unwrap_or(&report.title), 255);
    let created = match jira
        .create_issue(&CreateIssue {
            project_key: settings.jira_project_key.clone().unwrap_or_default(),
            issue_type: IdOrName::Id(settings.jira_bug_issue_type_id.clone().unwrap_or_default()),
            summary: summary.clone(),
            description: bug_description(&report, public_web_url),
            labels: all_labels,
            priority: body.priority.map(IdOrName::Name),
            extra_fields: serde_json::Map::new(),
        })
        .await
    {
        Ok(created) => created,
        Err(error) => return Err(failed(&state, &connection, error).await),
    };

    let mut warnings = Vec::new();
    let mut uploaded = 0;
    let mut skipped = Vec::new();
    let cap = state.config.integrations.attachment_max_bytes;
    let files: Vec<_> = db::evidence::list(&state.db, execution.id)
        .await?
        .into_iter()
        .filter(|file| file.run_id == run_id)
        .collect();
    for (index, file) in files.into_iter().enumerate() {
        if index >= ATTACHMENTS_MAX
            || usize::try_from(file.size_bytes).map_or(true, |size| size > cap)
        {
            skipped.push(file.filename);
            continue;
        }
        let Some(key) = crate::storage::ObjectKey::parse(&file.object_key) else {
            warnings.push(format!("{}: unreadable storage key", file.filename));
            continue;
        };
        let bytes = match state.storage.get(&key).await {
            Ok(bytes) => bytes,
            Err(error) => {
                tracing::warn!(%error, evidence_id = %file.id, "evidence missing from storage");
                warnings.push(format!("{}: could not be read from storage", file.filename));
                continue;
            }
        };
        match jira
            .add_attachment(
                &created.key,
                &file.filename,
                bytes.to_vec(),
                &file.content_type,
            )
            .await
        {
            Ok(_) => uploaded += 1,
            Err(error) => warnings.push(format!(
                "{}: {}",
                file.filename,
                upstream(Product::Jira, error)
            )),
        }
    }
    if let Err(error) = jira
        .add_remote_link(
            &created.key,
            &execution_url,
            &format!("QA Hub: {} in {}", detail.summary.case_key, cycle.key),
        )
        .await
    {
        warnings.push(format!("remote link: {}", upstream(Product::Jira, error)));
    }

    let mut tx = locked(&state, &project, execution.id).await?;
    db::integrations::insert_created_issue(
        &mut *tx,
        NewCreatedIssue {
            workspace_id,
            project_id: project.id,
            purpose: JiraIssuePurpose::Bug,
            issue_id: &created.id,
            issue_key: &created.key,
            issue_url: &created.url,
            execution_id: Some(execution.id),
            run_id: Some(run_id),
            case_id: None,
            created_by: user.id,
        },
    )
    .await?;
    let mut defects = db::test_executions::defects(&mut *tx, execution.id).await?;
    if !defects
        .iter()
        .any(|d| d.kind == LinkKind::JiraIssue && d.reference == created.key)
    {
        if defects.len() < DEFECTS_MAX {
            defects.push(Link {
                kind: LinkKind::JiraIssue,
                reference: created.key.clone(),
                title: truncate(&summary, LINK_TITLE_MAX),
            });
            db::test_executions::replace_defects(&mut tx, execution.id, &defects).await?;
        } else {
            warnings.push(
                "the execution already has 20 defect links; the new issue was not added".into(),
            );
        }
    }
    db::audit::record(
        &mut *tx,
        AuditEntry {
            workspace_id,
            actor_id: user.id,
            action: "test_execution.jira_bug_created",
            entity_type: "test_execution",
            entity_id: execution.id,
            metadata: json!({
                "cycle": cycle.key,
                "case": execution.case_key,
                "attempt": attempt,
                "issue": created.key,
                "attachments": uploaded,
            }),
        },
    )
    .await?;
    let Json(execution) = finish(tx, project.id, execution.id).await?;
    state
        .integrations
        .issues
        .remove_where(|(workspace, key)| *workspace == workspace_id && *key == created.key);
    Ok((
        StatusCode::CREATED,
        Json(CreatedJiraBug {
            issue: JiraIssueRef {
                id: created.id,
                key: created.key,
                url: created.url,
            },
            attachments_uploaded: uploaded,
            attachments_skipped: skipped,
            warnings,
            execution,
        }),
    ))
}

/// An existing Jira issue to link to a case.
#[derive(Debug, Deserialize, Validate, ToSchema)]
pub struct LinkJiraIssueRequest {
    #[serde(deserialize_with = "trimmed")]
    #[schema(example = "PAY-123")]
    pub key: String,
    /// The case version the link was chosen on; when sent and no longer
    /// current, `409 version_conflict`.
    pub version: Option<i32>,
}

/// Adds `link` to the case as a new version, unless it is there already.
/// Returns whether the case changed.
async fn add_case_link(
    tx: &mut sqlx::PgConnection,
    workspace_id: Uuid,
    project_id: Uuid,
    case_id: Uuid,
    expected_version: Option<i32>,
    link: Link,
    user: &CurrentUser,
) -> ApiResult<Option<i32>> {
    if db::test_cases::lock(&mut *tx, project_id, &[case_id])
        .await?
        .is_empty()
    {
        return Err(ApiError::NotFound("test case"));
    }
    let (row, steps, links) = load_case(&mut *tx, project_id, case_id).await?;
    if let Some(version) = expected_version
        && version != row.version
    {
        return Err(ApiError::VersionConflict(format!(
            "{} was changed by someone else: you edited version {version}, the current version is {}",
            row.key, row.version
        )));
    }
    if links
        .iter()
        .any(|l| l.kind == link.kind && l.reference == link.reference)
    {
        return Ok(None);
    }
    if links.len() >= LINKS_MAX {
        return Err(ApiError::invalid_field(
            "key",
            format!("the case already has {LINKS_MAX} links"),
        ));
    }
    let current = row.content(steps, links);
    let mut next = current.clone();
    next.links.push(link);
    let next = validated(&mut *tx, workspace_id, next).await?;
    let version = db::test_cases::save_content(
        &mut *tx,
        case_id,
        row.version,
        &current,
        &next,
        VersionMeta::now(ChangeKind::Edited, user.id),
    )
    .await?;
    Ok(Some(version))
}

/// Link an existing Jira issue to a test case. The issue must exist; its
/// summary becomes the link's title, and the case gets a new version.
#[utoipa::path(
    post,
    path = "/v1/workspaces/{workspace_id}/projects/{project_id}/cases/{case_id}/jira-links",
    tag = TAG,
    security(("session" = [])),
    params(
        ("workspace_id" = Uuid, Path, description = "Workspace id"),
        ("project_id" = Uuid, Path, description = "Project id"),
        ("case_id" = String, Path, description = "Test case id, or its key such as `CHK-T12`"),
    ),
    request_body = LinkJiraIssueRequest,
    responses(
        (status = 200, description = "The case with the link", body = TestCase),
        (status = 400, description = "Malformed request body", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "Caller may not write tests", body = ErrorBody),
        (status = 404, description = "Workspace, project, case or Jira issue (`jira_not_found`) not found", body = ErrorBody),
        (status = 409, description = "The case changed (`version_conflict`), the project is archived, or Jira is not connected", body = ErrorBody),
        (status = 422, description = "Not an issue key, or too many links", body = ErrorBody),
        (status = 429, description = "Jira is rate limiting (`jira_rate_limited`)", body = ErrorBody),
        (status = 502, description = "Jira refused the credentials or could not be reached", body = ErrorBody),
        (status = 503, description = "Integrations are turned off on this server", body = ErrorBody),
    )
)]
pub async fn link_case_issue(
    State(state): State<AppState>,
    user: CurrentUser,
    Path((workspace_id, project_id, case_ref)): Path<(Uuid, Uuid, String)>,
    ValidatedJson(body): ValidatedJson<LinkJiraIssueRequest>,
) -> ApiResult<Json<TestCase>> {
    let project = project_for(
        &state,
        &user,
        workspace_id,
        project_id,
        Permission::WriteTests,
    )
    .await?;
    let key = body.key.to_ascii_uppercase();
    if !is_issue_key(&key) {
        return Err(ApiError::invalid_field(
            "key",
            "must be a Jira issue key such as PAY-123",
        ));
    }
    let connection = integrations::connection(&state, workspace_id).await?;
    let issue = match connection.client.jira().get_issue(&key).await {
        Ok(issue) => issue,
        Err(error) => return Err(failed(&state, &connection, error).await),
    };
    let title = truncate(&issue.summary, LINK_TITLE_MAX);
    state.integrations.issues.insert(
        (workspace_id, issue.key.clone()),
        Some(cached_from_issue(issue)),
    );

    let mut tx = state.db.begin().await?;
    let case_id = resolve_case(&mut *tx, &project, &case_ref).await?;
    let changed = add_case_link(
        &mut tx,
        workspace_id,
        project.id,
        case_id,
        body.version,
        Link {
            kind: LinkKind::JiraIssue,
            reference: key.clone(),
            title,
        },
        &user,
    )
    .await?;
    if let Some(version) = changed {
        db::audit::record(
            &mut *tx,
            AuditEntry {
                workspace_id,
                actor_id: user.id,
                action: "test_case.updated",
                entity_type: "test_case",
                entity_id: case_id,
                metadata: json!({ "version": version, "jira_issue_linked": key }),
            },
        )
        .await?;
    }
    let case = load_test_case(&mut tx, project.id, case_id).await?;
    tx.commit().await?;
    Ok(Json(case))
}

/// Options of a push.
#[derive(Debug, Default, Deserialize, Validate, ToSchema)]
pub struct PushCaseRequest {
    /// Create another issue even though the case was pushed before.
    #[serde(default)]
    pub force: bool,
}

/// The issue a case was pushed to.
#[derive(Debug, Serialize, ToSchema)]
pub struct PushedCase {
    pub issue: JiraIssueRef,
    pub warnings: Vec<String>,
    /// The case with the link to the new issue.
    pub case: TestCase,
}

/// Push a test case to Jira as an issue of the project's test issue type,
/// with its steps as a table and a remote link back; the issue is linked
/// on the case. A second push needs `force: true`.
#[utoipa::path(
    post,
    path = "/v1/workspaces/{workspace_id}/projects/{project_id}/cases/{case_id}/jira-issue",
    tag = TAG,
    security(("session" = [])),
    params(
        ("workspace_id" = Uuid, Path, description = "Workspace id"),
        ("project_id" = Uuid, Path, description = "Project id"),
        ("case_id" = String, Path, description = "Test case id, or its key such as `CHK-T12`"),
    ),
    request_body = PushCaseRequest,
    responses(
        (status = 201, description = "The issue was created and linked", body = PushedCase),
        (status = 400, description = "Malformed request body", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "Caller may not write tests", body = ErrorBody),
        (status = 404, description = "Workspace, project or case not found, or Jira answered not found (`jira_not_found`)", body = ErrorBody),
        (status = 409, description = "Already pushed (`jira_issue_exists`), Jira not connected or not configured, or the project is archived", body = ErrorBody),
        (status = 422, description = "Jira rejected a field (`jira_validation`)", body = ErrorBody),
        (status = 429, description = "Jira is rate limiting (`jira_rate_limited`)", body = ErrorBody),
        (status = 502, description = "Jira refused the credentials or could not be reached", body = ErrorBody),
        (status = 503, description = "Integrations are turned off on this server", body = ErrorBody),
    )
)]
pub async fn push_case(
    State(state): State<AppState>,
    user: CurrentUser,
    Path((workspace_id, project_id, case_ref)): Path<(Uuid, Uuid, String)>,
    ValidatedJson(body): ValidatedJson<PushCaseRequest>,
) -> ApiResult<(StatusCode, Json<PushedCase>)> {
    let project = project_for(
        &state,
        &user,
        workspace_id,
        project_id,
        Permission::WriteTests,
    )
    .await?;
    integrations::keyring(&state.config.integrations)?;
    let settings = settings_for(
        &state,
        project.id,
        |s| s.jira_project_key.is_some() && s.jira_test_issue_type_id.is_some(),
        "a Jira project and a test issue type",
    )
    .await?;
    let connection = integrations::connection(&state, workspace_id).await?;
    let case = {
        let mut conn = state.db.acquire().await?;
        let case_id = resolve_case(&mut *conn, &project, &case_ref).await?;
        load_test_case(&mut conn, project.id, case_id).await?
    };
    if case.archived_at.is_some() {
        return Err(ApiError::Conflict(
            "the case is archived; restore it before pushing it to Jira".into(),
        ));
    }
    if !body.force
        && let Some(existing) = db::integrations::issues_of_case(&state.db, case.id)
            .await?
            .first()
    {
        return Err(ApiError::Coded {
            status: StatusCode::CONFLICT,
            code: "jira_issue_exists",
            message: format!(
                "{} was already pushed to Jira as {}; send force=true to create another issue",
                case.key, existing.issue_key
            ),
            fields: Vec::new(),
        });
    }

    let case_url = absolute_url(
        &state.config.integrations.public_web_url,
        &format!("/tests/cases/{}", case.key),
    );
    let jira = connection.client.jira();
    let summary = truncate(&format!("[{}] {}", case.key, case.title), 255);
    let created = match jira
        .create_issue(&CreateIssue {
            project_key: settings.jira_project_key.clone().unwrap_or_default(),
            issue_type: IdOrName::Id(settings.jira_test_issue_type_id.clone().unwrap_or_default()),
            summary: summary.clone(),
            description: test_case_description(
                &case.key,
                &case.objective,
                &case.preconditions,
                &case.steps,
                &case_url,
            ),
            labels: vec!["qa-hub".into(), "test-case".into()],
            priority: None,
            extra_fields: serde_json::Map::<String, Value>::new(),
        })
        .await
    {
        Ok(created) => created,
        Err(error) => return Err(failed(&state, &connection, error).await),
    };
    let mut warnings = Vec::new();
    if let Err(error) = jira
        .add_remote_link(&created.key, &case_url, &format!("QA Hub: {}", case.key))
        .await
    {
        warnings.push(format!("remote link: {}", upstream(Product::Jira, error)));
    }

    let mut tx = state.db.begin().await?;
    db::integrations::insert_created_issue(
        &mut *tx,
        NewCreatedIssue {
            workspace_id,
            project_id: project.id,
            purpose: JiraIssuePurpose::TestCase,
            issue_id: &created.id,
            issue_key: &created.key,
            issue_url: &created.url,
            execution_id: None,
            run_id: None,
            case_id: Some(case.id),
            created_by: user.id,
        },
    )
    .await?;
    let link = Link {
        kind: LinkKind::JiraIssue,
        reference: created.key.clone(),
        title: truncate(&summary, LINK_TITLE_MAX),
    };
    let version = match add_case_link(
        &mut tx,
        workspace_id,
        project.id,
        case.id,
        None,
        link,
        &user,
    )
    .await
    {
        Ok(version) => version,
        // The issue exists in Jira by now, so a case that can't take the link
        // (too many links, or content that no longer validates) is a warning.
        Err(ApiError::Validation(problems)) => {
            let reasons: Vec<String> = problems
                .iter()
                .map(|problem| format!("{}: {}", problem.field, problem.message))
                .collect();
            warnings.push(format!(
                "the issue was not linked to the case ({})",
                reasons.join("; ")
            ));
            None
        }
        Err(other) => return Err(other),
    };
    db::audit::record(
        &mut *tx,
        AuditEntry {
            workspace_id,
            actor_id: user.id,
            action: "test_case.pushed_to_jira",
            entity_type: "test_case",
            entity_id: case.id,
            metadata: json!({ "key": case.key, "issue": created.key, "version": version }),
        },
    )
    .await?;
    let case = load_test_case(&mut tx, project.id, case.id).await?;
    tx.commit().await?;
    Ok((
        StatusCode::CREATED,
        Json(PushedCase {
            issue: JiraIssueRef {
                id: created.id,
                key: created.key,
                url: created.url,
            },
            warnings,
            case,
        }),
    ))
}
