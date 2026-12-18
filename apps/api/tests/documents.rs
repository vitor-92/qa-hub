//! Docs: document CRUD with optimistic concurrency, documents from a cycle
//! report and from Markdown, and publishing to Confluence (create, update,
//! remote conflict, forced overwrite). Confluence is a wiremock server.

#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use axum::http::StatusCode;
use common::{Library, TestApp, TestUser, atlassian, three_step_case};
use serde_json::{Value, json};
use sqlx::PgPool;
use wiremock::{
    Mock, ResponseTemplate,
    matchers::{method, path},
};

fn documents(user: &TestUser) -> String {
    format!("/v1/workspaces/{}/documents", user.workspace_id)
}

async fn create(app: &TestApp, user: &TestUser, body: Value) -> Value {
    let response = app.post(&documents(user), body, Some(&user.cookie)).await;
    assert_eq!(response.status, StatusCode::CREATED, "{}", response.body);
    response.body
}

#[sqlx::test]
async fn documents_are_created_listed_edited_and_deleted(db: PgPool) {
    let app = TestApp::new(db);
    let owner = app.register("Olga Owner").await;
    let lib = app.library(&owner, "CHK").await;

    let plan = create(
        &app,
        &owner,
        json!({
            "title": "  Release 2.3 test plan ",
            "kind": "test_plan",
            "project_id": lib.project_id,
            "body": "# Release 2.3\n\n- Scope: checkout"
        }),
    )
    .await;
    assert_eq!(plan["title"], "Release 2.3 test plan");
    assert_eq!(plan["version"], 1);
    assert_eq!(plan["source"], "manual");
    assert_eq!(plan["project"]["key"], "CHK");
    assert_eq!(plan["sync"]["state"], "not_published");
    let strategy = create(
        &app,
        &owner,
        json!({ "title": "Test strategy", "kind": "test_strategy" }),
    )
    .await;
    assert!(strategy["project"].is_null());

    let all = app.get(&documents(&owner), Some(&owner.cookie)).await;
    assert_eq!(all.body.as_array().unwrap().len(), 2);
    assert!(
        all.body[0].get("body").is_none(),
        "lists leave the body out"
    );
    let plans = app
        .get(
            &format!("{}?kind=test_plan", documents(&owner)),
            Some(&owner.cookie),
        )
        .await;
    assert_eq!(plans.body.as_array().unwrap().len(), 1);
    let of_project = app
        .get(
            &format!("{}?project_id={}", documents(&owner), lib.project_id),
            Some(&owner.cookie),
        )
        .await;
    assert_eq!(of_project.body[0]["title"], "Release 2.3 test plan");
    let bad_kind = app
        .get(
            &format!("{}?kind=memo", documents(&owner)),
            Some(&owner.cookie),
        )
        .await;
    assert_eq!(bad_kind.status, StatusCode::UNPROCESSABLE_ENTITY);

    let path = format!("{}/{}", documents(&owner), plan["id"].as_str().unwrap());
    let edited = app
        .patch(
            &path,
            json!({ "version": 1, "body": "# Release 2.3\n\n- Scope: checkout and Pix" }),
            Some(&owner.cookie),
        )
        .await;
    assert_eq!(edited.status, StatusCode::OK, "{}", edited.body);
    assert_eq!(edited.body["version"], 2);

    // Someone else's edit on version 1 loses.
    let stale = app
        .patch(
            &path,
            json!({ "version": 1, "title": "Mine" }),
            Some(&owner.cookie),
        )
        .await;
    assert_eq!(stale.status, StatusCode::CONFLICT);
    assert_eq!(stale.error_code(), "version_conflict");

    // Saving the same content does not create a version.
    let same = app
        .patch(
            &path,
            json!({ "version": 2, "kind": "test_plan" }),
            Some(&owner.cookie),
        )
        .await;
    assert_eq!(same.body["version"], 2);

    let invalid = app
        .patch(
            &path,
            json!({ "version": 2, "title": " ", "project_id": "00000000-0000-7000-8000-000000000000" }),
            Some(&owner.cookie),
        )
        .await;
    assert_eq!(invalid.status, StatusCode::UNPROCESSABLE_ENTITY);
    let fields: Vec<&str> = invalid.body["error"]["fields"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["field"].as_str().unwrap())
        .collect();
    assert_eq!(fields, ["title", "project_id"]);

    let moved = app
        .patch(
            &path,
            json!({ "version": 2, "project_id": null }),
            Some(&owner.cookie),
        )
        .await;
    assert!(moved.body["project"].is_null());

    assert_eq!(
        app.delete(&path, Some(&owner.cookie)).await.status,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        app.get(&path, Some(&owner.cookie)).await.status,
        StatusCode::NOT_FOUND
    );
    let actions = app.audit_actions().await;
    for action in ["document.created", "document.updated", "document.deleted"] {
        assert!(actions.contains(&action.to_owned()), "{action}");
    }
}

#[sqlx::test]
async fn viewers_read_documents_and_strangers_get_404(db: PgPool) {
    let app = TestApp::new(db);
    let owner = app.register("Olga Owner").await;
    let doc = create(
        &app,
        &owner,
        json!({ "title": "Plan", "kind": "test_plan" }),
    )
    .await;
    let path = format!("{}/{}", documents(&owner), doc["id"].as_str().unwrap());

    let viewer = app.register("Vera Viewer").await;
    app.add_member(&owner, &viewer, "viewer").await;
    assert_eq!(
        app.get(&path, Some(&viewer.cookie)).await.status,
        StatusCode::OK
    );
    for response in [
        app.post(
            &documents(&owner),
            json!({ "title": "X" }),
            Some(&viewer.cookie),
        )
        .await,
        app.patch(
            &path,
            json!({ "version": 1, "title": "X" }),
            Some(&viewer.cookie),
        )
        .await,
        app.delete(&path, Some(&viewer.cookie)).await,
        app.post(&format!("{path}/publish"), json!({}), Some(&viewer.cookie))
            .await,
    ] {
        assert_eq!(response.status, StatusCode::FORBIDDEN, "{}", response.body);
    }
    let tester = app.register("Tess Tester").await;
    app.add_member(&owner, &tester, "tester").await;
    let edited = app
        .patch(
            &path,
            json!({ "version": 1, "title": "Plan v2" }),
            Some(&tester.cookie),
        )
        .await;
    assert_eq!(edited.status, StatusCode::OK);

    let stranger = app.register("Stan Stranger").await;
    assert_eq!(
        app.get(&path, Some(&stranger.cookie)).await.status,
        StatusCode::NOT_FOUND
    );
    let doc_id = doc["id"].as_str().unwrap();
    for response in [
        app.patch(
            &path,
            json!({ "version": 2, "title": "Mine" }),
            Some(&stranger.cookie),
        )
        .await,
        app.delete(&path, Some(&stranger.cookie)).await,
        app.post(
            &format!("{path}/publish"),
            json!({}),
            Some(&stranger.cookie),
        )
        .await,
        app.post(
            &documents(&owner),
            json!({ "title": "X" }),
            Some(&stranger.cookie),
        )
        .await,
        app.post(
            &format!("{}/from-markdown", documents(&owner)),
            json!({ "markdown": "# X" }),
            Some(&stranger.cookie),
        )
        .await,
        // The owner's document, through the stranger's own workspace.
        app.get(
            &format!("{}/{doc_id}", documents(&stranger)),
            Some(&stranger.cookie),
        )
        .await,
    ] {
        assert_eq!(response.status, StatusCode::NOT_FOUND, "{}", response.body);
    }
    // A project of another workspace can't be attached to a document.
    let lib = app.library(&owner, "CHK").await;
    let foreign = app
        .post(
            &documents(&stranger),
            json!({ "title": "X", "project_id": lib.project_id }),
            Some(&stranger.cookie),
        )
        .await;
    assert_eq!(
        foreign.status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "{}",
        foreign.body
    );
    let foreign = app
        .post(
            &format!("{}/from-cycle-report", documents(&stranger)),
            json!({ "project_id": lib.project_id, "cycle_id": lib.project_id }),
            Some(&stranger.cookie),
        )
        .await;
    assert_eq!(foreign.status, StatusCode::NOT_FOUND, "{}", foreign.body);
    assert_eq!(
        app.get(&documents(&owner), Some(&stranger.cookie))
            .await
            .status,
        StatusCode::NOT_FOUND
    );
}

#[sqlx::test]
async fn documents_come_from_cycle_reports_and_markdown(db: PgPool) {
    let app = TestApp::new(db);
    let owner = app.register("Olga Owner").await;
    let lib = app.library(&owner, "CHK").await;
    let case = app
        .create_case(&owner, &lib, three_step_case("Pay with Pix"))
        .await;
    let cycle = app
        .create_cycle(&owner, &lib, "Release 2.3 regression")
        .await;
    let execution = app
        .add_to_cycle(&owner, &lib, &cycle, &[case["id"].as_str().unwrap()])
        .await
        .remove(0);
    app.record_result(&owner, &lib, &execution, "passed").await;

    let report = app
        .post(
            &format!("{}/from-cycle-report", documents(&owner)),
            json!({ "project_id": lib.project_id, "cycle_id": "chk-c1" }),
            Some(&owner.cookie),
        )
        .await;
    assert_eq!(report.status, StatusCode::CREATED, "{}", report.body);
    assert_eq!(
        report.body["title"],
        "Test report: Release 2.3 regression (CHK-C1)"
    );
    assert_eq!(report.body["kind"], "release_test_report");
    assert_eq!(report.body["source"], "cycle_report");
    assert_eq!(report.body["source_meta"]["cycle_key"], "CHK-C1");
    let body = report.body["body"].as_str().unwrap();
    assert!(
        body.starts_with("# CHK-C1 – Release 2.3 regression"),
        "{body}"
    );
    assert!(body.contains("pass rate **100%**"), "{body}");

    let missing = app
        .post(
            &format!("{}/from-cycle-report", documents(&owner)),
            json!({ "project_id": lib.project_id, "cycle_id": "CHK-C9" }),
            Some(&owner.cookie),
        )
        .await;
    assert_eq!(missing.status, StatusCode::NOT_FOUND);

    let generated = app
        .post(
            &format!("{}/from-markdown", documents(&owner)),
            json!({
                "markdown": "Intro\n\n## Checkout test strategy\n\nRisk based.",
                "kind": "test_strategy",
                "source_run_id": "0193d7a4-0000-7000-8000-000000000001"
            }),
            Some(&owner.cookie),
        )
        .await;
    assert_eq!(generated.status, StatusCode::CREATED, "{}", generated.body);
    assert_eq!(generated.body["title"], "Checkout test strategy");
    assert_eq!(generated.body["source"], "ai");
    assert_eq!(
        generated.body["source_meta"]["agent_run_id"],
        "0193d7a4-0000-7000-8000-000000000001"
    );
    let untitled = app
        .post(
            &format!("{}/from-markdown", documents(&owner)),
            json!({ "markdown": "no heading here" }),
            Some(&owner.cookie),
        )
        .await;
    assert_eq!(untitled.body["title"], "Untitled document");
}

/// A document of a CHK project configured for Confluence space 98304.
async fn publishable(
    app: &TestApp,
    owner: &TestUser,
    server: &wiremock::MockServer,
) -> (Library, String) {
    let lib = app.library(owner, "CHK").await;
    app.connect_atlassian(owner, server).await;
    app.configure_project(owner, &lib).await;
    let doc = create(
        app,
        owner,
        json!({
            "title": "Release 2.3 test plan",
            "kind": "test_plan",
            "project_id": lib.project_id,
            "body": "# Scope\n\n| Area | Risk |\n|---|---|\n| Pix | high |\n\n<script>alert(1)</script>"
        }),
    )
    .await;
    let path = format!("{}/{}", documents(owner), doc["id"].as_str().unwrap());
    (lib, path)
}

#[sqlx::test]
async fn publishing_creates_then_updates_the_page(db: PgPool) {
    let app = TestApp::new(db);
    let owner = app.register("Olga Owner").await;
    let server = atlassian::server().await;
    let (_, path) = publishable(&app, &owner, &server).await;

    Mock::given(method("POST"))
        .and(path_eq("/wiki/api/v2/pages"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(atlassian::page_json(
                &server,
                "5001",
                "Release 2.3 test plan",
                1,
            )),
        )
        .mount(&server)
        .await;
    let published = app
        .post(&format!("{path}/publish"), json!({}), Some(&owner.cookie))
        .await;
    assert_eq!(published.status, StatusCode::OK, "{}", published.body);
    let sync = &published.body["sync"];
    assert_eq!(sync["state"], "published");
    assert_eq!(sync["page_id"], "5001");
    assert_eq!(sync["published_version"], 1);
    assert_eq!(sync["remote_version"], 1);
    assert_eq!(
        sync["page_url"],
        format!("{}/wiki/spaces/QA/pages/5001", server.uri())
    );
    assert_eq!(sync["published_by"]["name"], "Olga Owner");

    let sent = atlassian::bodies(&server, "POST", "/wiki/api/v2/pages").await;
    assert_eq!(sent[0]["spaceId"], "98304");
    assert_eq!(sent[0]["parentId"], "777");
    assert_eq!(sent[0]["title"], "Release 2.3 test plan");
    let storage = sent[0]["body"]["value"].as_str().unwrap();
    assert_eq!(sent[0]["body"]["representation"], "storage");
    assert!(storage.contains("<h1>Scope</h1>"), "{storage}");
    assert!(storage.contains("<table>"), "{storage}");
    assert!(
        !storage.contains("<script>"),
        "raw HTML is escaped: {storage}"
    );

    // Edit, then publish again: an update from the page's current version.
    let edited = app
        .patch(
            &path,
            json!({ "version": 1, "body": "# Scope v2" }),
            Some(&owner.cookie),
        )
        .await;
    assert_eq!(edited.body["sync"]["state"], "outdated");
    Mock::given(method("GET"))
        .and(path_eq("/wiki/api/v2/pages/5001"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(atlassian::page_json(
                &server,
                "5001",
                "Release 2.3 test plan",
                1,
            )),
        )
        .mount(&server)
        .await;
    Mock::given(method("PUT"))
        .and(path_eq("/wiki/api/v2/pages/5001"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(atlassian::page_json(
                &server,
                "5001",
                "Release 2.3 test plan",
                2,
            )),
        )
        .mount(&server)
        .await;
    let updated = app
        .post(&format!("{path}/publish"), json!({}), Some(&owner.cookie))
        .await;
    assert_eq!(updated.status, StatusCode::OK, "{}", updated.body);
    assert_eq!(updated.body["sync"]["state"], "published");
    assert_eq!(updated.body["sync"]["published_version"], 2);
    assert_eq!(updated.body["sync"]["remote_version"], 2);
    let put = atlassian::bodies(&server, "PUT", "/wiki/api/v2/pages/5001").await;
    assert_eq!(put[0]["version"]["number"], 2);
    assert!(
        put[0]["body"]["value"]
            .as_str()
            .unwrap()
            .contains("Scope v2")
    );
    assert_eq!(
        atlassian::count(&server, "POST", "/wiki/api/v2/pages").await,
        1
    );
    assert!(
        app.audit_actions()
            .await
            .contains(&"document.published".to_owned())
    );
}

#[sqlx::test]
async fn a_page_edited_in_confluence_is_not_overwritten_without_force(db: PgPool) {
    let app = TestApp::new(db);
    let owner = app.register("Olga Owner").await;
    let server = atlassian::server().await;
    let (_, path) = publishable(&app, &owner, &server).await;
    Mock::given(method("POST"))
        .and(path_eq("/wiki/api/v2/pages"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(atlassian::page_json(&server, "5001", "Plan", 1)),
        )
        .mount(&server)
        .await;
    app.post(&format!("{path}/publish"), json!({}), Some(&owner.cookie))
        .await;

    // Someone edited the page in Confluence twice: it is at version 3.
    Mock::given(method("GET"))
        .and(path_eq("/wiki/api/v2/pages/5001"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(atlassian::page_json(&server, "5001", "Plan", 3)),
        )
        .mount(&server)
        .await;
    Mock::given(method("PUT"))
        .and(path_eq("/wiki/api/v2/pages/5001"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(atlassian::page_json(&server, "5001", "Plan", 4)),
        )
        .mount(&server)
        .await;
    let conflict = app
        .post(&format!("{path}/publish"), json!({}), Some(&owner.cookie))
        .await;
    assert_eq!(conflict.status, StatusCode::CONFLICT, "{}", conflict.body);
    assert_eq!(conflict.error_code(), "confluence_conflict");
    assert_eq!(
        atlassian::count(&server, "PUT", "/wiki/api/v2/pages/5001").await,
        0
    );

    let forced = app
        .post(
            &format!("{path}/publish"),
            json!({ "force": true }),
            Some(&owner.cookie),
        )
        .await;
    assert_eq!(forced.status, StatusCode::OK, "{}", forced.body);
    assert_eq!(forced.body["sync"]["remote_version"], 4);
    let put = atlassian::bodies(&server, "PUT", "/wiki/api/v2/pages/5001").await;
    assert_eq!(put[0]["version"]["number"], 4);
}

#[sqlx::test]
async fn publish_failures_are_reported_and_recorded(db: PgPool) {
    let app = TestApp::new(db);
    let owner = app.register("Olga Owner").await;
    let server = atlassian::server().await;

    // A workspace-wide document has no space to go to.
    let loose = create(&app, &owner, json!({ "title": "Loose", "kind": "other" })).await;
    let loose_path = format!(
        "{}/{}/publish",
        documents(&owner),
        loose["id"].as_str().unwrap()
    );
    let unconfigured = app.post(&loose_path, json!({}), Some(&owner.cookie)).await;
    assert_eq!(unconfigured.status, StatusCode::CONFLICT);
    assert_eq!(unconfigured.error_code(), "integration_not_configured");

    let (_, path) = publishable(&app, &owner, &server).await;
    Mock::given(method("POST"))
        .and(path_eq("/wiki/api/v2/pages"))
        .respond_with(ResponseTemplate::new(400).set_body_json(json!({
            "errors": [{ "status": 400, "code": "BAD_REQUEST", "title": "A page with this title already exists" }]
        })))
        .mount(&server)
        .await;
    let rejected = app
        .post(&format!("{path}/publish"), json!({}), Some(&owner.cookie))
        .await;
    assert_eq!(rejected.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(rejected.error_code(), "confluence_validation");
    let doc = app.get(&path, Some(&owner.cookie)).await;
    assert!(
        doc.body["sync"]["last_error"]
            .as_str()
            .unwrap()
            .contains("already exists")
    );
    assert_eq!(doc.body["sync"]["state"], "not_published");
}

fn path_eq(route: &str) -> wiremock::matchers::PathExactMatcher {
    path(route)
}
