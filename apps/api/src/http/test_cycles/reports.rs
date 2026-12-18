//! Reports: a cycle's results and its exports, the project's trend,
//! requirement coverage and flaky tests.

use std::collections::BTreeMap;

use axum::{
    Json,
    extract::{Path, Query, State, rejection::QueryRejection},
    http::{HeaderMap, HeaderValue, header},
    response::{IntoResponse, Response},
};
use serde::{Deserialize, Serialize};
use time::{Duration, OffsetDateTime, format_description::well_known::Rfc3339};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::{TestCycle, TestExecutionSummary, cycle_for, format_date, summaries};
use crate::{
    auth::CurrentUser,
    db::{
        self,
        projects::ProjectRow,
        reports::DailyResults,
        test_cycles::{CycleFilter, CycleRow},
        test_executions::ExecutionFilter,
    },
    domain::{
        Permission,
        cycle_export::{CycleExport, ExportExecution},
        execution::{CycleStatus, ExecutionStatus},
        reports::{
            CoverageStatus, FlakyConfig, FlakyScore, StatusCounts, coverage_status, flaky_score,
        },
        test_case::{LinkKind, Priority},
    },
    error::{ApiError, ApiResult, ErrorBody},
    http::{
        tags,
        test_cases::{UserRef, project_for},
    },
    state::AppState,
};

/// Counts of one group (an assignee, a priority) with its pass rate.
#[derive(Debug, Serialize, ToSchema)]
pub struct GroupCounts {
    pub counts: StatusCounts,
    pub total: i64,
    pub pass_rate: Option<f64>,
}

impl From<StatusCounts> for GroupCounts {
    fn from(counts: StatusCounts) -> Self {
        Self {
            total: counts.total(),
            pass_rate: counts.pass_rate(),
            counts,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AssigneeCounts {
    /// `null` for executions assigned to nobody.
    pub assignee: Option<UserRef>,
    #[serde(flatten)]
    pub counts: GroupCounts,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PriorityCounts {
    pub priority: Priority,
    #[serde(flatten)]
    pub counts: GroupCounts,
}

/// Results recorded on one day (UTC).
#[derive(Debug, Serialize, ToSchema)]
pub struct DayCounts {
    /// `YYYY-MM-DD`.
    pub day: String,
    pub counts: StatusCounts,
    pub total: i64,
}

impl From<DailyResults> for DayCounts {
    fn from(day: DailyResults) -> Self {
        Self {
            day: format_date(day.day),
            total: day.counts.total(),
            counts: day.counts,
        }
    }
}

/// Everything the cycle report shows.
#[derive(Debug, Serialize, ToSchema)]
pub struct CycleReport {
    pub cycle: TestCycle,
    pub by_assignee: Vec<AssigneeCounts>,
    /// Most important first.
    pub by_priority: Vec<PriorityCounts>,
    /// Failed and blocked executions with their defects.
    pub problems: Vec<TestExecutionSummary>,
    /// Attempts with a final result per day, re-runs included.
    pub timeline: Vec<DayCounts>,
}

async fn cycle_report_data(
    state: &AppState,
    user: &CurrentUser,
    workspace_id: Uuid,
    project_id: Uuid,
    cycle_ref: &str,
) -> ApiResult<CycleReport> {
    let (_, cycle) = cycle_for(
        state,
        user,
        workspace_id,
        project_id,
        cycle_ref,
        Permission::Read,
    )
    .await?;
    let counts = db::test_cycles::counts(&state.db, cycle.id).await?;
    let by_assignee = db::reports::cycle_by_assignee(&state.db, cycle.id)
        .await?
        .into_iter()
        .map(|(id, name, counts)| AssigneeCounts {
            assignee: UserRef::from_parts(id, name),
            counts: counts.into(),
        })
        .collect();
    let by_priority = db::reports::cycle_by_priority(&state.db, cycle.id)
        .await?
        .into_iter()
        .map(|(priority, counts)| PriorityCounts {
            priority,
            counts: counts.into(),
        })
        .collect();
    let problem_rows = db::test_executions::list(
        &state.db,
        cycle.id,
        &ExecutionFilter {
            statuses: vec!["failed".into(), "blocked".into()],
            ..ExecutionFilter::default()
        },
    )
    .await?;
    let problems = summaries(state, problem_rows).await?;
    let timeline = db::reports::cycle_timeline(&state.db, cycle.id)
        .await?
        .into_iter()
        .map(DayCounts::from)
        .collect();
    Ok(CycleReport {
        cycle: TestCycle::from_parts(cycle, counts),
        by_assignee,
        by_priority,
        problems,
        timeline,
    })
}

/// The report of one cycle: status breakdown, results by assignee and by
/// priority, failed and blocked executions, and the execution timeline.
#[utoipa::path(
    get,
    path = "/v1/workspaces/{workspace_id}/projects/{project_id}/cycles/{cycle_id}/report",
    tag = tags::REPORTS,
    security(("session" = [])),
    params(
        ("workspace_id" = Uuid, Path, description = "Workspace id"),
        ("project_id" = Uuid, Path, description = "Project id"),
        ("cycle_id" = String, Path, description = "Cycle id, or its key such as `CHK-C3`"),
    ),
    responses(
        (status = 200, description = "The cycle report", body = CycleReport),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 404, description = "Workspace, project or cycle not found", body = ErrorBody),
    )
)]
pub async fn cycle_report(
    State(state): State<AppState>,
    user: CurrentUser,
    Path((workspace_id, project_id, cycle_ref)): Path<(Uuid, Uuid, String)>,
) -> ApiResult<Json<CycleReport>> {
    Ok(Json(
        cycle_report_data(&state, &user, workspace_id, project_id, &cycle_ref).await?,
    ))
}

#[derive(Debug, Clone, Copy, Default, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ExportFormat {
    #[default]
    Csv,
    Markdown,
    Html,
}

#[derive(Debug, Default, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ExportQuery {
    /// `csv` (default), `markdown` or `html` (a printable page).
    #[param(inline)]
    pub format: Option<ExportFormat>,
}

fn cycle_status_label(status: CycleStatus) -> &'static str {
    match status {
        CycleStatus::Planned => "Planned",
        CycleStatus::InProgress => "In progress",
        CycleStatus::Done => "Done",
    }
}

fn priority_label(priority: Priority) -> &'static str {
    match priority {
        Priority::Critical => "Critical",
        Priority::High => "High",
        Priority::Medium => "Medium",
        Priority::Low => "Low",
    }
}

fn timestamp(at: OffsetDateTime) -> String {
    at.format(&Rfc3339).unwrap_or_default()
}

/// Export a cycle report as CSV (one row per execution), Markdown or a
/// printable HTML page.
#[utoipa::path(
    get,
    path = "/v1/workspaces/{workspace_id}/projects/{project_id}/cycles/{cycle_id}/report/export",
    tag = tags::REPORTS,
    security(("session" = [])),
    params(
        ("workspace_id" = Uuid, Path, description = "Workspace id"),
        ("project_id" = Uuid, Path, description = "Project id"),
        ("cycle_id" = String, Path, description = "Cycle id, or its key such as `CHK-C3`"),
        ExportQuery,
    ),
    responses(
        (status = 200, description = "The file: text/csv, text/markdown or text/html", content_type = "text/csv", body = String),
        (status = 400, description = "Malformed query string", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 404, description = "Workspace, project or cycle not found", body = ErrorBody),
    )
)]
pub async fn export_cycle_report(
    State(state): State<AppState>,
    user: CurrentUser,
    Path((workspace_id, project_id, cycle_ref)): Path<(Uuid, Uuid, String)>,
    query: Result<Query<ExportQuery>, QueryRejection>,
) -> ApiResult<Response> {
    let Query(query) = query.map_err(|rejection| ApiError::BadRequest(rejection.body_text()))?;
    let (project, cycle) = cycle_for(
        &state,
        &user,
        workspace_id,
        project_id,
        &cycle_ref,
        Permission::Read,
    )
    .await?;
    let export = cycle_export(&state, &project, &cycle).await?;

    let format = query.format.unwrap_or_default();
    let (body, content_type, extension) = match format {
        ExportFormat::Csv => (
            export.to_csv().map_err(|e| ApiError::Internal(e.into()))?,
            "text/csv; charset=utf-8",
            "csv",
        ),
        ExportFormat::Markdown => (
            export.to_markdown().into_bytes(),
            "text/markdown; charset=utf-8",
            "md",
        ),
        ExportFormat::Html => (
            export.to_html().into_bytes(),
            "text/html; charset=utf-8",
            "html",
        ),
    };
    let mut headers = HeaderMap::new();
    headers.insert(header::CONTENT_TYPE, HeaderValue::from_static(content_type));
    // The HTML page is meant to be opened and printed; the others download.
    let disposition = match format {
        ExportFormat::Html => "inline",
        _ => "attachment",
    };
    headers.insert(
        header::CONTENT_DISPOSITION,
        HeaderValue::from_str(&format!(
            "{disposition}; filename=\"{}-report.{extension}\"",
            cycle.key
        ))
        .map_err(|e| ApiError::Internal(e.into()))?,
    );
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    // The page carries its own inline styles and nothing else.
    headers.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static("default-src 'none'; style-src 'unsafe-inline'"),
    );
    Ok((headers, body).into_response())
}

#[derive(Debug, Default, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct TrendQuery {
    /// Days of daily counts, 7 to 180. Default 30.
    pub days: Option<i64>,
}

/// A cycle's place in the trend.
#[derive(Debug, Serialize, ToSchema)]
pub struct CyclePoint {
    pub id: Uuid,
    pub key: String,
    pub name: String,
    pub status: CycleStatus,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    pub counts: StatusCounts,
    pub total: i64,
    pub pass_rate: Option<f64>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TrendReport {
    /// The latest cycles (at most 20), oldest first.
    pub cycles: Vec<CyclePoint>,
    /// One entry per day, oldest first, days without results included.
    pub daily: Vec<DayCounts>,
}

/// Pass rate per cycle over time, and results recorded per day.
#[utoipa::path(
    get,
    path = "/v1/workspaces/{workspace_id}/projects/{project_id}/reports/trend",
    tag = tags::REPORTS,
    security(("session" = [])),
    params(
        ("workspace_id" = Uuid, Path, description = "Workspace id"),
        ("project_id" = Uuid, Path, description = "Project id"),
        TrendQuery,
    ),
    responses(
        (status = 200, description = "The trend", body = TrendReport),
        (status = 400, description = "Malformed query string", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 404, description = "Workspace or project not found", body = ErrorBody),
        (status = 422, description = "`days` out of range", body = ErrorBody),
    )
)]
pub async fn trend(
    State(state): State<AppState>,
    user: CurrentUser,
    Path((workspace_id, project_id)): Path<(Uuid, Uuid)>,
    query: Result<Query<TrendQuery>, QueryRejection>,
) -> ApiResult<Json<TrendReport>> {
    let Query(query) = query.map_err(|rejection| ApiError::BadRequest(rejection.body_text()))?;
    let days = query.days.unwrap_or(30);
    if !(7..=180).contains(&days) {
        return Err(ApiError::invalid_field("days", "must be between 7 and 180"));
    }
    let project = project_for(&state, &user, workspace_id, project_id, Permission::Read).await?;
    let mut cycles: Vec<CyclePoint> =
        db::test_cycles::list(&state.db, project.id, &CycleFilter::default())
            .await?
            .into_iter()
            .take(20)
            .map(|c| CyclePoint {
                id: c.cycle.id,
                key: c.cycle.key,
                name: c.cycle.name,
                status: c.cycle.status,
                created_at: c.cycle.created_at,
                total: c.counts.total(),
                pass_rate: c.counts.pass_rate(),
                counts: c.counts,
            })
            .collect();
    cycles.reverse();

    let today = OffsetDateTime::now_utc().date();
    let first = today - Duration::days(days - 1);
    let recorded: BTreeMap<_, _> =
        db::reports::project_daily(&state.db, project.id, first.midnight().assume_utc())
            .await?
            .into_iter()
            .map(|day| (day.day, day.counts))
            .collect();
    let daily = (0..days)
        .map(|offset| {
            let day = first + Duration::days(offset);
            let counts = recorded.get(&day).copied().unwrap_or_default();
            DayCounts {
                day: format_date(day),
                total: counts.total(),
                counts,
            }
        })
        .collect();
    Ok(Json(TrendReport { cycles, daily }))
}

/// A case covering a requirement, with its latest result in any cycle.
#[derive(Debug, Serialize, ToSchema)]
pub struct CoveringCase {
    pub id: Uuid,
    pub key: String,
    pub title: String,
    /// `null` when the case was never executed.
    pub latest_status: Option<ExecutionStatus>,
    #[serde(with = "time::serde::rfc3339::option")]
    pub latest_at: Option<OffsetDateTime>,
}

/// A requirement or issue linked from test cases.
#[derive(Debug, Serialize, ToSchema)]
pub struct Requirement {
    pub kind: LinkKind,
    #[serde(rename = "ref")]
    pub reference: String,
    pub title: String,
    pub status: CoverageStatus,
    pub cases: Vec<CoveringCase>,
}

#[derive(Debug, Default, Serialize, ToSchema)]
pub struct CoverageTotals {
    pub passing: usize,
    pub failing: usize,
    pub uncovered: usize,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CoverageReport {
    pub totals: CoverageTotals,
    /// Failing first, then uncovered, then passing.
    pub requirements: Vec<Requirement>,
}

/// For each requirement or issue linked from the project's active cases,
/// the cases covering it and their latest results: failing, passing, or
/// uncovered (some covering case has no result yet).
#[utoipa::path(
    get,
    path = "/v1/workspaces/{workspace_id}/projects/{project_id}/reports/coverage",
    tag = tags::REPORTS,
    security(("session" = [])),
    params(
        ("workspace_id" = Uuid, Path, description = "Workspace id"),
        ("project_id" = Uuid, Path, description = "Project id"),
    ),
    responses(
        (status = 200, description = "Requirement coverage", body = CoverageReport),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 404, description = "Workspace or project not found", body = ErrorBody),
    )
)]
pub async fn coverage(
    State(state): State<AppState>,
    user: CurrentUser,
    Path((workspace_id, project_id)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<CoverageReport>> {
    let project = project_for(&state, &user, workspace_id, project_id, Permission::Read).await?;
    let mut requirements: Vec<Requirement> = Vec::new();
    for row in db::reports::coverage(&state.db, project.id).await? {
        let case = CoveringCase {
            id: row.case_id,
            key: row.case_key,
            title: row.case_title,
            latest_status: row.latest_status,
            latest_at: row.latest_at,
        };
        match requirements.last_mut() {
            Some(last) if last.kind == row.kind && last.reference == row.reference => {
                if last.title.is_empty() {
                    last.title = row.title;
                }
                last.cases.push(case);
            }
            _ => requirements.push(Requirement {
                kind: row.kind,
                reference: row.reference,
                title: row.title,
                status: CoverageStatus::Uncovered,
                cases: vec![case],
            }),
        }
    }
    let mut totals = CoverageTotals::default();
    for requirement in &mut requirements {
        let latest: Vec<Option<ExecutionStatus>> =
            requirement.cases.iter().map(|c| c.latest_status).collect();
        requirement.status = coverage_status(&latest);
        match requirement.status {
            CoverageStatus::Passing => totals.passing += 1,
            CoverageStatus::Failing => totals.failing += 1,
            CoverageStatus::Uncovered => totals.uncovered += 1,
        }
    }
    let rank = |status: CoverageStatus| match status {
        CoverageStatus::Failing => 0,
        CoverageStatus::Uncovered => 1,
        CoverageStatus::Passing => 2,
    };
    requirements.sort_by_key(|r| rank(r.status));
    Ok(Json(CoverageReport {
        totals,
        requirements,
    }))
}

#[derive(Debug, Default, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct FlakyQuery {
    /// Most recent passed or failed attempts looked at, 3 to 50. Default 10.
    pub window: Option<usize>,
    /// Flip rate from which a case is flaky, 0.1 to 1. Default 0.4.
    pub threshold: Option<f64>,
}

/// One attempt in a flaky case's recent history.
#[derive(Debug, Serialize, ToSchema)]
pub struct FlakyAttempt {
    pub status: ExecutionStatus,
    pub cycle_key: String,
    #[serde(with = "time::serde::rfc3339")]
    pub executed_at: OffsetDateTime,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct FlakyCase {
    pub case_id: Uuid,
    pub key: String,
    pub title: String,
    pub score: FlakyScore,
    /// The attempts in the window, oldest first.
    pub recent: Vec<FlakyAttempt>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct FlakyReport {
    pub window: usize,
    pub min_attempts: usize,
    pub threshold: f64,
    /// Cases whose results changed at least once in the window, most
    /// unstable first; `score.flaky` marks those over the threshold.
    pub cases: Vec<FlakyCase>,
}

/// Scores every active case of the workspace (or of one project) from its
/// passed and failed attempts. Shared with the dashboard.
pub(crate) async fn flaky_cases(
    state: &AppState,
    workspace_id: Uuid,
    project_id: Option<Uuid>,
    config: FlakyConfig,
) -> ApiResult<Vec<FlakyCase>> {
    let rows = db::reports::verdict_attempts(&state.db, workspace_id, project_id).await?;
    let mut cases: Vec<FlakyCase> = Vec::new();
    let mut start = 0;
    while start < rows.len() {
        let case_id = rows[start].case_id;
        let end = rows[start..]
            .iter()
            .position(|row| row.case_id != case_id)
            .map_or(rows.len(), |offset| start + offset);
        let group = &rows[start..end];
        start = end;
        let statuses: Vec<ExecutionStatus> = group.iter().map(|row| row.status).collect();
        let score = flaky_score(&statuses, config);
        if score.flips == 0 {
            continue;
        }
        let first = &group[0];
        cases.push(FlakyCase {
            case_id,
            key: first.case_key.clone(),
            title: first.case_title.clone(),
            score,
            recent: group[group.len().saturating_sub(config.window)..]
                .iter()
                .map(|row| FlakyAttempt {
                    status: row.status,
                    cycle_key: row.cycle_key.clone(),
                    executed_at: row.executed_at,
                })
                .collect(),
        });
    }
    cases.sort_by(|a, b| {
        b.score
            .flip_rate
            .total_cmp(&a.score.flip_rate)
            .then(b.score.attempts.cmp(&a.score.attempts))
            .then(a.key.cmp(&b.key))
    });
    Ok(cases)
}

/// Cases whose recent results flip between passed and failed across
/// cycles and re-runs. See `domain::reports::flaky_score` for the score.
#[utoipa::path(
    get,
    path = "/v1/workspaces/{workspace_id}/projects/{project_id}/reports/flaky",
    tag = tags::REPORTS,
    security(("session" = [])),
    params(
        ("workspace_id" = Uuid, Path, description = "Workspace id"),
        ("project_id" = Uuid, Path, description = "Project id"),
        FlakyQuery,
    ),
    responses(
        (status = 200, description = "Unstable cases, most unstable first", body = FlakyReport),
        (status = 400, description = "Malformed query string", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 404, description = "Workspace or project not found", body = ErrorBody),
        (status = 422, description = "`window` or `threshold` out of range", body = ErrorBody),
    )
)]
pub async fn flaky(
    State(state): State<AppState>,
    user: CurrentUser,
    Path((workspace_id, project_id)): Path<(Uuid, Uuid)>,
    query: Result<Query<FlakyQuery>, QueryRejection>,
) -> ApiResult<Json<FlakyReport>> {
    let Query(query) = query.map_err(|rejection| ApiError::BadRequest(rejection.body_text()))?;
    let defaults = FlakyConfig::default();
    let window = query.window.unwrap_or(defaults.window);
    let config = FlakyConfig {
        window,
        threshold: query.threshold.unwrap_or(defaults.threshold),
        min_attempts: defaults.min_attempts.min(window),
    };
    if !(3..=50).contains(&config.window) {
        return Err(ApiError::invalid_field(
            "window",
            "must be between 3 and 50",
        ));
    }
    if !(0.1..=1.0).contains(&config.threshold) {
        return Err(ApiError::invalid_field(
            "threshold",
            "must be between 0.1 and 1",
        ));
    }
    let project = project_for(&state, &user, workspace_id, project_id, Permission::Read).await?;
    let cases = flaky_cases(&state, workspace_id, Some(project.id), config).await?;
    Ok(Json(FlakyReport {
        window: config.window,
        min_attempts: config.min_attempts,
        threshold: config.threshold,
        cases,
    }))
}

/// The cycle report as the exports render it.
pub(crate) async fn cycle_export(
    state: &AppState,
    project: &ProjectRow,
    cycle: &CycleRow,
) -> ApiResult<CycleExport> {
    let counts = db::test_cycles::counts(&state.db, cycle.id).await?;
    let rows = db::test_executions::list(&state.db, cycle.id, &ExecutionFilter::default()).await?;
    let executions = summaries(state, rows).await?;
    let by_assignee = db::reports::cycle_by_assignee(&state.db, cycle.id)
        .await?
        .into_iter()
        .map(|(_, name, counts)| (name.unwrap_or_else(|| "Unassigned".into()), counts))
        .collect();
    let period = match (cycle.planned_start, cycle.planned_end) {
        (Some(start), Some(end)) => format!("{} – {}", format_date(start), format_date(end)),
        (Some(start), None) => format!("from {}", format_date(start)),
        (None, Some(end)) => format!("until {}", format_date(end)),
        (None, None) => String::new(),
    };
    Ok(CycleExport {
        key: cycle.key.clone(),
        name: cycle.name.clone(),
        project: format!("{} ({})", project.name, project.key),
        status: cycle_status_label(cycle.status).into(),
        environment: cycle.environment.clone(),
        build: cycle.build.clone(),
        period,
        generated_at: timestamp(OffsetDateTime::now_utc()),
        counts,
        by_assignee,
        executions: executions
            .into_iter()
            .map(|e| ExportExecution {
                case_key: e.case_key,
                case_title: e.case_title,
                priority: priority_label(e.case_priority).into(),
                assignee: e.assignee.map(|a| a.name).unwrap_or_default(),
                status: e.status,
                attempts: e.attempts,
                executed_by: e.executed_by.map(|u| u.name).unwrap_or_default(),
                executed_at: e.executed_at.map(timestamp).unwrap_or_default(),
                case_version: e.case_version,
                defects: e.defects.into_iter().map(|d| d.reference).collect(),
            })
            .collect(),
    })
}
