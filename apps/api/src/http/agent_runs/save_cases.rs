use std::collections::HashSet;

use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use utoipa::ToSchema;
use uuid::Uuid;
use validator::Validate;

use super::load_run;
use crate::{
    auth::CurrentUser,
    db::{self, audit::AuditEntry, test_cases::NewCase},
    domain::{
        Permission,
        agent_run::{AgentRunStatus, CaseEdits, generated_case_content, generated_cases},
        test_case::{ChangeKind, Source},
    },
    error::{ApiError, ApiResult, ErrorBody, FieldError},
    http::{
        tags,
        test_cases::{check_folder, project_for},
        validation::ValidatedJson,
    },
    state::AppState,
};

/// Most cases saved in one request; generation tasks produce at most 60.
const SELECTION_MAX: usize = 100;

/// One generated case to save.
#[derive(Debug, Deserialize, ToSchema)]
pub struct CaseSelection {
    /// Position of the case in the run's `output.testCases`, from 0.
    pub index: usize,
    /// Changes made while reviewing it.
    #[serde(default)]
    pub edits: Option<CaseEdits>,
}

#[derive(Debug, Deserialize, Validate, ToSchema)]
pub struct SaveGeneratedCasesRequest {
    /// Folder of the project to file the cases in; omit for the root.
    #[serde(default)]
    pub folder_id: Option<Uuid>,
    pub cases: Vec<CaseSelection>,
}

/// A library case created from a generated one.
#[derive(Debug, Serialize, ToSchema)]
pub struct SavedCase {
    /// Position in the run's `output.testCases`.
    pub index: usize,
    pub id: Uuid,
    #[schema(example = "CHK-T24")]
    pub key: String,
    pub title: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct SaveGeneratedCasesResult {
    pub created: Vec<SavedCase>,
}

/// Save generated test cases to the library of a project. The selected cases
/// are created as drafts with `source = ai` and `source_meta` naming the run,
/// in one transaction: all of them or none.
#[utoipa::path(
    post,
    path = "/v1/workspaces/{workspace_id}/projects/{project_id}/agent-runs/{run_id}/save-cases",
    operation_id = "save_generated_cases",
    tag = tags::AGENTS,
    security(("session" = [])),
    params(
        ("workspace_id" = Uuid, Path, description = "Workspace id"),
        ("project_id" = Uuid, Path, description = "Project whose library receives the cases"),
        ("run_id" = Uuid, Path, description = "A succeeded run of `generate-test-cases` or `design-tests-from-repository`"),
    ),
    request_body = SaveGeneratedCasesRequest,
    responses(
        (status = 201, description = "Cases created, in the order selected", body = SaveGeneratedCasesResult),
        (status = 400, description = "Malformed request body", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "Caller may not write tests", body = ErrorBody),
        (status = 404, description = "Workspace, project or run not found", body = ErrorBody),
        (status = 409, description = "The run did not succeed or does not generate cases, or the project is archived", body = ErrorBody),
        (status = 422, description = "Unknown or repeated index, an unknown folder, or an edited case that breaks a rule", body = ErrorBody),
    )
)]
pub async fn save_cases(
    State(state): State<AppState>,
    user: CurrentUser,
    Path((workspace_id, project_id, run_id)): Path<(Uuid, Uuid, Uuid)>,
    ValidatedJson(body): ValidatedJson<SaveGeneratedCasesRequest>,
) -> ApiResult<(StatusCode, Json<SaveGeneratedCasesResult>)> {
    let project = project_for(
        &state,
        &user,
        workspace_id,
        project_id,
        Permission::WriteTests,
    )
    .await?;
    let run = load_run(&state, workspace_id, run_id).await?;
    if !run.task.generates_cases() {
        return Err(ApiError::Conflict(format!(
            "{} runs do not generate test cases",
            run.task.as_str()
        )));
    }
    if run.status != AgentRunStatus::Succeeded {
        return Err(ApiError::Conflict(
            "only a succeeded run's cases can be saved".to_owned(),
        ));
    }
    let generated = run
        .output
        .as_ref()
        .ok_or_else(|| ApiError::Conflict("the run has no output".to_owned()))
        .and_then(|output| generated_cases(output).map_err(ApiError::Conflict))?;

    if body.cases.is_empty() {
        return Err(ApiError::invalid_field("cases", "select at least one case"));
    }
    if body.cases.len() > SELECTION_MAX {
        return Err(ApiError::invalid_field(
            "cases",
            format!("at most {SELECTION_MAX} cases at a time"),
        ));
    }
    let mut fields = Vec::new();
    let mut seen = HashSet::new();
    let mut contents = Vec::with_capacity(body.cases.len());
    for (position, selection) in body.cases.iter().enumerate() {
        let Some(case) = generated.get(selection.index) else {
            fields.push(FieldError::new(
                format!("cases[{position}].index"),
                format!("the run generated {} cases", generated.len()),
            ));
            continue;
        };
        if !seen.insert(selection.index) {
            fields.push(FieldError::new(
                format!("cases[{position}].index"),
                "is selected twice",
            ));
            continue;
        }
        let content = generated_case_content(
            case,
            selection.edits.as_ref().unwrap_or(&CaseEdits::default()),
        );
        fields.extend(content.problems().into_iter().map(|problem| {
            FieldError::new(
                format!("cases[{position}].{}", problem.field),
                problem.message,
            )
        }));
        contents.push((selection.index, content));
    }
    if !fields.is_empty() {
        return Err(ApiError::Validation(fields));
    }

    let mut tx = state.db.begin().await?;
    check_folder(&mut tx, project.id, body.folder_id).await?;
    let count = i32::try_from(contents.len()).unwrap_or(i32::MAX);
    let first = db::test_cases::allocate_numbers(&mut *tx, project.id, count).await?;

    let mut created = Vec::with_capacity(contents.len());
    for (offset, (index, content)) in (0..).zip(contents) {
        let source_meta = json!({
            "run_id": run.id,
            "task": run.task,
            "provider": run.provider,
            "model": run.model,
            "index": index,
        });
        let (case_id, key) = db::test_cases::insert(
            &mut tx,
            NewCase {
                project_id: project.id,
                project_key: &project.key,
                number: first + offset,
                folder_id: body.folder_id,
                content: &content,
                source: Source::Ai,
                source_meta: Some(source_meta),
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
                metadata: json!({ "project_id": project.id, "key": key, "source": Source::Ai, "agent_run_id": run.id }),
            },
        )
        .await?;
        created.push(SavedCase {
            index,
            id: case_id,
            key,
            title: content.title,
        });
    }
    db::audit::record(
        &mut *tx,
        AuditEntry {
            workspace_id,
            actor_id: user.id,
            action: "agent_run.cases_saved",
            entity_type: "agent_run",
            entity_id: run.id,
            metadata: json!({
                "project_id": project.id,
                "keys": created.iter().map(|case| case.key.as_str()).collect::<Vec<_>>(),
            }),
        },
    )
    .await?;
    tx.commit().await?;

    Ok((
        StatusCode::CREATED,
        Json(SaveGeneratedCasesResult { created }),
    ))
}
