//! CSV export and import of test cases. The file format is in
//! [`crate::domain::case_csv`].

use std::collections::HashMap;

use axum::{
    Json,
    body::Body,
    extract::{Path, Query, State, rejection::QueryRejection},
    http::{HeaderMap, HeaderValue, header},
    response::{IntoResponse, Response},
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::{cases::CaseQuery, project_for};
use crate::{
    auth::CurrentUser,
    db::{
        self,
        audit::AuditEntry,
        test_cases::{CaseRow, NewCase, VersionMeta},
        test_folders::FolderRow,
    },
    domain::{
        Permission,
        case_csv::{self, ExportCase, ImportedCase, RowError},
        test_case::{CaseContent, ChangeKind, Source},
    },
    error::{ApiError, ApiResult, ErrorBody},
    http::tags,
    state::AppState,
};

/// Largest CSV file the import accepts.
pub const IMPORT_MAX_BYTES: usize = 2 * 1024 * 1024;
/// Most cases one export may hold.
pub const EXPORT_MAX_CASES: i64 = 10_000;

/// `/`-separated path of every folder, from the project root.
fn folder_paths(folders: &[FolderRow]) -> HashMap<Uuid, String> {
    let by_id: HashMap<Uuid, &FolderRow> = folders.iter().map(|f| (f.id, f)).collect();
    let mut paths = HashMap::new();
    for folder in folders {
        let mut names = vec![folder.name.as_str()];
        let mut parent = folder.parent_id;
        // The database prevents cycles; the bound only guards this loop.
        while let Some(id) = parent.filter(|_| names.len() <= folders.len()) {
            let Some(row) = by_id.get(&id) else { break };
            names.push(row.name.as_str());
            parent = row.parent_id;
        }
        names.reverse();
        paths.insert(folder.id, names.join("/"));
    }
    paths
}

/// Export the cases that match the list filters as CSV, one row per step.
#[utoipa::path(
    get,
    path = "/v1/workspaces/{workspace_id}/projects/{project_id}/cases/export",
    tag = tags::TEST_CASES,
    security(("session" = [])),
    params(
        ("workspace_id" = Uuid, Path, description = "Workspace id"),
        ("project_id" = Uuid, Path, description = "Project id"),
        CaseQuery,
    ),
    responses(
        (status = 200, description = "CSV file (UTF-8 with a byte order mark)", content_type = "text/csv", body = String),
        (status = 400, description = "Malformed query string", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 404, description = "Workspace or project not found", body = ErrorBody),
        (status = 422, description = "Unknown filter value, or more than 10000 cases match", body = ErrorBody),
    )
)]
pub async fn export(
    State(state): State<AppState>,
    user: CurrentUser,
    Path((workspace_id, project_id)): Path<(Uuid, Uuid)>,
    query: Result<Query<CaseQuery>, QueryRejection>,
) -> ApiResult<Response> {
    let Query(query) = query.map_err(|rejection| ApiError::BadRequest(rejection.body_text()))?;
    let project = project_for(&state, &user, workspace_id, project_id, Permission::Read).await?;

    let (filter, sort) = query.to_filter(&state.db, &project).await?;
    if db::test_cases::count(&state.db, project.id, &filter).await? > EXPORT_MAX_CASES {
        return Err(ApiError::invalid_field(
            "filters",
            "more than 10000 cases match; narrow the filters",
        ));
    }
    let order: Vec<Uuid> =
        db::test_cases::list(&state.db, project.id, &filter, sort, EXPORT_MAX_CASES, 0)
            .await?
            .into_iter()
            .map(|row| row.id)
            .collect();
    let mut rows: HashMap<Uuid, CaseRow> = db::test_cases::find_many(&state.db, project.id, &order)
        .await?
        .into_iter()
        .map(|row| (row.id, row))
        .collect();
    let mut steps = db::test_cases::steps_of_many(&state.db, &order).await?;
    let mut links = db::test_cases::links_of_many(&state.db, &order).await?;
    let paths = folder_paths(&db::test_folders::list(&state.db, project.id).await?);

    let cases: Vec<(String, String, CaseContent)> = order
        .iter()
        .filter_map(|id| rows.remove(id))
        .map(|row| {
            let path = row
                .folder_id
                .and_then(|id| paths.get(&id).cloned())
                .unwrap_or_default();
            let content = row.content(
                steps.remove(&row.id).unwrap_or_default(),
                links.remove(&row.id).unwrap_or_default(),
            );
            (row.key, path, content)
        })
        .collect();
    let export: Vec<ExportCase<'_>> = cases
        .iter()
        .map(|(key, folder_path, content)| ExportCase {
            key,
            folder_path,
            content,
        })
        .collect();
    let bytes = case_csv::write(&export).map_err(|e| ApiError::Internal(e.into()))?;

    let mut headers = HeaderMap::new();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("text/csv; charset=utf-8"),
    );
    let disposition = format!("attachment; filename=\"{}-test-cases.csv\"", project.key);
    headers.insert(
        header::CONTENT_DISPOSITION,
        HeaderValue::from_str(&disposition).map_err(|e| ApiError::Internal(e.into()))?,
    );
    Ok((headers, bytes).into_response())
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ImportQuery {
    /// Check the file and report what would happen, without writing anything.
    pub dry_run: Option<bool>,
}

/// What the import does with one case of the file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ImportAction {
    Create,
    Update,
    Unchanged,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ImportRow {
    /// Spreadsheet row where the case starts (the header is row 1).
    pub row: usize,
    /// The case's key: the existing one for updates, the new one once created.
    pub key: Option<String>,
    pub title: String,
    /// `/`-separated folder path; empty for the root.
    pub folder: String,
    pub steps: usize,
    pub action: ImportAction,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ImportError {
    pub row: usize,
    /// Column name, or `null` for a problem with the whole row or file.
    pub column: Option<String>,
    pub message: String,
}

impl From<RowError> for ImportError {
    fn from(error: RowError) -> Self {
        Self {
            row: error.row,
            column: error.column,
            message: error.message,
        }
    }
}

/// The outcome of an import. Nothing is written unless `applied` is true:
/// either the whole file is imported or none of it.
#[derive(Debug, Serialize, ToSchema)]
pub struct ImportReport {
    pub dry_run: bool,
    pub applied: bool,
    pub created: usize,
    pub updated: usize,
    pub unchanged: usize,
    /// Folders the import creates (or would create), parents first.
    pub folders_created: Vec<String>,
    pub errors: Vec<ImportError>,
    pub rows: Vec<ImportRow>,
}

/// The folders of a project by parent and lowercase name, plus the folders
/// an import adds.
struct FolderPlan {
    existing: HashMap<(Option<Uuid>, String), Uuid>,
    /// Names of existing folders, to show paths with their real spelling.
    names: HashMap<Uuid, String>,
    /// Paths to create, parents first, lowercase path -> display path.
    missing: Vec<(String, String)>,
}

impl FolderPlan {
    fn new(folders: &[FolderRow]) -> Self {
        Self {
            existing: folders
                .iter()
                .map(|f| ((f.parent_id, f.name.to_lowercase()), f.id))
                .collect(),
            names: folders.iter().map(|f| (f.id, f.name.clone())).collect(),
            missing: Vec::new(),
        }
    }

    fn is_missing(&self, path: &[String]) -> bool {
        !path.is_empty() && {
            let lower = path.join("/").to_lowercase();
            self.missing.iter().any(|(l, _)| *l == lower)
        }
    }

    /// The folder at `path`, or `None` for the root or a path that does not
    /// exist yet (which is then recorded as missing).
    fn resolve(&mut self, path: &[String]) -> Option<Uuid> {
        let mut parent: Option<Uuid> = None;
        let mut spelled: Vec<String> = Vec::new();
        for (depth, name) in path.iter().enumerate() {
            match self.existing.get(&(parent, name.to_lowercase())) {
                Some(id) => {
                    parent = Some(*id);
                    spelled.push(self.names.get(id).cloned().unwrap_or_else(|| name.clone()));
                }
                None => {
                    for end in depth + 1..=path.len() {
                        let mut segments = spelled.clone();
                        segments.extend(path[depth..end].iter().cloned());
                        let display = segments.join("/");
                        let lower = display.to_lowercase();
                        if !self.missing.iter().any(|(l, _)| *l == lower) {
                            self.missing.push((lower, display));
                        }
                    }
                    return None;
                }
            }
        }
        parent
    }
}

/// Import test cases from CSV, all or nothing.
///
/// The body is the CSV file itself (`Content-Type: text/csv`, at most 2 MiB).
/// A row whose Key is an existing case of this project updates that case:
/// the columns in the file replace its values and, when the content changes,
/// it gets a new version. Any other row creates a case. Missing folders are
/// created. The report lists every problem by row and column; when there is
/// any, or with `dry_run=true`, nothing is written.
///
/// Updates do not carry a version: like a bulk edit, an import applies to
/// the cases as they are when it runs, replacing edits made after the file
/// was exported.
#[utoipa::path(
    post,
    path = "/v1/workspaces/{workspace_id}/projects/{project_id}/cases/import",
    tag = tags::TEST_CASES,
    security(("session" = [])),
    params(
        ("workspace_id" = Uuid, Path, description = "Workspace id"),
        ("project_id" = Uuid, Path, description = "Project id"),
        ImportQuery,
    ),
    request_body(content = String, content_type = "text/csv", description = "The CSV file"),
    responses(
        (status = 200, description = "The file was checked; `applied` says whether it was imported", body = ImportReport),
        (status = 400, description = "Not sent as text/csv, or malformed query string", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "Caller may not write tests", body = ErrorBody),
        (status = 404, description = "Workspace or project not found", body = ErrorBody),
        (status = 409, description = "The project is archived", body = ErrorBody),
        (status = 413, description = "The file is larger than 2 MiB (`payload_too_large`)", body = ErrorBody),
    )
)]
pub async fn import(
    State(state): State<AppState>,
    user: CurrentUser,
    Path((workspace_id, project_id)): Path<(Uuid, Uuid)>,
    query: Result<Query<ImportQuery>, QueryRejection>,
    headers: HeaderMap,
    body: Body,
) -> ApiResult<Json<ImportReport>> {
    let Query(query) = query.map_err(|rejection| ApiError::BadRequest(rejection.body_text()))?;
    let project = project_for(
        &state,
        &user,
        workspace_id,
        project_id,
        Permission::WriteTests,
    )
    .await?;
    // A content type that browsers cannot send cross-site without a CORS
    // preflight, on top of the SameSite session cookie.
    let is_csv = headers
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| value.trim().to_ascii_lowercase().starts_with("text/csv"));
    if !is_csv {
        return Err(ApiError::BadRequest(
            "send the file as the request body with Content-Type: text/csv".into(),
        ));
    }
    let bytes = axum::body::to_bytes(body, IMPORT_MAX_BYTES)
        .await
        .map_err(|error| {
            let too_large = error
                .into_inner()
                .downcast_ref::<http_body_util::LengthLimitError>()
                .is_some();
            if too_large {
                ApiError::PayloadTooLarge("the file is larger than 2 MiB".into())
            } else {
                ApiError::BadRequest("the file could not be read".into())
            }
        })?;
    let dry_run = query.dry_run.unwrap_or(false);

    let parsed = case_csv::parse(&bytes);
    let mut errors = parsed.errors.clone();

    // Two rows for one key would both update the same case.
    let mut seen_keys = HashMap::new();
    for case in &parsed.cases {
        if let Some(key) = &case.key {
            let key = key.to_ascii_uppercase();
            if let Some(first) = seen_keys.insert(key.clone(), case.row) {
                errors.push(RowError {
                    row: case.row,
                    column: Some("Key".into()),
                    message: format!("{key} is also on row {first}"),
                });
            }
        }
    }

    let mut tx = state.db.begin().await?;
    db::test_folders::lock_tree(&mut *tx, project.id).await?;

    let keys: Vec<String> = seen_keys.into_keys().collect();
    let existing_ids = db::test_cases::ids_by_key(&mut *tx, project.id, &keys).await?;
    let update_ids: Vec<Uuid> = existing_ids.values().copied().collect();
    db::test_cases::lock(&mut *tx, project.id, &update_ids).await?;
    let mut current_rows: HashMap<Uuid, CaseRow> =
        db::test_cases::find_many(&mut *tx, project.id, &update_ids)
            .await?
            .into_iter()
            .map(|row| (row.id, row))
            .collect();
    let mut current_steps = db::test_cases::steps_of_many(&mut *tx, &update_ids).await?;
    let mut current_links = db::test_cases::links_of_many(&mut *tx, &update_ids).await?;

    let folders = db::test_folders::list(&mut *tx, project.id).await?;
    let paths = folder_paths(&folders);
    let mut plan = FolderPlan::new(&folders);

    let mut planned = Vec::with_capacity(parsed.cases.len());
    for case in &parsed.cases {
        let existing = case
            .key
            .as_ref()
            .and_then(|key| existing_ids.get(&key.to_ascii_uppercase()).copied())
            .and_then(|id| current_rows.remove(&id));
        let folder_path = case.folder_path.clone();
        let folder_id = folder_path.as_ref().and_then(|path| plan.resolve(path));

        let plan_row = match existing {
            Some(row) => {
                let current = row.content(
                    current_steps.remove(&row.id).unwrap_or_default(),
                    current_links.remove(&row.id).unwrap_or_default(),
                );
                let next = parsed.merge(&current, &case.content);
                for problem in next.problems() {
                    errors.push(RowError {
                        row: case.row,
                        column: None,
                        message: format!("{} {}", problem.field, problem.message),
                    });
                }
                let moves = folder_path.is_some()
                    && (folder_id != row.folder_id
                        || folder_path.as_ref().is_some_and(|p| plan.is_missing(p)));
                let action = if next != current || moves {
                    ImportAction::Update
                } else {
                    ImportAction::Unchanged
                };
                PlannedCase {
                    case,
                    existing: Some((row, current)),
                    content: next,
                    action,
                }
            }
            None => {
                if case.content.title.is_empty() {
                    errors.push(RowError {
                        row: case.row,
                        column: Some("Title".into()),
                        message: "a new test case needs a title".into(),
                    });
                }
                PlannedCase {
                    case,
                    existing: None,
                    content: case.content.clone(),
                    action: ImportAction::Create,
                }
            }
        };
        planned.push(plan_row);
    }

    errors.sort_by_key(|error| error.row);
    let folders_created: Vec<String> = plan.missing.iter().map(|(_, d)| d.clone()).collect();
    let mut report = ImportReport {
        dry_run,
        applied: false,
        created: count(&planned, ImportAction::Create),
        updated: count(&planned, ImportAction::Update),
        unchanged: count(&planned, ImportAction::Unchanged),
        folders_created,
        errors: errors.into_iter().map(ImportError::from).collect(),
        rows: planned
            .iter()
            .map(|p| ImportRow {
                row: p.case.row,
                key: p.existing.as_ref().map(|(row, _)| row.key.clone()),
                title: p.content.title.clone(),
                folder: display_folder(p, &paths),
                steps: p.content.steps.len(),
                action: p.action,
            })
            .collect(),
    };
    if dry_run || !report.errors.is_empty() {
        return Ok(Json(report));
    }

    apply(&mut tx, &project, user.id, &mut plan, &planned, &mut report).await?;
    db::audit::record(
        &mut *tx,
        AuditEntry {
            workspace_id,
            actor_id: user.id,
            action: "test_cases.imported",
            entity_type: "project",
            entity_id: project.id,
            metadata: json!({
                "created": report.created,
                "updated": report.updated,
                "unchanged": report.unchanged,
                "folders_created": report.folders_created,
            }),
        },
    )
    .await?;
    tx.commit().await?;
    report.applied = true;
    Ok(Json(report))
}

struct PlannedCase<'a> {
    case: &'a ImportedCase,
    /// The case this row updates, with its current content.
    existing: Option<(CaseRow, CaseContent)>,
    /// What the case will hold after the import.
    content: CaseContent,
    action: ImportAction,
}

fn count(planned: &[PlannedCase<'_>], action: ImportAction) -> usize {
    planned.iter().filter(|p| p.action == action).count()
}

fn display_folder(planned: &PlannedCase<'_>, paths: &HashMap<Uuid, String>) -> String {
    match (&planned.case.folder_path, &planned.existing) {
        (Some(path), _) => path.join("/"),
        (None, Some((row, _))) => row
            .folder_id
            .and_then(|id| paths.get(&id).cloned())
            .unwrap_or_default(),
        (None, None) => String::new(),
    }
}

async fn apply(
    conn: &mut sqlx::PgConnection,
    project: &db::projects::ProjectRow,
    actor_id: Uuid,
    plan: &mut FolderPlan,
    planned: &[PlannedCase<'_>],
    report: &mut ImportReport,
) -> ApiResult<()> {
    // Create missing folders, parents first, and remember them so the cases
    // below resolve to them.
    let missing = std::mem::take(&mut plan.missing);
    for (_, display) in &missing {
        let names: Vec<String> = display.split('/').map(ToOwned::to_owned).collect();
        let Some((name, parents)) = names.split_last() else {
            continue;
        };
        let parent_id = plan.resolve(parents);
        let folder = db::test_folders::insert(&mut *conn, project.id, parent_id, name).await?;
        plan.existing
            .insert((parent_id, name.to_lowercase()), folder.id);
        plan.names.insert(folder.id, folder.name);
    }

    let creates = planned
        .iter()
        .filter(|p| p.action == ImportAction::Create)
        .count();
    let mut next_number = if creates > 0 {
        let count = i32::try_from(creates).map_err(|e| ApiError::Internal(e.into()))?;
        db::test_cases::allocate_numbers(&mut *conn, project.id, count).await?
    } else {
        0
    };

    for (planned_case, row) in planned.iter().zip(report.rows.iter_mut()) {
        let folder_id = planned_case
            .case
            .folder_path
            .as_ref()
            .and_then(|path| plan.resolve(path));
        match (&planned_case.existing, planned_case.action) {
            (None, _) => {
                let mut meta = json!({ "csv_row": planned_case.case.row });
                if let Some(key) = &planned_case.case.key {
                    meta["original_key"] = json!(key);
                }
                let (_, key) = db::test_cases::insert(
                    &mut *conn,
                    NewCase {
                        project_id: project.id,
                        project_key: &project.key,
                        number: next_number,
                        folder_id,
                        content: &planned_case.content,
                        source: Source::Import,
                        source_meta: Some(meta),
                        change: ChangeKind::Imported,
                        actor_id: Some(actor_id),
                        at: None,
                    },
                )
                .await?;
                next_number += 1;
                row.key = Some(key);
            }
            (Some((existing, current)), ImportAction::Update) => {
                if planned_case.content != *current {
                    db::test_cases::save_content(
                        &mut *conn,
                        existing.id,
                        existing.version,
                        current,
                        &planned_case.content,
                        VersionMeta::now(ChangeKind::Imported, actor_id),
                    )
                    .await?;
                }
                if planned_case.case.folder_path.is_some() && folder_id != existing.folder_id {
                    db::test_cases::set_folder(
                        &mut *conn,
                        project.id,
                        &[existing.id],
                        folder_id,
                        actor_id,
                    )
                    .await?;
                }
            }
            (Some(_), _) => {}
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use time::OffsetDateTime;

    use super::*;

    fn folder(id: u128, parent: Option<u128>, name: &str) -> FolderRow {
        FolderRow {
            id: Uuid::from_u128(id),
            project_id: Uuid::nil(),
            parent_id: parent.map(Uuid::from_u128),
            name: name.into(),
            position: 0,
            created_at: OffsetDateTime::UNIX_EPOCH,
            updated_at: OffsetDateTime::UNIX_EPOCH,
            case_count: 0,
        }
    }

    #[test]
    fn folder_paths_join_ancestors() {
        let folders = [
            folder(1, None, "Payment"),
            folder(2, Some(1), "Pix"),
            folder(3, Some(2), "Refunds"),
        ];
        let paths = folder_paths(&folders);
        assert_eq!(paths[&Uuid::from_u128(3)], "Payment/Pix/Refunds");
        assert_eq!(paths[&Uuid::from_u128(1)], "Payment");
    }

    #[test]
    fn the_folder_plan_matches_names_ignoring_case_and_lists_missing_parents_first() {
        let folders = [folder(1, None, "Payment"), folder(2, Some(1), "Pix")];
        let mut plan = FolderPlan::new(&folders);
        let path = |p: &str| p.split('/').map(ToOwned::to_owned).collect::<Vec<_>>();

        assert_eq!(plan.resolve(&path("payment/PIX")), Some(Uuid::from_u128(2)));
        assert_eq!(plan.resolve(&[]), None);
        assert_eq!(plan.resolve(&path("PAYMENT/Boleto")), None);
        assert_eq!(plan.resolve(&path("Shipping/Express/Same day")), None);
        assert_eq!(plan.resolve(&path("shipping/express")), None);
        let missing: Vec<&str> = plan.missing.iter().map(|(_, d)| d.as_str()).collect();
        assert_eq!(
            missing,
            [
                "Payment/Boleto",
                "Shipping",
                "Shipping/Express",
                "Shipping/Express/Same day"
            ]
        );
        assert!(plan.is_missing(&path("Shipping")));
        assert!(!plan.is_missing(&path("Payment")));
    }
}
