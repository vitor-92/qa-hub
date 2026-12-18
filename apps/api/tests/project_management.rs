//! Renaming, archiving and restoring projects, and listing them by status.

#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use axum::http::StatusCode;
use common::TestApp;
use serde_json::json;
use sqlx::PgPool;

fn project_path(workspace_id: &str, project_id: &str) -> String {
    format!("/v1/workspaces/{workspace_id}/projects/{project_id}")
}

fn list_path(workspace_id: &str, status: Option<&str>) -> String {
    match status {
        Some(status) => format!("/v1/workspaces/{workspace_id}/projects?status={status}"),
        None => format!("/v1/workspaces/{workspace_id}/projects"),
    }
}

fn keys(body: &serde_json::Value) -> Vec<&str> {
    body.as_array()
        .unwrap()
        .iter()
        .map(|p| p["key"].as_str().unwrap())
        .collect()
}

#[sqlx::test]
async fn a_new_project_is_active(db: PgPool) {
    let app = TestApp::new(db);
    let ana = app.register("Ana Souza").await;
    app.create_project(&ana, "WEB", "Web").await;

    let list = app
        .get(&list_path(&ana.workspace_id, None), Some(&ana.cookie))
        .await;

    assert!(list.body[0]["archived_at"].is_null());
}

#[sqlx::test]
async fn renaming_and_describing_a_project_keeps_its_key(db: PgPool) {
    let app = TestApp::new(db);
    let ana = app.register("Ana Souza").await;
    let id = app.create_project(&ana, "WEB", "Web").await;

    let response = app
        .patch(
            &project_path(&ana.workspace_id, &id),
            json!({ "name": "  Web Checkout ", "description": "Cart and payment" }),
            Some(&ana.cookie),
        )
        .await;

    assert_eq!(response.status, StatusCode::OK, "{}", response.body);
    assert_eq!(response.body["key"], "WEB");
    assert_eq!(response.body["name"], "Web Checkout");
    assert_eq!(response.body["description"], "Cart and payment");
    assert!(response.body["archived_at"].is_null());

    let (action, metadata): (String, serde_json::Value) = sqlx::query_as(
        "select action, metadata from audit_log where entity_type = 'project' order by id desc limit 1",
    )
    .fetch_one(&app.db)
    .await
    .unwrap();
    assert_eq!(action, "project.updated");
    assert_eq!(
        metadata,
        json!({ "name": { "from": "Web", "to": "Web Checkout" }, "description": true })
    );
}

#[sqlx::test]
async fn omitted_fields_keep_their_value(db: PgPool) {
    let app = TestApp::new(db);
    let ana = app.register("Ana Souza").await;
    let id = app.create_project(&ana, "WEB", "Web").await;
    app.patch(
        &project_path(&ana.workspace_id, &id),
        json!({ "description": "Cart and payment" }),
        Some(&ana.cookie),
    )
    .await;

    let response = app
        .patch(
            &project_path(&ana.workspace_id, &id),
            json!({ "name": "Storefront" }),
            Some(&ana.cookie),
        )
        .await;

    assert_eq!(response.body["name"], "Storefront");
    assert_eq!(response.body["description"], "Cart and payment");
}

#[sqlx::test]
async fn archiving_moves_a_project_out_of_the_default_list_and_restoring_brings_it_back(
    db: PgPool,
) {
    let app = TestApp::new(db);
    let ana = app.register("Ana Souza").await;
    app.create_project(&ana, "WEB", "Web").await;
    let legacy = app.create_project(&ana, "OLD", "Legacy").await;

    let archived = app
        .patch(
            &project_path(&ana.workspace_id, &legacy),
            json!({ "archived": true }),
            Some(&ana.cookie),
        )
        .await;
    assert_eq!(archived.status, StatusCode::OK);
    assert!(archived.body["archived_at"].is_string());

    let cookie = Some(ana.cookie.as_str());
    let default = app.get(&list_path(&ana.workspace_id, None), cookie).await;
    let active = app
        .get(&list_path(&ana.workspace_id, Some("active")), cookie)
        .await;
    let only_archived = app
        .get(&list_path(&ana.workspace_id, Some("archived")), cookie)
        .await;
    let all = app
        .get(&list_path(&ana.workspace_id, Some("all")), cookie)
        .await;
    assert_eq!(keys(&default.body), ["WEB"]);
    assert_eq!(keys(&active.body), ["WEB"]);
    assert_eq!(keys(&only_archived.body), ["OLD"]);
    assert_eq!(keys(&all.body), ["WEB", "OLD"]);

    let restored = app
        .patch(
            &project_path(&ana.workspace_id, &legacy),
            json!({ "archived": false }),
            cookie,
        )
        .await;
    assert!(restored.body["archived_at"].is_null());
    let default = app.get(&list_path(&ana.workspace_id, None), cookie).await;
    assert_eq!(keys(&default.body), ["WEB", "OLD"]);

    let actions = app.audit_actions().await;
    assert_eq!(
        &actions[actions.len() - 2..],
        ["project.archived", "project.restored"]
    );
}

#[sqlx::test]
async fn archiving_an_archived_project_keeps_the_original_date(db: PgPool) {
    let app = TestApp::new(db);
    let ana = app.register("Ana Souza").await;
    let id = app.create_project(&ana, "OLD", "Legacy").await;
    let path = project_path(&ana.workspace_id, &id);

    let first = app
        .patch(&path, json!({ "archived": true }), Some(&ana.cookie))
        .await;
    let audit_count = app.audit_actions().await.len();
    let second = app
        .patch(&path, json!({ "archived": true }), Some(&ana.cookie))
        .await;

    assert_eq!(first.body["archived_at"], second.body["archived_at"]);
    assert_eq!(app.audit_actions().await.len(), audit_count);
}

#[sqlx::test]
async fn an_empty_patch_changes_nothing_and_writes_no_audit_entry(db: PgPool) {
    let app = TestApp::new(db);
    let ana = app.register("Ana Souza").await;
    let id = app.create_project(&ana, "WEB", "Web").await;
    let before = app.audit_actions().await;

    let response = app
        .patch(
            &project_path(&ana.workspace_id, &id),
            json!({}),
            Some(&ana.cookie),
        )
        .await;

    assert_eq!(response.status, StatusCode::OK);
    assert_eq!(response.body["name"], "Web");
    assert_eq!(app.audit_actions().await, before);
}

#[sqlx::test]
async fn an_invalid_name_is_reported_on_the_name_field(db: PgPool) {
    let app = TestApp::new(db);
    let ana = app.register("Ana Souza").await;
    let id = app.create_project(&ana, "WEB", "Web").await;

    let response = app
        .patch(
            &project_path(&ana.workspace_id, &id),
            json!({ "name": "  x " }),
            Some(&ana.cookie),
        )
        .await;

    assert_eq!(response.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(response.body["error"]["fields"][0]["field"], "name");
}

#[sqlx::test]
async fn an_unknown_status_filter_is_a_bad_request(db: PgPool) {
    let app = TestApp::new(db);
    let ana = app.register("Ana Souza").await;

    let response = app
        .get(
            &list_path(&ana.workspace_id, Some("deleted")),
            Some(&ana.cookie),
        )
        .await;

    assert_eq!(response.status, StatusCode::BAD_REQUEST);
    assert_eq!(response.error_code(), "bad_request");
}

#[sqlx::test]
async fn only_roles_with_manage_projects_can_change_a_project(db: PgPool) {
    let app = TestApp::new(db);
    let ana = app.register("Ana Souza").await;
    let id = app.create_project(&ana, "WEB", "Web").await;
    let path = project_path(&ana.workspace_id, &id);

    for (name, role, expected) in [
        ("Adam Admin", "admin", StatusCode::OK),
        ("Leo Lead", "lead", StatusCode::OK),
        ("Tina Tester", "tester", StatusCode::FORBIDDEN),
        ("Vera Viewer", "viewer", StatusCode::FORBIDDEN),
    ] {
        let member = app.register(name).await;
        app.add_member(&ana, &member, role).await;

        let response = app
            .patch(&path, json!({ "archived": false }), Some(&member.cookie))
            .await;
        assert_eq!(response.status, expected, "{role}");
    }
}

/// A project id from one workspace cannot be reached through another.
#[sqlx::test]
async fn a_project_cannot_be_changed_through_another_workspace(db: PgPool) {
    let app = TestApp::new(db);
    let ana = app.register("Ana Souza").await;
    let bruno = app.register("Bruno Lima").await;
    let anas_project = app.create_project(&ana, "WEB", "Web").await;

    let cross_tenant = app
        .patch(
            &project_path(&bruno.workspace_id, &anas_project),
            json!({ "name": "Hijacked" }),
            Some(&bruno.cookie),
        )
        .await;
    let outsider = app
        .patch(
            &project_path(&ana.workspace_id, &anas_project),
            json!({ "name": "Hijacked" }),
            Some(&bruno.cookie),
        )
        .await;

    assert_eq!(cross_tenant.status, StatusCode::NOT_FOUND);
    assert_eq!(cross_tenant.body["error"]["message"], "project not found");
    assert_eq!(outsider.status, StatusCode::NOT_FOUND);
    assert_eq!(outsider.body["error"]["message"], "workspace not found");

    let list = app
        .get(&list_path(&ana.workspace_id, None), Some(&ana.cookie))
        .await;
    assert_eq!(list.body[0]["name"], "Web");
}

#[sqlx::test]
async fn an_unknown_project_is_a_404(db: PgPool) {
    let app = TestApp::new(db);
    let ana = app.register("Ana Souza").await;

    let response = app
        .patch(
            &project_path(&ana.workspace_id, &uuid::Uuid::now_v7().to_string()),
            json!({ "name": "Ghost" }),
            Some(&ana.cookie),
        )
        .await;

    assert_eq!(response.status, StatusCode::NOT_FOUND);
}
