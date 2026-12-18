//! Workspaces, membership rules and projects, including the authorization
//! boundaries between roles and between tenants.

#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use axum::http::StatusCode;
use common::TestApp;
use serde_json::json;
use sqlx::PgPool;

fn projects_path(workspace_id: &str) -> String {
    format!("/v1/workspaces/{workspace_id}/projects")
}

fn members_path(workspace_id: &str) -> String {
    format!("/v1/workspaces/{workspace_id}/members")
}

#[sqlx::test]
async fn creating_a_workspace_makes_the_caller_its_owner(db: PgPool) {
    let app = TestApp::new(db);
    let ana = app.register("Ana Souza").await;

    let created = app
        .post(
            "/v1/workspaces",
            json!({ "name": "Aplicação de Crédito" }),
            Some(&ana.cookie),
        )
        .await;

    assert_eq!(created.status, StatusCode::CREATED, "{}", created.body);
    assert_eq!(created.body["slug"], "aplicacao-de-credito");

    let list = app.get("/v1/workspaces", Some(&ana.cookie)).await;
    let memberships = list.body.as_array().unwrap();
    assert_eq!(memberships.len(), 2);
    assert_eq!(memberships[1]["workspace"]["id"], created.body["id"]);
    assert_eq!(memberships[1]["role"], "owner");
}

#[sqlx::test]
async fn workspaces_with_the_same_name_get_distinct_slugs(db: PgPool) {
    let app = TestApp::new(db);
    let ana = app.register("Ana Souza").await;
    let bruno = app.register("Bruno Lima").await;

    let first = app
        .post(
            "/v1/workspaces",
            json!({ "name": "Payments" }),
            Some(&ana.cookie),
        )
        .await;
    let second = app
        .post(
            "/v1/workspaces",
            json!({ "name": "Payments" }),
            Some(&bruno.cookie),
        )
        .await;

    assert_eq!(first.status, StatusCode::CREATED);
    assert_eq!(second.status, StatusCode::CREATED);
    assert_eq!(first.body["slug"], "payments");
    assert_ne!(first.body["slug"], second.body["slug"]);
}

#[sqlx::test]
async fn owner_creates_a_project_and_the_key_is_normalized(db: PgPool) {
    let app = TestApp::new(db);
    let ana = app.register("Ana Souza").await;

    let created = app
        .post(
            &projects_path(&ana.workspace_id),
            json!({ "key": " web ", "name": "Web Checkout" }),
            Some(&ana.cookie),
        )
        .await;

    assert_eq!(created.status, StatusCode::CREATED, "{}", created.body);
    assert_eq!(created.body["key"], "WEB");
    assert_eq!(created.body["description"], "");

    let list = app
        .get(&projects_path(&ana.workspace_id), Some(&ana.cookie))
        .await;
    assert_eq!(list.body.as_array().unwrap().len(), 1);
}

#[sqlx::test]
async fn a_project_key_is_unique_within_a_workspace_but_not_across_them(db: PgPool) {
    let app = TestApp::new(db);
    let ana = app.register("Ana Souza").await;
    let bruno = app.register("Bruno Lima").await;
    let body = json!({ "key": "WEB", "name": "Web" });

    let first = app
        .post(
            &projects_path(&ana.workspace_id),
            body.clone(),
            Some(&ana.cookie),
        )
        .await;
    let duplicate = app
        .post(
            &projects_path(&ana.workspace_id),
            body.clone(),
            Some(&ana.cookie),
        )
        .await;
    let other_tenant = app
        .post(
            &projects_path(&bruno.workspace_id),
            body,
            Some(&bruno.cookie),
        )
        .await;

    assert_eq!(first.status, StatusCode::CREATED);
    assert_eq!(duplicate.status, StatusCode::CONFLICT);
    assert_eq!(other_tenant.status, StatusCode::CREATED);
}

#[sqlx::test]
async fn an_invalid_project_key_is_reported_on_the_key_field(db: PgPool) {
    let app = TestApp::new(db);
    let ana = app.register("Ana Souza").await;

    let response = app
        .post(
            &projects_path(&ana.workspace_id),
            json!({ "key": "2FA", "name": "Two factor" }),
            Some(&ana.cookie),
        )
        .await;

    assert_eq!(response.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(response.body["error"]["fields"][0]["field"], "key");
}

#[sqlx::test]
async fn creating_a_project_writes_an_audit_entry(db: PgPool) {
    let app = TestApp::new(db);
    let ana = app.register("Ana Souza").await;

    app.post(
        &projects_path(&ana.workspace_id),
        json!({ "key": "WEB", "name": "Web Checkout" }),
        Some(&ana.cookie),
    )
    .await;

    let (action, actor): (String, uuid::Uuid) =
        sqlx::query_as("select action, actor_id from audit_log")
            .fetch_one(&app.db)
            .await
            .unwrap();
    assert_eq!(action, "project.created");
    assert_eq!(actor.to_string(), ana.id);
}

/// Tenant isolation: someone outside a workspace cannot tell it exists.
#[sqlx::test]
async fn a_non_member_gets_404_for_another_workspace(db: PgPool) {
    let app = TestApp::new(db);
    let ana = app.register("Ana Souza").await;
    let mallory = app.register("Mallory Stone").await;

    let read = app
        .get(&projects_path(&ana.workspace_id), Some(&mallory.cookie))
        .await;
    let write = app
        .post(
            &projects_path(&ana.workspace_id),
            json!({ "key": "HACK", "name": "Nope" }),
            Some(&mallory.cookie),
        )
        .await;
    let members = app
        .get(&members_path(&ana.workspace_id), Some(&mallory.cookie))
        .await;

    assert_eq!(read.status, StatusCode::NOT_FOUND);
    assert_eq!(write.status, StatusCode::NOT_FOUND);
    assert_eq!(members.status, StatusCode::NOT_FOUND);
}

#[sqlx::test]
async fn a_viewer_can_read_projects_but_not_create_them(db: PgPool) {
    let app = TestApp::new(db);
    let ana = app.register("Ana Souza").await;
    let vera = app.register("Vera Viewer").await;
    app.add_member(&ana, &vera, "viewer").await;

    let read = app
        .get(&projects_path(&ana.workspace_id), Some(&vera.cookie))
        .await;
    let write = app
        .post(
            &projects_path(&ana.workspace_id),
            json!({ "key": "WEB", "name": "Web" }),
            Some(&vera.cookie),
        )
        .await;

    assert_eq!(read.status, StatusCode::OK);
    assert_eq!(write.status, StatusCode::FORBIDDEN);
    assert_eq!(write.error_code(), "forbidden");
}

#[sqlx::test]
async fn a_lead_can_create_projects_but_not_manage_members(db: PgPool) {
    let app = TestApp::new(db);
    let ana = app.register("Ana Souza").await;
    let leo = app.register("Leo Lead").await;
    let tina = app.register("Tina Tester").await;
    app.add_member(&ana, &leo, "lead").await;

    let project = app
        .post(
            &projects_path(&ana.workspace_id),
            json!({ "key": "API", "name": "Public API" }),
            Some(&leo.cookie),
        )
        .await;
    let invite = app
        .post(
            &members_path(&ana.workspace_id),
            json!({ "email": tina.email, "role": "tester" }),
            Some(&leo.cookie),
        )
        .await;

    assert_eq!(project.status, StatusCode::CREATED);
    assert_eq!(invite.status, StatusCode::FORBIDDEN);
}

#[sqlx::test]
async fn an_admin_cannot_promote_anyone_to_owner(db: PgPool) {
    let app = TestApp::new(db);
    let ana = app.register("Ana Souza").await;
    let adam = app.register("Adam Admin").await;
    let tina = app.register("Tina Tester").await;
    app.add_member(&ana, &adam, "admin").await;

    let as_tester = app
        .post(
            &members_path(&ana.workspace_id),
            json!({ "email": tina.email, "role": "tester" }),
            Some(&adam.cookie),
        )
        .await;
    let as_owner = app
        .post(
            &members_path(&ana.workspace_id),
            json!({ "email": tina.email, "role": "owner" }),
            Some(&adam.cookie),
        )
        .await;

    assert_eq!(as_tester.status, StatusCode::NO_CONTENT);
    assert_eq!(as_owner.status, StatusCode::FORBIDDEN);
}

#[sqlx::test]
async fn an_admin_cannot_demote_an_owner(db: PgPool) {
    let app = TestApp::new(db);
    let ana = app.register("Ana Souza").await;
    let adam = app.register("Adam Admin").await;
    app.add_member(&ana, &adam, "admin").await;

    let response = app
        .post(
            &members_path(&ana.workspace_id),
            json!({ "email": ana.email, "role": "viewer" }),
            Some(&adam.cookie),
        )
        .await;

    assert_eq!(response.status, StatusCode::FORBIDDEN);
}

#[sqlx::test]
async fn the_last_owner_cannot_be_demoted(db: PgPool) {
    let app = TestApp::new(db);
    let ana = app.register("Ana Souza").await;

    let alone = app
        .post(
            &members_path(&ana.workspace_id),
            json!({ "email": ana.email, "role": "admin" }),
            Some(&ana.cookie),
        )
        .await;
    assert_eq!(alone.status, StatusCode::CONFLICT);

    // With a second owner in place the same change is allowed.
    let olga = app.register("Olga Owner").await;
    app.add_member(&ana, &olga, "owner").await;
    let with_successor = app
        .post(
            &members_path(&ana.workspace_id),
            json!({ "email": ana.email, "role": "admin" }),
            Some(&ana.cookie),
        )
        .await;
    assert_eq!(with_successor.status, StatusCode::NO_CONTENT);
}

#[sqlx::test]
async fn members_are_listed_with_their_roles(db: PgPool) {
    let app = TestApp::new(db);
    let ana = app.register("Ana Souza").await;
    let tina = app.register("Tina Tester").await;
    app.add_member(&ana, &tina, "tester").await;

    let members = app
        .get(&members_path(&ana.workspace_id), Some(&tina.cookie))
        .await;

    assert_eq!(members.status, StatusCode::OK);
    let roles: Vec<(&str, &str)> = members
        .body
        .as_array()
        .unwrap()
        .iter()
        .map(|m| (m["email"].as_str().unwrap(), m["role"].as_str().unwrap()))
        .collect();
    assert_eq!(
        roles,
        [
            ("ana.souza@example.com", "owner"),
            ("tina.tester@example.com", "tester")
        ]
    );
}

#[sqlx::test]
async fn adding_an_unknown_email_is_a_404(db: PgPool) {
    let app = TestApp::new(db);
    let ana = app.register("Ana Souza").await;

    let response = app
        .post(
            &members_path(&ana.workspace_id),
            json!({ "email": "ghost@example.com", "role": "tester" }),
            Some(&ana.cookie),
        )
        .await;

    assert_eq!(response.status, StatusCode::NOT_FOUND);
}
