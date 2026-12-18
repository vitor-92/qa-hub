//! The numbers on the dashboard.

use axum::{
    Json,
    extract::{Path, State},
};
use serde::Serialize;
use serde_json::Value;
use time::OffsetDateTime;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::{
    auth::CurrentUser,
    db,
    domain::{
        Permission,
        reports::{FlakyConfig, StatusCounts},
    },
    error::{ApiResult, ErrorBody},
    http::{tags, test_cycles::reports::flaky_cases},
    state::AppState,
};

/// The cycle the "latest pass rate" tile describes.
#[derive(Debug, Serialize, ToSchema)]
pub struct LatestCycle {
    pub id: Uuid,
    #[schema(example = "CHK-C3")]
    pub key: String,
    pub name: String,
    pub counts: StatusCounts,
    pub pass_rate: Option<f64>,
    pub progress: f64,
}

/// One entry of the activity feed, from the audit log.
#[derive(Debug, Serialize, ToSchema)]
pub struct Activity {
    pub id: Uuid,
    /// Dotted verb such as `test_execution.result_recorded`.
    pub action: String,
    pub entity_type: String,
    pub entity_id: Uuid,
    /// What the audit entry recorded, such as keys and statuses.
    #[schema(value_type = Object)]
    pub metadata: Value,
    pub actor_name: Option<String>,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct Dashboard {
    /// Cycles neither done nor archived, in active projects.
    pub active_cycles: i64,
    /// The most recently created cycle that has executions.
    pub latest_cycle: Option<LatestCycle>,
    /// Active cases currently over the flaky threshold, workspace-wide.
    pub flaky_cases: usize,
    /// The latest changes, newest first. Step-by-step recording is left out.
    pub recent_activity: Vec<Activity>,
}

/// Activity that is too fine-grained for the feed.
const QUIET_ACTIONS: [&str; 1] = ["test_execution.step_recorded"];

/// Test execution numbers and recent activity of a workspace.
#[utoipa::path(
    get,
    path = "/v1/workspaces/{workspace_id}/dashboard",
    tag = tags::WORKSPACES,
    security(("session" = [])),
    params(("workspace_id" = Uuid, Path, description = "Workspace id")),
    responses(
        (status = 200, description = "Dashboard numbers", body = Dashboard),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 404, description = "Workspace not found or caller is not a member", body = ErrorBody),
    )
)]
pub async fn get(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(workspace_id): Path<Uuid>,
) -> ApiResult<Json<Dashboard>> {
    user.authorize(&state, workspace_id, Permission::Read)
        .await?;
    let active_cycles = db::reports::active_cycle_count(&state.db, workspace_id).await?;
    let latest_cycle = match db::reports::latest_cycle(&state.db, workspace_id).await? {
        Some((id, key, name)) => {
            let counts = db::test_cycles::counts(&state.db, id).await?;
            Some(LatestCycle {
                id,
                key,
                name,
                pass_rate: counts.pass_rate(),
                progress: counts.progress(),
                counts,
            })
        }
        None => None,
    };
    let flaky_cases = flaky_cases(&state, workspace_id, None, FlakyConfig::default())
        .await?
        .iter()
        .filter(|case| case.score.flaky)
        .count();
    let quiet: Vec<String> = QUIET_ACTIONS.iter().map(|a| (*a).to_owned()).collect();
    let recent_activity = db::reports::recent_activity(&state.db, workspace_id, &quiet, 8)
        .await?
        .into_iter()
        .map(|row| Activity {
            id: row.id,
            action: row.action,
            entity_type: row.entity_type,
            entity_id: row.entity_id,
            metadata: row.metadata,
            actor_name: row.actor_name,
            created_at: row.created_at,
        })
        .collect();
    Ok(Json(Dashboard {
        active_cycles,
        latest_cycle,
        flaky_cases,
        recent_activity,
    }))
}
