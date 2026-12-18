use axum::{
    Json,
    extract::{Path, Query, State, rejection::QueryRejection},
    http::StatusCode,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use time::OffsetDateTime;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;
use validator::Validate;

use super::{
    TestCase, UserRef, check_folder, load_case, load_test_case, project_for, resolve_case,
    validated,
};
use crate::{
    auth::CurrentUser,
    db::{
        self,
        audit::AuditEntry,
        projects::ProjectRow,
        test_cases::{CaseFilter, CaseSort, CaseSummaryRow, NewCase, VersionMeta},
    },
    domain::{
        Permission,
        test_case::{
            Automation, CaseContent, CaseType, ChangeKind, Link, Priority, Source, Status, Step,
        },
    },
    error::{ApiError, ApiResult, ErrorBody},
    http::{
        tags,
        validation::{ValidatedJson, double_option},
    },
    state::AppState,
};

pub const PER_PAGE_DEFAULT: i64 = 50;
pub const PER_PAGE_MAX: i64 = 100;
/// Most bytes of `source_meta` a case may carry.
const SOURCE_META_MAX: usize = 4_096;

/// A row of the case list.
#[derive(Debug, Serialize, ToSchema)]
pub struct TestCaseSummary {
    pub id: Uuid,
    #[schema(example = "CHK-T12")]
    pub key: String,
    pub title: String,
    pub folder_id: Option<Uuid>,
    pub priority: Priority,
    pub status: Status,
    #[serde(rename = "type")]
    pub case_type: CaseType,
    pub automation: Automation,
    pub labels: Vec<String>,
    pub owner: Option<UserRef>,
    pub step_count: i64,
    /// `ai` for cases saved from an AI Studio run.
    pub source: Source,
    pub version: i32,
    #[serde(with = "time::serde::rfc3339")]
    pub updated_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339::option")]
    pub archived_at: Option<OffsetDateTime>,
}

impl From<CaseSummaryRow> for TestCaseSummary {
    fn from(row: CaseSummaryRow) -> Self {
        Self {
            id: row.id,
            key: row.key,
            title: row.title,
            folder_id: row.folder_id,
            priority: row.priority,
            status: row.status,
            case_type: row.case_type,
            automation: row.automation,
            labels: row.labels,
            owner: UserRef::from_parts(row.owner_id, row.owner_name),
            step_count: row.step_count,
            source: row.source,
            version: row.version,
            updated_at: row.updated_at,
            archived_at: row.archived_at,
        }
    }
}

/// One page of cases and how many match in total.
#[derive(Debug, Serialize, ToSchema)]
pub struct TestCasePage {
    pub items: Vec<TestCaseSummary>,
    pub total: i64,
    pub page: i64,
    pub per_page: i64,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum CaseSortField {
    Key,
    Title,
    Priority,
    Status,
    CreatedAt,
    #[default]
    UpdatedAt,
}

impl CaseSortField {
    const fn as_str(self) -> &'static str {
        match self {
            Self::Key => "key",
            Self::Title => "title",
            Self::Priority => "priority",
            Self::Status => "status",
            Self::CreatedAt => "created_at",
            Self::UpdatedAt => "updated_at",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum SortOrder {
    Asc,
    Desc,
}

/// Filters, order and page of the case list. List values are comma-separated
/// and match any of the values (`status=draft,ready`); different filters must
/// all match.
#[derive(Debug, Default, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct CaseQuery {
    /// A folder id, or `root` for cases outside every folder. Omit for all.
    pub folder: Option<String>,
    /// With a folder id, include the cases of its subfolders. Default `true`.
    pub include_subfolders: Option<bool>,
    /// Statuses, e.g. `draft,ready`.
    pub status: Option<String>,
    /// Priorities, e.g. `critical,high`.
    pub priority: Option<String>,
    /// Types, e.g. `smoke,regression`.
    #[serde(rename = "type")]
    #[param(rename = "type")]
    pub case_type: Option<String>,
    /// Automation states, e.g. `to_automate`.
    pub automation: Option<String>,
    /// Labels; a case matches with any one of them.
    pub label: Option<String>,
    /// Only cases owned by this user.
    pub owner_id: Option<Uuid>,
    /// Text found in the key or the title, ignoring case.
    pub q: Option<String>,
    /// `true` lists archived cases instead of active ones.
    pub archived: Option<bool>,
    /// Default `updated_at`.
    #[param(inline)]
    pub sort: Option<CaseSortField>,
    /// Default `desc` for dates, `asc` otherwise.
    #[param(inline)]
    pub order: Option<SortOrder>,
    /// From 1. Default 1.
    pub page: Option<i64>,
    /// 1 to 100. Default 50.
    pub per_page: Option<i64>,
}

fn list_values(
    field: &'static str,
    raw: Option<&str>,
    parse: fn(&str) -> bool,
) -> ApiResult<Vec<String>> {
    let Some(raw) = raw else {
        return Ok(Vec::new());
    };
    raw.split(',')
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(|value| {
            if parse(value) {
                Ok(value.to_owned())
            } else {
                Err(ApiError::invalid_field(
                    field,
                    format!("{value:?} is not a known value"),
                ))
            }
        })
        .collect()
}

impl CaseQuery {
    /// Turns the query into a database filter and order. A folder id that is
    /// not in the project matches nothing.
    pub(super) async fn to_filter(
        &self,
        db: impl sqlx::PgExecutor<'_>,
        project: &ProjectRow,
    ) -> ApiResult<(CaseFilter, CaseSort)> {
        let mut filter = CaseFilter {
            archived: self.archived.unwrap_or(false),
            statuses: list_values("status", self.status.as_deref(), |v| {
                Status::NAMES.contains(&v)
            })?,
            priorities: list_values("priority", self.priority.as_deref(), |v| {
                Priority::NAMES.contains(&v)
            })?,
            types: list_values("type", self.case_type.as_deref(), |v| {
                CaseType::NAMES.contains(&v)
            })?,
            automations: list_values("automation", self.automation.as_deref(), |v| {
                Automation::NAMES.contains(&v)
            })?,
            labels: list_values("label", self.label.as_deref(), |_| true)?,
            owner_id: self.owner_id,
            search: self
                .q
                .as_deref()
                .map(str::trim)
                .filter(|q| !q.is_empty())
                .map(ToOwned::to_owned),
            ..CaseFilter::default()
        };

        match self.folder.as_deref().map(str::trim) {
            None | Some("") => {}
            Some("root") => filter.root_only = true,
            Some(raw) => {
                let folder_id = Uuid::parse_str(raw).map_err(|_| {
                    ApiError::invalid_field("folder", "must be a folder id or \"root\"")
                })?;
                filter.folder_ids = Some(if self.include_subfolders.unwrap_or(true) {
                    db::test_folders::subtree_ids(db, project.id, folder_id).await?
                } else {
                    vec![folder_id]
                });
            }
        }

        let field = self.sort.unwrap_or_default();
        let ascending = match self.order {
            Some(order) => order == SortOrder::Asc,
            None => !matches!(field, CaseSortField::CreatedAt | CaseSortField::UpdatedAt),
        };
        Ok((
            filter,
            CaseSort {
                field: field.as_str(),
                ascending,
            },
        ))
    }
}

/// List the test cases of a project, filtered, sorted and paged.
#[utoipa::path(
    get,
    path = "/v1/workspaces/{workspace_id}/projects/{project_id}/cases",
    tag = tags::TEST_CASES,
    security(("session" = [])),
    params(
        ("workspace_id" = Uuid, Path, description = "Workspace id"),
        ("project_id" = Uuid, Path, description = "Project id"),
        CaseQuery,
    ),
    responses(
        (status = 200, description = "A page of cases, without their steps", body = TestCasePage),
        (status = 400, description = "Malformed query string", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 404, description = "Workspace or project not found", body = ErrorBody),
        (status = 422, description = "Unknown filter value", body = ErrorBody),
    )
)]
pub async fn list(
    State(state): State<AppState>,
    user: CurrentUser,
    Path((workspace_id, project_id)): Path<(Uuid, Uuid)>,
    query: Result<Query<CaseQuery>, QueryRejection>,
) -> ApiResult<Json<TestCasePage>> {
    let Query(query) = query.map_err(|rejection| ApiError::BadRequest(rejection.body_text()))?;
    let project = project_for(&state, &user, workspace_id, project_id, Permission::Read).await?;

    let per_page = query.per_page.unwrap_or(PER_PAGE_DEFAULT);
    if !(1..=PER_PAGE_MAX).contains(&per_page) {
        return Err(ApiError::invalid_field(
            "per_page",
            "must be between 1 and 100",
        ));
    }
    let page = query.page.unwrap_or(1);
    if page < 1 {
        return Err(ApiError::invalid_field("page", "must be at least 1"));
    }

    let (filter, sort) = query.to_filter(&state.db, &project).await?;
    let total = db::test_cases::count(&state.db, project.id, &filter).await?;
    let items = db::test_cases::list(
        &state.db,
        project.id,
        &filter,
        sort,
        per_page,
        (page - 1).saturating_mul(per_page),
    )
    .await?
    .into_iter()
    .map(TestCaseSummary::from)
    .collect();

    Ok(Json(TestCasePage {
        items,
        total,
        page,
        per_page,
    }))
}

#[derive(Debug, Deserialize, Validate, ToSchema)]
pub struct CreateTestCaseRequest {
    #[schema(example = "Card payment is declined for insufficient funds")]
    pub title: String,
    #[serde(default)]
    pub objective: String,
    #[serde(default)]
    pub preconditions: String,
    #[serde(default)]
    pub priority: Priority,
    #[serde(default)]
    pub status: Status,
    #[serde(rename = "type", default)]
    pub case_type: CaseType,
    #[serde(default)]
    pub automation: Automation,
    #[serde(default)]
    pub labels: Vec<String>,
    /// 1 to 10080 minutes.
    #[serde(default)]
    pub estimated_minutes: Option<i32>,
    /// A member of the workspace.
    #[serde(default)]
    pub owner_id: Option<Uuid>,
    /// Folder of this project; omit for the root.
    #[serde(default)]
    pub folder_id: Option<Uuid>,
    #[serde(default)]
    pub steps: Vec<Step>,
    #[serde(default)]
    pub links: Vec<Link>,
    /// `manual` (default) or `ai`. Imports go through the CSV endpoint.
    #[serde(default)]
    pub source: Source,
    /// Where the case came from, e.g. `{ "agent_run_id": "…" }`. At most 4 KiB.
    #[serde(default)]
    #[schema(value_type = Option<Object>)]
    pub source_meta: Option<Value>,
}

/// Create a test case. Its key is the next free `{PROJECT_KEY}-T{n}`.
#[utoipa::path(
    post,
    path = "/v1/workspaces/{workspace_id}/projects/{project_id}/cases",
    tag = tags::TEST_CASES,
    security(("session" = [])),
    params(
        ("workspace_id" = Uuid, Path, description = "Workspace id"),
        ("project_id" = Uuid, Path, description = "Project id"),
    ),
    request_body = CreateTestCaseRequest,
    responses(
        (status = 201, description = "Test case created at version 1", body = TestCase),
        (status = 400, description = "Malformed request body", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "Caller may not write tests", body = ErrorBody),
        (status = 404, description = "Workspace or project not found", body = ErrorBody),
        (status = 409, description = "The project is archived (`project_archived`)", body = ErrorBody),
        (status = 422, description = "Invalid input", body = ErrorBody),
    )
)]
pub async fn create(
    State(state): State<AppState>,
    user: CurrentUser,
    Path((workspace_id, project_id)): Path<(Uuid, Uuid)>,
    ValidatedJson(body): ValidatedJson<CreateTestCaseRequest>,
) -> ApiResult<(StatusCode, Json<TestCase>)> {
    let project = project_for(
        &state,
        &user,
        workspace_id,
        project_id,
        Permission::WriteTests,
    )
    .await?;
    if body.source == Source::Import {
        return Err(ApiError::invalid_field(
            "source",
            "imports go through the CSV import endpoint",
        ));
    }
    if let Some(meta) = &body.source_meta
        && (!meta.is_object() || meta.to_string().len() > SOURCE_META_MAX)
    {
        return Err(ApiError::invalid_field(
            "source_meta",
            "must be a JSON object of at most 4 KiB",
        ));
    }

    let content = CaseContent {
        title: body.title,
        objective: body.objective,
        preconditions: body.preconditions,
        priority: body.priority,
        status: body.status,
        case_type: body.case_type,
        automation: body.automation,
        labels: body.labels,
        estimated_minutes: body.estimated_minutes,
        owner_id: body.owner_id,
        steps: body.steps,
        links: body.links,
    };

    let mut tx = state.db.begin().await?;
    let content = validated(&mut tx, workspace_id, content).await?;
    check_folder(&mut tx, project.id, body.folder_id).await?;

    let number = db::test_cases::allocate_numbers(&mut *tx, project.id, 1).await?;
    let (case_id, key) = db::test_cases::insert(
        &mut tx,
        NewCase {
            project_id: project.id,
            project_key: &project.key,
            number,
            folder_id: body.folder_id,
            content: &content,
            source: body.source,
            source_meta: body.source_meta,
            change: ChangeKind::Created,
            actor_id: Some(user.id),
            at: None,
        },
    )
    .await?;
    db::audit::record(
        &mut *tx,
        AuditEntry {
            workspace_id,
            actor_id: user.id,
            action: "test_case.created",
            entity_type: "test_case",
            entity_id: case_id,
            metadata: json!({ "project_id": project.id, "key": key, "source": body.source }),
        },
    )
    .await?;
    let case = load_test_case(&mut tx, project.id, case_id).await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(case)))
}

/// A test case with its steps and links.
#[utoipa::path(
    get,
    path = "/v1/workspaces/{workspace_id}/projects/{project_id}/cases/{case_id}",
    tag = tags::TEST_CASES,
    security(("session" = [])),
    params(
        ("workspace_id" = Uuid, Path, description = "Workspace id"),
        ("project_id" = Uuid, Path, description = "Project id"),
        ("case_id" = String, Path, description = "Test case id, or its key such as `CHK-T12`"),
    ),
    responses(
        (status = 200, description = "Test case", body = TestCase),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 404, description = "Workspace, project or test case not found", body = ErrorBody),
    )
)]
pub async fn get(
    State(state): State<AppState>,
    user: CurrentUser,
    Path((workspace_id, project_id, case_ref)): Path<(Uuid, Uuid, String)>,
) -> ApiResult<Json<TestCase>> {
    let project = project_for(&state, &user, workspace_id, project_id, Permission::Read).await?;
    let mut conn = state.db.acquire().await?;
    let case_id = resolve_case(&mut *conn, &project, &case_ref).await?;
    Ok(Json(load_test_case(&mut conn, project.id, case_id).await?))
}

/// Changes to a test case. Omitted fields keep their value. `steps` and
/// `links`, when sent, replace the whole list.
#[derive(Debug, Deserialize, Validate, ToSchema)]
pub struct UpdateTestCaseRequest {
    /// The version the change was made on. When it is no longer current the
    /// update is refused with `409 version_conflict`.
    pub version: i32,
    pub title: Option<String>,
    pub objective: Option<String>,
    pub preconditions: Option<String>,
    pub priority: Option<Priority>,
    pub status: Option<Status>,
    #[serde(rename = "type")]
    pub case_type: Option<CaseType>,
    pub automation: Option<Automation>,
    pub labels: Option<Vec<String>>,
    /// `null` clears the estimate.
    #[serde(default, deserialize_with = "double_option")]
    #[schema(value_type = Option<i32>)]
    pub estimated_minutes: Option<Option<i32>>,
    /// `null` clears the owner.
    #[serde(default, deserialize_with = "double_option")]
    #[schema(value_type = Option<Uuid>)]
    pub owner_id: Option<Option<Uuid>>,
    /// `null` moves the case to the root. Moving does not create a version.
    #[serde(default, deserialize_with = "double_option")]
    #[schema(value_type = Option<Uuid>)]
    pub folder_id: Option<Option<Uuid>>,
    pub steps: Option<Vec<Step>>,
    pub links: Option<Vec<Link>>,
}

fn version_conflict(key: &str, sent: i32, current: i32) -> ApiError {
    ApiError::VersionConflict(format!(
        "{key} was changed by someone else: you edited version {sent}, the current version is {current}"
    ))
}

/// Edit a test case. A change to its content creates a new version.
#[utoipa::path(
    patch,
    path = "/v1/workspaces/{workspace_id}/projects/{project_id}/cases/{case_id}",
    tag = tags::TEST_CASES,
    security(("session" = [])),
    params(
        ("workspace_id" = Uuid, Path, description = "Workspace id"),
        ("project_id" = Uuid, Path, description = "Project id"),
        ("case_id" = String, Path, description = "Test case id, or its key such as `CHK-T12`"),
    ),
    request_body = UpdateTestCaseRequest,
    responses(
        (status = 200, description = "Test case after the change", body = TestCase),
        (status = 400, description = "Malformed request body", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "Caller may not write tests", body = ErrorBody),
        (status = 404, description = "Workspace, project or test case not found", body = ErrorBody),
        (status = 409, description = "The case changed since `version` (`version_conflict`), or the project is archived", body = ErrorBody),
        (status = 422, description = "Invalid input", body = ErrorBody),
    )
)]
pub async fn update(
    State(state): State<AppState>,
    user: CurrentUser,
    Path((workspace_id, project_id, case_ref)): Path<(Uuid, Uuid, String)>,
    ValidatedJson(body): ValidatedJson<UpdateTestCaseRequest>,
) -> ApiResult<Json<TestCase>> {
    let project = project_for(
        &state,
        &user,
        workspace_id,
        project_id,
        Permission::WriteTests,
    )
    .await?;

    let mut tx = state.db.begin().await?;
    let case_id = resolve_case(&mut *tx, &project, &case_ref).await?;
    if db::test_cases::lock(&mut *tx, project.id, &[case_id])
        .await?
        .is_empty()
    {
        return Err(ApiError::NotFound("test case"));
    }
    let (row, steps, links) = load_case(&mut tx, project.id, case_id).await?;
    if row.version != body.version {
        return Err(version_conflict(&row.key, body.version, row.version));
    }

    let current = row.content(steps, links);
    let mut next = current.clone();
    if let Some(title) = body.title {
        next.title = title;
    }
    if let Some(objective) = body.objective {
        next.objective = objective;
    }
    if let Some(preconditions) = body.preconditions {
        next.preconditions = preconditions;
    }
    if let Some(priority) = body.priority {
        next.priority = priority;
    }
    if let Some(status) = body.status {
        next.status = status;
    }
    if let Some(case_type) = body.case_type {
        next.case_type = case_type;
    }
    if let Some(automation) = body.automation {
        next.automation = automation;
    }
    if let Some(labels) = body.labels {
        next.labels = labels;
    }
    if let Some(estimate) = body.estimated_minutes {
        next.estimated_minutes = estimate;
    }
    if let Some(owner_id) = body.owner_id {
        next.owner_id = owner_id;
    }
    if let Some(steps) = body.steps {
        next.steps = steps;
    }
    if let Some(links) = body.links {
        next.links = links;
    }
    let next = validated(&mut tx, workspace_id, next).await?;

    let mut changes = Vec::new();
    if next != current {
        let version = db::test_cases::save_content(
            &mut tx,
            case_id,
            row.version,
            &current,
            &next,
            VersionMeta::now(ChangeKind::Edited, user.id),
        )
        .await?;
        changes.push((
            "test_case.updated",
            json!({ "key": row.key, "version": version }),
        ));
    }
    if let Some(folder_id) = body.folder_id
        && folder_id != row.folder_id
    {
        check_folder(&mut tx, project.id, folder_id).await?;
        db::test_cases::set_folder(&mut *tx, project.id, &[case_id], folder_id, user.id).await?;
        changes.push((
            "test_case.moved",
            json!({ "key": row.key, "from_folder_id": row.folder_id, "to_folder_id": folder_id }),
        ));
    }
    for (action, metadata) in changes {
        db::audit::record(
            &mut *tx,
            AuditEntry {
                workspace_id,
                actor_id: user.id,
                action,
                entity_type: "test_case",
                entity_id: case_id,
                metadata,
            },
        )
        .await?;
    }

    let case = load_test_case(&mut tx, project.id, case_id).await?;
    tx.commit().await?;
    Ok(Json(case))
}

async fn set_archived(
    state: AppState,
    user: CurrentUser,
    workspace_id: Uuid,
    project_id: Uuid,
    case_ref: &str,
    archived: bool,
) -> ApiResult<Json<TestCase>> {
    let project = project_for(
        &state,
        &user,
        workspace_id,
        project_id,
        Permission::WriteTests,
    )
    .await?;

    let mut tx = state.db.begin().await?;
    let case_id = resolve_case(&mut *tx, &project, case_ref).await?;
    let row = db::test_cases::find(&mut *tx, project.id, case_id)
        .await?
        .ok_or(ApiError::NotFound("test case"))?;
    if row.archived_at.is_some() != archived {
        db::test_cases::set_archived(&mut *tx, project.id, case_id, archived, user.id).await?;
        db::audit::record(
            &mut *tx,
            AuditEntry {
                workspace_id,
                actor_id: user.id,
                action: if archived {
                    "test_case.archived"
                } else {
                    "test_case.restored"
                },
                entity_type: "test_case",
                entity_id: case_id,
                metadata: json!({ "key": row.key }),
            },
        )
        .await?;
    }
    let case = load_test_case(&mut tx, project.id, case_id).await?;
    tx.commit().await?;
    Ok(Json(case))
}

/// Archive a test case. It leaves the default list but keeps its key and history.
#[utoipa::path(
    post,
    path = "/v1/workspaces/{workspace_id}/projects/{project_id}/cases/{case_id}/archive",
    tag = tags::TEST_CASES,
    security(("session" = [])),
    params(
        ("workspace_id" = Uuid, Path, description = "Workspace id"),
        ("project_id" = Uuid, Path, description = "Project id"),
        ("case_id" = String, Path, description = "Test case id, or its key such as `CHK-T12`"),
    ),
    responses(
        (status = 200, description = "Test case archived", body = TestCase),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "Caller may not write tests", body = ErrorBody),
        (status = 404, description = "Workspace, project or test case not found", body = ErrorBody),
        (status = 409, description = "The project is archived", body = ErrorBody),
    )
)]
pub async fn archive(
    State(state): State<AppState>,
    user: CurrentUser,
    Path((workspace_id, project_id, case_ref)): Path<(Uuid, Uuid, String)>,
) -> ApiResult<Json<TestCase>> {
    set_archived(state, user, workspace_id, project_id, &case_ref, true).await
}

/// Bring an archived test case back to the library.
#[utoipa::path(
    post,
    path = "/v1/workspaces/{workspace_id}/projects/{project_id}/cases/{case_id}/restore",
    tag = tags::TEST_CASES,
    security(("session" = [])),
    params(
        ("workspace_id" = Uuid, Path, description = "Workspace id"),
        ("project_id" = Uuid, Path, description = "Project id"),
        ("case_id" = String, Path, description = "Test case id, or its key such as `CHK-T12`"),
    ),
    responses(
        (status = 200, description = "Test case restored", body = TestCase),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "Caller may not write tests", body = ErrorBody),
        (status = 404, description = "Workspace, project or test case not found", body = ErrorBody),
        (status = 409, description = "The project is archived", body = ErrorBody),
    )
)]
pub async fn restore(
    State(state): State<AppState>,
    user: CurrentUser,
    Path((workspace_id, project_id, case_ref)): Path<(Uuid, Uuid, String)>,
) -> ApiResult<Json<TestCase>> {
    set_archived(state, user, workspace_id, project_id, &case_ref, false).await
}

/// Copy a test case into a new one, in the same folder. The copy starts at
/// version 1 as a draft, titled "… (copy)", and remembers its origin in
/// `source_meta.duplicated_from`.
#[utoipa::path(
    post,
    path = "/v1/workspaces/{workspace_id}/projects/{project_id}/cases/{case_id}/duplicate",
    tag = tags::TEST_CASES,
    security(("session" = [])),
    params(
        ("workspace_id" = Uuid, Path, description = "Workspace id"),
        ("project_id" = Uuid, Path, description = "Project id"),
        ("case_id" = String, Path, description = "Test case id, or its key such as `CHK-T12`"),
    ),
    responses(
        (status = 201, description = "The new test case", body = TestCase),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "Caller may not write tests", body = ErrorBody),
        (status = 404, description = "Workspace, project or test case not found", body = ErrorBody),
        (status = 409, description = "The project is archived", body = ErrorBody),
    )
)]
pub async fn duplicate(
    State(state): State<AppState>,
    user: CurrentUser,
    Path((workspace_id, project_id, case_ref)): Path<(Uuid, Uuid, String)>,
) -> ApiResult<(StatusCode, Json<TestCase>)> {
    let project = project_for(
        &state,
        &user,
        workspace_id,
        project_id,
        Permission::WriteTests,
    )
    .await?;

    let mut tx = state.db.begin().await?;
    let source_id = resolve_case(&mut *tx, &project, &case_ref).await?;
    let (row, steps, links) = load_case(&mut tx, project.id, source_id).await?;
    let mut content = row.content(steps, links);
    let suffix = " (copy)";
    let max_title = crate::domain::test_case::TITLE_MAX - suffix.len();
    content.title = format!(
        "{}{suffix}",
        content.title.chars().take(max_title).collect::<String>()
    );
    content.status = Status::Draft;
    // An owner who has left the workspace does not carry over to the copy.
    if let Some(owner_id) = content.owner_id
        && db::workspaces::find_role(&mut *tx, workspace_id, owner_id)
            .await?
            .is_none()
    {
        content.owner_id = None;
    }

    let number = db::test_cases::allocate_numbers(&mut *tx, project.id, 1).await?;
    let (case_id, key) = db::test_cases::insert(
        &mut tx,
        NewCase {
            project_id: project.id,
            project_key: &project.key,
            number,
            folder_id: row.folder_id,
            content: &content,
            source: Source::Manual,
            source_meta: Some(json!({ "duplicated_from": row.key })),
            change: ChangeKind::Created,
            actor_id: Some(user.id),
            at: None,
        },
    )
    .await?;
    db::audit::record(
        &mut *tx,
        AuditEntry {
            workspace_id,
            actor_id: user.id,
            action: "test_case.duplicated",
            entity_type: "test_case",
            entity_id: case_id,
            metadata: json!({ "project_id": project.id, "key": key, "from": row.key }),
        },
    )
    .await?;
    let case = load_test_case(&mut tx, project.id, case_id).await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(case)))
}

/// The same change applied to many cases at once.
#[derive(Debug, Deserialize, Validate, ToSchema)]
pub struct BulkUpdateRequest {
    /// 1 to 500 cases of this project.
    #[validate(length(min = 1, max = 500, message = "must list between 1 and 500 cases"))]
    pub case_ids: Vec<Uuid>,
    /// Move every case to this folder; `null` moves them to the root.
    #[serde(default, deserialize_with = "double_option")]
    #[schema(value_type = Option<Uuid>)]
    pub folder_id: Option<Option<Uuid>>,
    pub status: Option<Status>,
    pub priority: Option<Priority>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct BulkUpdateResult {
    /// Cases that actually changed (moved or got a new version).
    pub updated: usize,
}

/// Move many cases to a folder and set their status or priority, all in one
/// transaction. A status or priority change creates a version of each case
/// it changes; bulk edits do not check versions.
#[utoipa::path(
    post,
    path = "/v1/workspaces/{workspace_id}/projects/{project_id}/cases/bulk",
    tag = tags::TEST_CASES,
    security(("session" = [])),
    params(
        ("workspace_id" = Uuid, Path, description = "Workspace id"),
        ("project_id" = Uuid, Path, description = "Project id"),
    ),
    request_body = BulkUpdateRequest,
    responses(
        (status = 200, description = "Every case was updated", body = BulkUpdateResult),
        (status = 400, description = "Malformed request body", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "Caller may not write tests", body = ErrorBody),
        (status = 404, description = "Workspace or project not found", body = ErrorBody),
        (status = 409, description = "The project is archived", body = ErrorBody),
        (status = 422, description = "No change requested, unknown folder, or cases not in the project", body = ErrorBody),
    )
)]
pub async fn bulk_update(
    State(state): State<AppState>,
    user: CurrentUser,
    Path((workspace_id, project_id)): Path<(Uuid, Uuid)>,
    ValidatedJson(body): ValidatedJson<BulkUpdateRequest>,
) -> ApiResult<Json<BulkUpdateResult>> {
    let project = project_for(
        &state,
        &user,
        workspace_id,
        project_id,
        Permission::WriteTests,
    )
    .await?;
    if body.folder_id.is_none() && body.status.is_none() && body.priority.is_none() {
        return Err(ApiError::invalid_field(
            "case_ids",
            "say what to change: folder_id, status or priority",
        ));
    }
    let mut ids = body.case_ids.clone();
    ids.sort_unstable();
    ids.dedup();

    let mut tx = state.db.begin().await?;
    let locked = db::test_cases::lock(&mut *tx, project.id, &ids).await?;
    if locked.len() != ids.len() {
        return Err(ApiError::invalid_field(
            "case_ids",
            format!(
                "{} of the cases are not in this project",
                ids.len() - locked.len()
            ),
        ));
    }

    let mut updated = std::collections::HashSet::new();
    if body.status.is_some() || body.priority.is_some() {
        let rows = db::test_cases::find_many(&mut *tx, project.id, &ids).await?;
        let mut steps = db::test_cases::steps_of_many(&mut *tx, &ids).await?;
        let mut links = db::test_cases::links_of_many(&mut *tx, &ids).await?;
        for row in rows {
            let current = row.content(
                steps.remove(&row.id).unwrap_or_default(),
                links.remove(&row.id).unwrap_or_default(),
            );
            let mut next = current.clone();
            if let Some(status) = body.status {
                next.status = status;
            }
            if let Some(priority) = body.priority {
                next.priority = priority;
            }
            if next != current {
                db::test_cases::save_content(
                    &mut tx,
                    row.id,
                    row.version,
                    &current,
                    &next,
                    VersionMeta::now(ChangeKind::BulkEdited, user.id),
                )
                .await?;
                updated.insert(row.id);
            }
        }
    }
    if let Some(folder_id) = body.folder_id {
        check_folder(&mut tx, project.id, folder_id).await?;
        let before = db::test_cases::find_many(&mut *tx, project.id, &ids).await?;
        db::test_cases::set_folder(&mut *tx, project.id, &ids, folder_id, user.id).await?;
        updated.extend(
            before
                .iter()
                .filter(|row| row.folder_id != folder_id)
                .map(|row| row.id),
        );
    }

    db::audit::record(
        &mut *tx,
        AuditEntry {
            workspace_id,
            actor_id: user.id,
            action: "test_cases.bulk_updated",
            entity_type: "project",
            entity_id: project.id,
            metadata: json!({
                "case_ids": ids,
                "folder_id": body.folder_id,
                "status": body.status,
                "priority": body.priority,
                "updated": updated.len(),
            }),
        },
    )
    .await?;
    tx.commit().await?;
    Ok(Json(BulkUpdateResult {
        updated: updated.len(),
    }))
}
