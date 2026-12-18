use axum::{Json, extract::State};
use serde::Serialize;
use utoipa::ToSchema;

use super::tags;
use crate::{
    error::{ApiResult, ErrorBody},
    state::AppState,
};

#[derive(Debug, Serialize, ToSchema)]
pub struct Health {
    #[schema(example = "ok")]
    pub status: &'static str,
    #[schema(example = "0.1.0")]
    pub version: &'static str,
}

const OK: Health = Health {
    status: "ok",
    version: env!("CARGO_PKG_VERSION"),
};

/// Liveness probe: the process is up and serving HTTP.
#[utoipa::path(
    get,
    path = "/health",
    tag = tags::HEALTH,
    responses((status = 200, description = "Process is alive", body = Health))
)]
pub async fn live() -> Json<Health> {
    Json(OK)
}

/// Readiness probe: the process can reach its database.
#[utoipa::path(
    get,
    path = "/ready",
    tag = tags::HEALTH,
    responses(
        (status = 200, description = "Ready to serve traffic", body = Health),
        (status = 500, description = "A dependency is unavailable", body = ErrorBody),
    )
)]
pub async fn ready(State(state): State<AppState>) -> ApiResult<Json<Health>> {
    sqlx::query_scalar!("select 1 as one")
        .fetch_one(&state.db)
        .await?;
    Ok(Json(OK))
}
