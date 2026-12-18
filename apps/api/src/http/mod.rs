//! HTTP surface: routes, middleware and the OpenAPI document.

mod agent_runs;
mod auth;
mod dashboard;
mod documents;
mod dto;
mod health;
mod integrations;
mod projects;
mod test_cases;
mod test_cycles;
mod test_data;
mod validation;
mod workspaces;

use std::time::Duration;

use axum::{
    Router,
    extract::DefaultBodyLimit,
    http::{HeaderName, HeaderValue, Method, StatusCode, header},
};
use tower_http::{
    catch_panic::CatchPanicLayer,
    compression::CompressionLayer,
    cors::{AllowOrigin, CorsLayer},
    request_id::{MakeRequestUuid, PropagateRequestIdLayer, SetRequestIdLayer},
    timeout::TimeoutLayer,
    trace::TraceLayer,
};
use utoipa::{
    Modify, OpenApi,
    openapi::security::{ApiKey, ApiKeyValue, SecurityScheme},
};
use utoipa_axum::{router::OpenApiRouter, routes};
use utoipa_scalar::{Scalar, Servable};

use crate::{auth::SESSION_COOKIE, state::AppState};

const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);
const REQUEST_ID_HEADER: HeaderName = HeaderName::from_static("x-request-id");

/// Tag names used to group operations in the OpenAPI document.
mod tags {
    pub const HEALTH: &str = "health";
    pub const AUTH: &str = "auth";
    pub const WORKSPACES: &str = "workspaces";
    pub const PROJECTS: &str = "projects";
    pub const TEST_CASES: &str = "test-cases";
    pub const TEST_CYCLES: &str = "test-cycles";
    pub const REPORTS: &str = "reports";
    pub const AGENTS: &str = "agents";
}

#[derive(OpenApi)]
#[openapi(
    info(
        title = "QA Hub API",
        description = "Test management, test data and AI-assisted quality tooling for QA teams."
    ),
    modifiers(&SessionCookie),
    tags(
        (name = tags::HEALTH, description = "Liveness and readiness probes"),
        (name = tags::AUTH, description = "Sign up, sign in and the current session"),
        (name = tags::WORKSPACES, description = "Workspaces and their members"),
        (name = tags::PROJECTS, description = "Projects inside a workspace"),
        (name = tags::TEST_CASES, description = "The test case library of a project: folders, cases, versions, bulk edits and CSV"),
        (name = tags::TEST_CYCLES, description = "Test cycles, their executions, step results, re-runs, defects and evidence files"),
        (name = tags::REPORTS, description = "Cycle reports and exports, trends, requirement coverage and flaky tests"),
        (name = tags::AGENTS, description = "AI agent runs: start, follow over SSE, cancel, and save generated cases"),
    ),
    // Input shapes of the agent tasks, for `StartAgentRunRequest.input`.
    components(schemas(
        crate::domain::agent_run::GenerateTestCasesInput,
        crate::domain::agent_run::DesignTestsFromRepositoryInput,
        crate::domain::agent_run::AuditRepositoryInput,
        crate::domain::agent_run::PlanTestGapsInput,
        crate::domain::agent_run::WriteTestDocumentationInput,
    ))
)]
struct ApiDoc;

struct SessionCookie;

impl Modify for SessionCookie {
    fn modify(&self, openapi: &mut utoipa::openapi::OpenApi) {
        let components = openapi.components.get_or_insert_default();
        components.add_security_scheme(
            "session",
            SecurityScheme::ApiKey(ApiKey::Cookie(ApiKeyValue::new(SESSION_COOKIE))),
        );
    }
}

fn api_router() -> OpenApiRouter<AppState> {
    OpenApiRouter::with_openapi(ApiDoc::openapi())
        .routes(routes!(health::live))
        .routes(routes!(health::ready))
        .routes(routes!(auth::register))
        .routes(routes!(auth::login))
        .routes(routes!(auth::logout))
        .routes(routes!(auth::me))
        .routes(routes!(workspaces::list, workspaces::create))
        .routes(routes!(workspaces::get))
        .routes(routes!(workspaces::list_members, workspaces::add_member))
        .routes(routes!(
            workspaces::update_member,
            workspaces::remove_member
        ))
        .routes(routes!(projects::list, projects::create))
        .routes(routes!(projects::update))
        .merge(test_data::router())
        .merge(integrations::router())
        .merge(documents::router())
        .routes(routes!(
            test_cases::folders::list,
            test_cases::folders::create
        ))
        .routes(routes!(
            test_cases::folders::rename,
            test_cases::folders::delete
        ))
        .routes(routes!(test_cases::folders::move_folder))
        .routes(routes!(test_cases::cases::list, test_cases::cases::create))
        .routes(routes!(test_cases::cases::bulk_update))
        .routes(routes!(test_cases::transfer::export))
        .routes(routes!(test_cases::transfer::import))
        .routes(routes!(test_cases::cases::get, test_cases::cases::update))
        .routes(routes!(test_cases::cases::archive))
        .routes(routes!(test_cases::cases::restore))
        .routes(routes!(test_cases::cases::duplicate))
        .routes(routes!(test_cases::history::list))
        .routes(routes!(test_cases::history::get))
        .routes(routes!(test_cases::history::restore))
        .routes(routes!(dashboard::get))
        .routes(routes!(
            test_cycles::cycles::list,
            test_cycles::cycles::create
        ))
        .routes(routes!(
            test_cycles::cycles::get,
            test_cycles::cycles::update
        ))
        .routes(routes!(test_cycles::cycles::archive))
        .routes(routes!(test_cycles::cycles::restore))
        .routes(routes!(
            test_cycles::executions::list,
            test_cycles::executions::add
        ))
        .routes(routes!(test_cycles::executions::bulk))
        .routes(routes!(test_cycles::reports::cycle_report))
        .routes(routes!(test_cycles::reports::export_cycle_report))
        .routes(routes!(
            test_cycles::executions::get,
            test_cycles::executions::update,
            test_cycles::executions::remove
        ))
        .routes(routes!(test_cycles::executions::refresh))
        .routes(routes!(test_cycles::executions::rerun))
        .routes(routes!(test_cycles::executions::record_step))
        .routes(routes!(test_cycles::executions::record_result))
        .routes(routes!(test_cycles::executions::set_defects))
        .routes(routes!(test_cycles::executions::bug_report))
        .routes(routes!(
            test_cycles::evidence::download,
            test_cycles::evidence::delete
        ))
        .routes(routes!(test_cycles::reports::trend))
        .routes(routes!(test_cycles::reports::coverage))
        .routes(routes!(test_cycles::reports::flaky))
        // Uploads enforce their own, configurable size cap while reading the
        // file, so axum's default 2 MiB body limit is lifted for this route.
        .merge(
            OpenApiRouter::new()
                .routes(routes!(test_cycles::evidence::upload))
                .layer(DefaultBodyLimit::disable()),
        )
        // AI agent runs
        .routes(routes!(agent_runs::runs::providers))
        .routes(routes!(agent_runs::runs::list, agent_runs::runs::start))
        .routes(routes!(agent_runs::runs::get))
        .routes(routes!(agent_runs::runs::cancel))
        .routes(routes!(agent_runs::events::events))
        .routes(routes!(agent_runs::save_cases::save_cases))
}

/// The OpenAPI document, generated from the same route definitions the server
/// uses. The TypeScript client is generated from this.
#[must_use]
pub fn openapi() -> utoipa::openapi::OpenApi {
    api_router().split_for_parts().1
}

/// Builds the complete application: routes, docs and the middleware stack.
pub fn router(state: AppState) -> Router {
    let (routes, openapi) = api_router().split_for_parts();
    let cors = cors_layer(&state.config.cors_origins);

    routes
        .merge(Scalar::with_url("/docs", openapi))
        .with_state(state)
        // Layers run bottom-up on the request: the request id is assigned
        // first so every log line of the request carries it.
        .layer(CompressionLayer::new())
        .layer(cors)
        .layer(TimeoutLayer::with_status_code(
            StatusCode::GATEWAY_TIMEOUT,
            REQUEST_TIMEOUT,
        ))
        .layer(CatchPanicLayer::new())
        .layer(PropagateRequestIdLayer::new(REQUEST_ID_HEADER))
        .layer(TraceLayer::new_for_http())
        .layer(SetRequestIdLayer::new(REQUEST_ID_HEADER, MakeRequestUuid))
}

fn cors_layer(origins: &[String]) -> CorsLayer {
    let origins: Vec<HeaderValue> = origins
        .iter()
        .filter_map(|origin| origin.parse().ok())
        .collect();

    CorsLayer::new()
        .allow_origin(AllowOrigin::list(origins))
        .allow_methods([
            Method::GET,
            Method::POST,
            Method::PUT,
            Method::PATCH,
            Method::DELETE,
        ])
        .allow_headers([header::CONTENT_TYPE, header::ACCEPT])
        .allow_credentials(true)
}
