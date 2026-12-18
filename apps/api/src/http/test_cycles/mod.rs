//! Test cycles, their executions, evidence files and the reports built on
//! them.
//!
//! Every route lives under `/v1/workspaces/{workspace_id}/projects/{project_id}`.
//! Reading needs `Permission::Read`; planning a cycle (creating and editing
//! it, choosing its cases, assigning and refreshing executions) needs
//! `Permission::ManageCycles`; recording results and evidence needs
//! `Permission::ExecuteTests`. An archived cycle, like an archived project,
//! is read-only.

pub mod cycles;
pub mod evidence;
pub mod executions;
pub mod reports;

use serde::Serialize;
use time::{Date, OffsetDateTime};
use utoipa::ToSchema;
use uuid::Uuid;

use super::test_cases::{UserRef, project_for};
use crate::{
    auth::CurrentUser,
    db::{
        self,
        projects::ProjectRow,
        test_cycles::{CycleRow, CycleWithCounts},
        test_executions::ExecutionRow,
    },
    domain::{
        Permission,
        execution::{CycleStatus, ExecutionStatus, is_cycle_key},
        reports::StatusCounts,
        test_case::{Link, Priority},
    },
    error::{ApiError, ApiResult},
    state::AppState,
};

/// A test cycle with the status counts of its executions.
#[derive(Debug, Serialize, ToSchema)]
pub struct TestCycle {
    pub id: Uuid,
    pub project_id: Uuid,
    #[schema(example = "CHK-C3")]
    pub key: String,
    #[schema(example = "Release 2.3 smoke")]
    pub name: String,
    pub description: String,
    pub status: CycleStatus,
    /// Where the cycle runs, e.g. `staging`.
    #[schema(example = "staging")]
    pub environment: String,
    /// The build or version under test.
    #[schema(example = "2.3.0-rc1")]
    pub build: String,
    /// `YYYY-MM-DD`.
    #[schema(example = "2026-12-01")]
    pub planned_start: Option<String>,
    /// `YYYY-MM-DD`, not before `planned_start`.
    pub planned_end: Option<String>,
    pub owner: Option<UserRef>,
    pub counts: StatusCounts,
    pub total: i64,
    /// Passed ÷ (passed + failed + blocked), from 0 to 1; `null` before any
    /// such result.
    pub pass_rate: Option<f64>,
    /// Share of executions with a final result (skipped included), 0 to 1.
    pub progress: f64,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    pub updated_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339::option")]
    pub archived_at: Option<OffsetDateTime>,
}

impl TestCycle {
    fn from_parts(row: CycleRow, counts: StatusCounts) -> Self {
        Self {
            id: row.id,
            project_id: row.project_id,
            key: row.key,
            name: row.name,
            description: row.description,
            status: row.status,
            environment: row.environment,
            build: row.build,
            planned_start: row.planned_start.map(format_date),
            planned_end: row.planned_end.map(format_date),
            owner: UserRef::from_parts(row.owner_id, row.owner_name),
            total: counts.total(),
            pass_rate: counts.pass_rate(),
            progress: counts.progress(),
            counts,
            created_at: row.created_at,
            updated_at: row.updated_at,
            archived_at: row.archived_at,
        }
    }
}

impl From<CycleWithCounts> for TestCycle {
    fn from(value: CycleWithCounts) -> Self {
        Self::from_parts(value.cycle, value.counts)
    }
}

/// One case in a cycle: a row of the cycle's table.
#[derive(Debug, Serialize, ToSchema)]
pub struct TestExecutionSummary {
    pub id: Uuid,
    pub cycle_id: Uuid,
    pub case_id: Uuid,
    #[schema(example = "CHK-T12")]
    pub case_key: String,
    pub case_title: String,
    pub case_priority: Priority,
    pub folder_id: Option<Uuid>,
    /// The case version this execution runs.
    pub case_version: i32,
    /// The case's current version; newer than `case_version` when the case
    /// changed after it was added, and "refresh" would move to it.
    pub latest_case_version: i32,
    pub assignee: Option<UserRef>,
    /// The latest attempt's status; `not_run` before the first one.
    pub status: ExecutionStatus,
    /// How many attempts were made.
    pub attempts: i32,
    pub executed_by: Option<UserRef>,
    #[serde(with = "time::serde::rfc3339::option")]
    pub executed_at: Option<OffsetDateTime>,
    pub defects: Vec<Link>,
}

impl TestExecutionSummary {
    fn from_parts(row: ExecutionRow, defects: Vec<Link>) -> Self {
        Self {
            id: row.id,
            cycle_id: row.cycle_id,
            case_id: row.case_id,
            case_key: row.case_key,
            case_title: row.case_title,
            case_priority: row.case_priority,
            folder_id: row.case_folder_id,
            case_version: row.case_version,
            latest_case_version: row.latest_case_version,
            assignee: UserRef::from_parts(row.assignee_id, row.assignee_name),
            status: row.status,
            attempts: row.attempts,
            executed_by: UserRef::from_parts(row.executed_by, row.executed_by_name),
            executed_at: row.executed_at,
            defects,
        }
    }
}

/// Executions with their defect links.
async fn summaries(
    state: &AppState,
    rows: Vec<ExecutionRow>,
) -> ApiResult<Vec<TestExecutionSummary>> {
    let ids: Vec<Uuid> = rows.iter().map(|row| row.id).collect();
    let mut defects = db::test_executions::defects_of_many(&state.db, &ids).await?;
    Ok(rows
        .into_iter()
        .map(|row| {
            let links = defects.remove(&row.id).unwrap_or_default();
            TestExecutionSummary::from_parts(row, links)
        })
        .collect())
}

/// What a request is about to do to a cycle, which decides whether an
/// archived cycle allows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Access {
    Read,
    /// Any change, which an archived cycle refuses.
    Write,
}

/// Authorizes the caller, loads the project and resolves the `{cycle_id}`
/// segment: an id or a key such as `CHK-C3`.
pub(crate) async fn cycle_for(
    state: &AppState,
    user: &CurrentUser,
    workspace_id: Uuid,
    project_id: Uuid,
    cycle_ref: &str,
    permission: Permission,
) -> ApiResult<(ProjectRow, CycleRow)> {
    let project = project_for(state, user, workspace_id, project_id, permission).await?;
    let cycle = find_cycle(state, &project, cycle_ref).await?;
    let access = if permission == Permission::Read {
        Access::Read
    } else {
        Access::Write
    };
    if access == Access::Write && cycle.archived_at.is_some() {
        return Err(ApiError::Conflict(
            "the cycle is archived; restore it to change it".into(),
        ));
    }
    Ok((project, cycle))
}

async fn find_cycle(
    state: &AppState,
    project: &ProjectRow,
    cycle_ref: &str,
) -> ApiResult<CycleRow> {
    let id = if let Ok(id) = Uuid::parse_str(cycle_ref) {
        id
    } else {
        let key = cycle_ref.trim().to_ascii_uppercase();
        if !is_cycle_key(&key) {
            return Err(ApiError::NotFound("test cycle"));
        }
        db::test_cycles::find_id_by_key(&state.db, project.id, &key)
            .await?
            .ok_or(ApiError::NotFound("test cycle"))?
    };
    db::test_cycles::find(&state.db, project.id, id)
        .await?
        .ok_or(ApiError::NotFound("test cycle"))
}

/// Authorizes the caller and loads an execution of the project with its
/// cycle. Changes to an execution of an archived cycle are refused.
pub(crate) async fn execution_for(
    state: &AppState,
    user: &CurrentUser,
    workspace_id: Uuid,
    project_id: Uuid,
    execution_id: Uuid,
    permission: Permission,
) -> ApiResult<(ProjectRow, CycleRow, ExecutionRow)> {
    let project = project_for(state, user, workspace_id, project_id, permission).await?;
    let execution = db::test_executions::find(&state.db, project.id, execution_id)
        .await?
        .ok_or(ApiError::NotFound("execution"))?;
    let cycle = db::test_cycles::find(&state.db, project.id, execution.cycle_id)
        .await?
        .ok_or(ApiError::NotFound("execution"))?;
    if permission != Permission::Read && cycle.archived_at.is_some() {
        return Err(ApiError::Conflict(
            "the cycle is archived; restore it to change its executions".into(),
        ));
    }
    Ok((project, cycle, execution))
}

/// `YYYY-MM-DD`.
fn format_date(date: Date) -> String {
    format!(
        "{:04}-{:02}-{:02}",
        date.year(),
        u8::from(date.month()),
        date.day()
    )
}

/// Parses a `YYYY-MM-DD` date sent for `field`.
fn parse_date(field: &str, raw: &str) -> ApiResult<Date> {
    let invalid = || ApiError::invalid_field(field, "must be a date as YYYY-MM-DD");
    let mut parts = raw.trim().splitn(3, '-');
    let (Some(year), Some(month), Some(day)) = (parts.next(), parts.next(), parts.next()) else {
        return Err(invalid());
    };
    if year.len() != 4 || month.len() != 2 || day.len() != 2 {
        return Err(invalid());
    }
    let year: i32 = year.parse().map_err(|_| invalid())?;
    let month: u8 = month.parse().map_err(|_| invalid())?;
    let day: u8 = day.parse().map_err(|_| invalid())?;
    let month = time::Month::try_from(month).map_err(|_| invalid())?;
    Date::from_calendar_date(year, month, day).map_err(|_| invalid())
}

/// A list query value such as `passed,failed`, checked against the names.
fn status_list(raw: Option<&str>) -> ApiResult<Vec<String>> {
    let Some(raw) = raw else {
        return Ok(Vec::new());
    };
    raw.split(',')
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(|value| {
            ExecutionStatus::parse(value)
                .map(|status| status.as_str().to_owned())
                .ok_or_else(|| {
                    ApiError::invalid_field("status", format!("{value:?} is not a known status"))
                })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_parse_strictly_and_format_back() {
        let date = parse_date("planned_start", "2026-02-28").unwrap();
        assert_eq!(format_date(date), "2026-02-28");
        for bad in ["2026-02-30", "2026-2-28", "28/02/2026", "", "2026-13-01"] {
            assert!(parse_date("planned_start", bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn status_lists_are_checked() {
        assert_eq!(
            status_list(Some("passed, failed")).unwrap(),
            ["passed", "failed"]
        );
        assert!(status_list(Some("green")).is_err());
        assert!(status_list(None).unwrap().is_empty());
    }
}
