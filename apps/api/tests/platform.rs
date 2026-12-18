//! Health probes and the generated OpenAPI document.

#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use axum::http::StatusCode;
use common::TestApp;
use sqlx::PgPool;

#[sqlx::test]
async fn health_and_readiness_report_ok(db: PgPool) {
    let app = TestApp::new(db);

    let live = app.get("/health", None).await;
    let ready = app.get("/ready", None).await;

    assert_eq!(live.status, StatusCode::OK);
    assert_eq!(live.body["status"], "ok");
    assert_eq!(ready.status, StatusCode::OK);
}

#[sqlx::test]
async fn unknown_routes_are_404(db: PgPool) {
    let app = TestApp::new(db);
    assert_eq!(
        app.get("/v1/nope", None).await.status,
        StatusCode::NOT_FOUND
    );
}

/// Every operation is documented, and every operation except the public ones
/// declares the session requirement. This catches a new route that was wired
/// into the router but left out of the contract the web client is built from.
#[test]
fn openapi_documents_every_route_and_its_security() {
    let doc = serde_json::to_value(qa_hub_api::http::openapi()).unwrap();
    let paths = doc["paths"].as_object().unwrap();

    let public = ["/health", "/ready", "/v1/auth/register", "/v1/auth/login"];
    for expected in [
        "/health",
        "/ready",
        "/v1/auth/register",
        "/v1/auth/login",
        "/v1/auth/logout",
        "/v1/me",
        "/v1/workspaces",
        "/v1/workspaces/{workspace_id}",
        "/v1/workspaces/{workspace_id}/members",
        "/v1/workspaces/{workspace_id}/members/{user_id}",
        "/v1/workspaces/{workspace_id}/projects",
        "/v1/workspaces/{workspace_id}/projects/{project_id}",
        "/v1/workspaces/{workspace_id}/projects/{project_id}/folders",
        "/v1/workspaces/{workspace_id}/projects/{project_id}/folders/{folder_id}",
        "/v1/workspaces/{workspace_id}/projects/{project_id}/folders/{folder_id}/move",
        "/v1/workspaces/{workspace_id}/projects/{project_id}/cases",
        "/v1/workspaces/{workspace_id}/projects/{project_id}/cases/bulk",
        "/v1/workspaces/{workspace_id}/projects/{project_id}/cases/export",
        "/v1/workspaces/{workspace_id}/projects/{project_id}/cases/import",
        "/v1/workspaces/{workspace_id}/projects/{project_id}/cases/{case_id}",
        "/v1/workspaces/{workspace_id}/projects/{project_id}/cases/{case_id}/archive",
        "/v1/workspaces/{workspace_id}/projects/{project_id}/cases/{case_id}/restore",
        "/v1/workspaces/{workspace_id}/projects/{project_id}/cases/{case_id}/duplicate",
        "/v1/workspaces/{workspace_id}/projects/{project_id}/cases/{case_id}/versions",
        "/v1/workspaces/{workspace_id}/projects/{project_id}/cases/{case_id}/versions/{version}",
        "/v1/workspaces/{workspace_id}/projects/{project_id}/cases/{case_id}/versions/{version}/restore",
        "/v1/workspaces/{workspace_id}/dashboard",
        "/v1/workspaces/{workspace_id}/projects/{project_id}/cycles",
        "/v1/workspaces/{workspace_id}/projects/{project_id}/cycles/{cycle_id}",
        "/v1/workspaces/{workspace_id}/projects/{project_id}/cycles/{cycle_id}/archive",
        "/v1/workspaces/{workspace_id}/projects/{project_id}/cycles/{cycle_id}/restore",
        "/v1/workspaces/{workspace_id}/projects/{project_id}/cycles/{cycle_id}/executions",
        "/v1/workspaces/{workspace_id}/projects/{project_id}/cycles/{cycle_id}/executions/bulk",
        "/v1/workspaces/{workspace_id}/projects/{project_id}/cycles/{cycle_id}/report",
        "/v1/workspaces/{workspace_id}/projects/{project_id}/cycles/{cycle_id}/report/export",
        "/v1/workspaces/{workspace_id}/projects/{project_id}/executions/{execution_id}",
        "/v1/workspaces/{workspace_id}/projects/{project_id}/executions/{execution_id}/refresh",
        "/v1/workspaces/{workspace_id}/projects/{project_id}/executions/{execution_id}/runs",
        "/v1/workspaces/{workspace_id}/projects/{project_id}/executions/{execution_id}/steps/{position}",
        "/v1/workspaces/{workspace_id}/projects/{project_id}/executions/{execution_id}/result",
        "/v1/workspaces/{workspace_id}/projects/{project_id}/executions/{execution_id}/defects",
        "/v1/workspaces/{workspace_id}/projects/{project_id}/executions/{execution_id}/bug-report",
        "/v1/workspaces/{workspace_id}/projects/{project_id}/executions/{execution_id}/evidence",
        "/v1/workspaces/{workspace_id}/projects/{project_id}/executions/{execution_id}/evidence/{evidence_id}",
        "/v1/workspaces/{workspace_id}/projects/{project_id}/reports/trend",
        "/v1/workspaces/{workspace_id}/projects/{project_id}/reports/coverage",
        "/v1/workspaces/{workspace_id}/projects/{project_id}/reports/flaky",
        "/v1/workspaces/{workspace_id}/integrations",
        "/v1/workspaces/{workspace_id}/integrations/atlassian",
        "/v1/workspaces/{workspace_id}/integrations/atlassian/test",
        "/v1/workspaces/{workspace_id}/integrations/atlassian/jira/projects",
        "/v1/workspaces/{workspace_id}/integrations/atlassian/jira/projects/{project_key}/issue-types",
        "/v1/workspaces/{workspace_id}/integrations/atlassian/confluence/spaces",
        "/v1/workspaces/{workspace_id}/integrations/projects/{project_id}",
        "/v1/workspaces/{workspace_id}/integrations/jira/issues",
        "/v1/workspaces/{workspace_id}/integrations/jira/search",
        "/v1/workspaces/{workspace_id}/projects/{project_id}/executions/{execution_id}/jira-bug",
        "/v1/workspaces/{workspace_id}/projects/{project_id}/cases/{case_id}/jira-links",
        "/v1/workspaces/{workspace_id}/projects/{project_id}/cases/{case_id}/jira-issue",
        "/v1/workspaces/{workspace_id}/documents",
        "/v1/workspaces/{workspace_id}/documents/from-markdown",
        "/v1/workspaces/{workspace_id}/documents/from-cycle-report",
        "/v1/workspaces/{workspace_id}/documents/{document_id}",
        "/v1/workspaces/{workspace_id}/documents/{document_id}/publish",
        "/v1/workspaces/{workspace_id}/agents/providers",
        "/v1/workspaces/{workspace_id}/agent-runs",
        "/v1/workspaces/{workspace_id}/agent-runs/{run_id}",
        "/v1/workspaces/{workspace_id}/agent-runs/{run_id}/cancel",
        "/v1/workspaces/{workspace_id}/agent-runs/{run_id}/events",
        "/v1/workspaces/{workspace_id}/projects/{project_id}/agent-runs/{run_id}/save-cases",
    ] {
        assert!(paths.contains_key(expected), "missing path {expected}");
    }

    for (path, operations) in paths {
        for (method, operation) in operations.as_object().unwrap() {
            let secured = operation.get("security").is_some();
            assert_eq!(
                secured,
                !public.contains(&path.as_str()),
                "{method} {path} has the wrong security declaration"
            );
        }
    }

    assert!(doc["components"]["securitySchemes"]["session"].is_object());
}
