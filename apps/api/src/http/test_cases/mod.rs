//! The test case library of a project: folders, test cases, their history,
//! bulk edits and CSV import and export.
//!
//! Every route lives under `/v1/workspaces/{workspace_id}/projects/{project_id}`.
//! Reading needs `Permission::Read` and changing needs
//! `Permission::WriteTests`; a project of another workspace is a 404, and
//! test cases of an archived project are read-only.

pub mod cases;
pub mod folders;
pub mod history;
pub mod transfer;

use serde::Serialize;
use serde_json::Value;
use time::OffsetDateTime;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::{
    auth::CurrentUser,
    db::{self, projects::ProjectRow, test_cases::CaseRow},
    domain::{
        Permission,
        test_case::{
            Automation, CaseContent, CaseType, Link, Priority, Problem, Source, Status, Step,
        },
    },
    error::{ApiError, ApiResult, FieldError},
    state::AppState,
};

/// A user mentioned by a record, such as a case's owner or a version's author.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct UserRef {
    pub id: Uuid,
    #[schema(example = "Ana Souza")]
    pub name: String,
}

impl UserRef {
    pub(crate) fn from_parts(id: Option<Uuid>, name: Option<String>) -> Option<Self> {
        Some(Self {
            id: id?,
            name: name?,
        })
    }
}

/// A test case with its steps and links.
#[derive(Debug, Serialize, ToSchema)]
pub struct TestCase {
    pub id: Uuid,
    pub project_id: Uuid,
    #[schema(example = "CHK-T12")]
    pub key: String,
    /// `null` when the case is at the project root.
    pub folder_id: Option<Uuid>,
    #[schema(example = "Pix payment fails when the QR code has expired")]
    pub title: String,
    pub objective: String,
    pub preconditions: String,
    pub priority: Priority,
    pub status: Status,
    #[serde(rename = "type")]
    pub case_type: CaseType,
    pub automation: Automation,
    pub labels: Vec<String>,
    pub estimated_minutes: Option<i32>,
    pub owner: Option<UserRef>,
    pub steps: Vec<Step>,
    pub links: Vec<Link>,
    pub source: Source,
    /// Where the case came from, such as the AI run that generated it.
    #[schema(value_type = Option<Object>)]
    pub source_meta: Option<Value>,
    /// Send it back when updating; it changes with every edit of the content.
    pub version: i32,
    pub created_by: Option<UserRef>,
    pub updated_by: Option<UserRef>,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    pub updated_at: OffsetDateTime,
    /// When the case was archived; `null` while it is active.
    #[serde(with = "time::serde::rfc3339::option")]
    pub archived_at: Option<OffsetDateTime>,
}

impl TestCase {
    fn from_parts(row: CaseRow, steps: Vec<Step>, links: Vec<Link>) -> Self {
        Self {
            id: row.id,
            project_id: row.project_id,
            key: row.key,
            folder_id: row.folder_id,
            title: row.title,
            objective: row.objective,
            preconditions: row.preconditions,
            priority: row.priority,
            status: row.status,
            case_type: row.case_type,
            automation: row.automation,
            labels: row.labels,
            estimated_minutes: row.estimated_minutes,
            owner: UserRef::from_parts(row.owner_id, row.owner_name),
            steps,
            links,
            source: row.source,
            source_meta: row.source_meta,
            version: row.version,
            created_by: UserRef::from_parts(row.created_by, row.created_by_name),
            updated_by: UserRef::from_parts(row.updated_by, row.updated_by_name),
            created_at: row.created_at,
            updated_at: row.updated_at,
            archived_at: row.archived_at,
        }
    }
}

/// Authorizes the caller and loads the project, which must belong to the
/// workspace. Writes to an archived project are refused.
pub(crate) async fn project_for(
    state: &AppState,
    user: &CurrentUser,
    workspace_id: Uuid,
    project_id: Uuid,
    permission: Permission,
) -> ApiResult<ProjectRow> {
    user.authorize(state, workspace_id, permission).await?;
    let project = db::projects::find(&state.db, workspace_id, project_id)
        .await?
        .ok_or(ApiError::NotFound("project"))?;
    if permission != Permission::Read && project.archived_at.is_some() {
        return Err(ApiError::ProjectArchived);
    }
    Ok(project)
}

/// The id named by a `{case_id}` path segment: a UUID, or a key such as
/// `CHK-T12` (any case).
pub(crate) async fn resolve_case(
    db: impl sqlx::PgExecutor<'_>,
    project: &ProjectRow,
    case_ref: &str,
) -> ApiResult<Uuid> {
    if let Ok(id) = Uuid::parse_str(case_ref) {
        return Ok(id);
    }
    db::test_cases::find_id_by_key(db, project.id, &case_ref.trim().to_ascii_uppercase())
        .await?
        .ok_or(ApiError::NotFound("test case"))
}

/// A case with its steps and links, read with `conn` (inside the caller's
/// transaction when there is one).
pub(crate) async fn load_case(
    conn: &mut sqlx::PgConnection,
    project_id: Uuid,
    case_id: Uuid,
) -> ApiResult<(CaseRow, Vec<Step>, Vec<Link>)> {
    let row = db::test_cases::find(&mut *conn, project_id, case_id)
        .await?
        .ok_or(ApiError::NotFound("test case"))?;
    let steps = db::test_cases::steps(&mut *conn, case_id).await?;
    let links = db::test_cases::links(&mut *conn, case_id).await?;
    Ok((row, steps, links))
}

pub(crate) async fn load_test_case(
    conn: &mut sqlx::PgConnection,
    project_id: Uuid,
    case_id: Uuid,
) -> ApiResult<TestCase> {
    let (row, steps, links) = load_case(conn, project_id, case_id).await?;
    Ok(TestCase::from_parts(row, steps, links))
}

/// Normalizes the content and checks every rule, including that the owner
/// belongs to the workspace.
pub(crate) async fn validated(
    conn: &mut sqlx::PgConnection,
    workspace_id: Uuid,
    content: CaseContent,
) -> ApiResult<CaseContent> {
    let content = content.normalized();
    let mut fields: Vec<FieldError> = content
        .problems()
        .into_iter()
        .map(|Problem { field, message }| FieldError::new(field, message))
        .collect();
    if let Some(owner_id) = content.owner_id
        && db::workspaces::find_role(&mut *conn, workspace_id, owner_id)
            .await?
            .is_none()
    {
        fields.push(FieldError::new(
            "owner_id",
            "must be a member of the workspace",
        ));
    }
    if fields.is_empty() {
        Ok(content)
    } else {
        Err(ApiError::Validation(fields))
    }
}

/// Checks that `folder_id`, when given, is a folder of the project. Takes the
/// project's folder lock first, so the folder cannot be deleted before the
/// caller's transaction files a case in it.
pub(crate) async fn check_folder(
    conn: &mut sqlx::PgConnection,
    project_id: Uuid,
    folder_id: Option<Uuid>,
) -> ApiResult<()> {
    let Some(folder_id) = folder_id else {
        return Ok(());
    };
    db::test_folders::lock_tree(&mut *conn, project_id).await?;
    if db::test_folders::find(&mut *conn, project_id, folder_id)
        .await?
        .is_none()
    {
        return Err(ApiError::invalid_field(
            "folder_id",
            "is not a folder of this project",
        ));
    }
    Ok(())
}
