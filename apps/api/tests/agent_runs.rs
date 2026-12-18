//! AI agent runs against a mock agents service: permissions, input
//! validation, the run lifecycle, cancellation, the SSE stream, saving
//! generated cases, the concurrency limit and recovery after a restart.

#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use std::time::Duration;

use axum::http::StatusCode;
use common::{TestApp, TestUser, mock_agents::MockAgents};
use qa_hub_api::config::AgentsConfig;
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

const REQUIREMENT: &str =
    "Customers can transfer at most 5,000.00 per day between their own accounts.";

fn runs_path(user: &TestUser) -> String {
    format!("/v1/workspaces/{}/agent-runs", user.workspace_id)
}

fn generate(requirement: &str) -> Value {
    json!({ "task": "generate-test-cases", "provider": "replay", "input": { "requirement": requirement } })
}

async fn setup(db: PgPool, max_active_runs: i64) -> (TestApp, MockAgents, TestUser) {
    let mock = MockAgents::start().await;
    let app = TestApp::with_agents(db, mock.config(max_active_runs));
    let ana = app.register("Ana Souza").await;
    (app, mock, ana)
}

async fn start(app: &TestApp, user: &TestUser, body: Value) -> Value {
    let response = app.post(&runs_path(user), body, Some(&user.cookie)).await;
    assert_eq!(response.status, StatusCode::CREATED, "{}", response.body);
    response.body
}

/// Polls the run until it reaches a final status.
async fn wait_finished(app: &TestApp, user: &TestUser, run_id: &str) -> Value {
    for _ in 0..200 {
        let run = app
            .get(&format!("{}/{run_id}", runs_path(user)), Some(&user.cookie))
            .await;
        assert_eq!(run.status, StatusCode::OK, "{}", run.body);
        if ["succeeded", "failed", "cancelled"].contains(&run.body["status"].as_str().unwrap()) {
            return run.body;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("run {run_id} did not finish");
}

/// `(event, data)` pairs of an SSE body.
fn sse(text: &str) -> Vec<(String, Value)> {
    text.split("\n\n")
        .filter_map(|block| {
            let event = block.lines().find_map(|l| l.strip_prefix("event: "))?;
            let data = block.lines().find_map(|l| l.strip_prefix("data: "))?;
            Some((event.to_owned(), serde_json::from_str(data).unwrap()))
        })
        .collect()
}

#[sqlx::test]
async fn providers_come_from_the_agents_service(db: PgPool) {
    let (app, _mock, ana) = setup(db, 3).await;
    let outsider = app.register("Otto Outsider").await;
    let path = format!("/v1/workspaces/{}/agents/providers", ana.workspace_id);

    let response = app.get(&path, Some(&ana.cookie)).await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.body);
    assert_eq!(response.body[0]["id"], "replay");
    assert_eq!(response.body[0]["available"], true);
    assert_eq!(response.body[0]["repository_access"], true);

    assert_eq!(
        app.get(&path, Some(&outsider.cookie)).await.status,
        StatusCode::NOT_FOUND
    );
}

#[sqlx::test]
async fn without_a_token_ai_features_answer_503(db: PgPool) {
    let app = TestApp::new(db);
    let ana = app.register("Ana Souza").await;

    let start = app
        .post(&runs_path(&ana), generate(REQUIREMENT), Some(&ana.cookie))
        .await;
    assert_eq!(start.status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(start.error_code(), "agents_unavailable");
    let providers = app
        .get(
            &format!("/v1/workspaces/{}/agents/providers", ana.workspace_id),
            Some(&ana.cookie),
        )
        .await;
    assert_eq!(providers.error_code(), "agents_unavailable");
    // Reading history still works.
    let list = app.get(&runs_path(&ana), Some(&ana.cookie)).await;
    assert_eq!(list.status, StatusCode::OK);
}

#[sqlx::test]
async fn an_unreachable_agents_service_is_503_and_keeps_no_run(db: PgPool) {
    // Nothing listens on this port.
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    drop(listener);
    let app = TestApp::with_agents(
        db,
        AgentsConfig {
            url,
            token: Some("token-0123456789abcdef".into()),
            max_active_runs: 3,
        },
    );
    let ana = app.register("Ana Souza").await;

    let start = app
        .post(&runs_path(&ana), generate(REQUIREMENT), Some(&ana.cookie))
        .await;
    assert_eq!(start.status, StatusCode::SERVICE_UNAVAILABLE);
    let list = app.get(&runs_path(&ana), Some(&ana.cookie)).await;
    assert_eq!(list.body["total"], 0);
}

#[sqlx::test]
async fn only_members_who_may_run_agents_start_runs(db: PgPool) {
    let (app, mock, ana) = setup(db, 3).await;
    let viewer = app.register("Vera Viewer").await;
    let tester = app.register("Tom Tester").await;
    let outsider = app.register("Otto Outsider").await;
    app.add_member(&ana, &viewer, "viewer").await;
    app.add_member(&ana, &tester, "tester").await;

    let path = runs_path(&ana);
    let as_viewer = app
        .post(&path, generate(REQUIREMENT), Some(&viewer.cookie))
        .await;
    assert_eq!(as_viewer.status, StatusCode::FORBIDDEN);
    let as_outsider = app
        .post(&path, generate(REQUIREMENT), Some(&outsider.cookie))
        .await;
    assert_eq!(as_outsider.status, StatusCode::NOT_FOUND);
    assert!(mock.starts().is_empty());

    // A tester may start runs in Ana's workspace.
    let run = app
        .post(&path, generate(REQUIREMENT), Some(&tester.cookie))
        .await;
    assert_eq!(run.status, StatusCode::CREATED, "{}", run.body);
    let run = run.body;
    // A viewer can follow the run but not cancel it.
    let id = run["id"].as_str().unwrap();
    let seen = app.get(&format!("{path}/{id}"), Some(&viewer.cookie)).await;
    assert_eq!(seen.status, StatusCode::OK);
    let cancel = app
        .post(
            &format!("{path}/{id}/cancel"),
            json!({}),
            Some(&viewer.cookie),
        )
        .await;
    assert_eq!(cancel.status, StatusCode::FORBIDDEN);
    assert_eq!(
        app.get(&format!("{path}/{id}"), Some(&outsider.cookie))
            .await
            .status,
        StatusCode::NOT_FOUND
    );
}

#[sqlx::test]
async fn input_is_validated_per_task(db: PgPool) {
    let (app, mock, ana) = setup(db, 3).await;
    let other = app.register("Bia Lima").await;
    let foreign_project = app.create_project(&other, "OTH", "Other").await;
    let path = runs_path(&ana);

    let cases = [
        (json!({ "task": "rm-rf", "input": {} }), "task"),
        (
            json!({ "task": "generate-test-cases", "provider": "gpt-9", "input": { "requirement": REQUIREMENT } }),
            "provider",
        ),
        (
            json!({ "task": "generate-test-cases", "input": { "requirement": "too short" } }),
            "input.requirement",
        ),
        (
            json!({ "task": "audit-repository", "input": { "repository": { "kind": "local", "url": "C:/Users" } } }),
            "input.repository.kind",
        ),
        (
            json!({ "task": "audit-repository", "input": { "repository": { "kind": "github", "url": "https://gitlab.com/a/b" } } }),
            "input.repository.url",
        ),
        (
            json!({ "task": "audit-repository", "input": { "repository": { "kind": "local", "path": "/etc" } } }),
            "input",
        ),
        (
            json!({ "task": "design-tests-from-repository", "input": { "repository": { "kind": "github", "url": "https://github.com/a/b", "ref": "--upload-pack=x" } } }),
            "input.repository.ref",
        ),
        (
            json!({ "task": "write-test-documentation", "input": { "kind": "test_plan", "title": "Plan", "context": "short" } }),
            "input.context",
        ),
        (
            json!({ "task": "generate-test-cases", "project_id": foreign_project, "input": { "requirement": REQUIREMENT } }),
            "project_id",
        ),
    ];
    for (body, field) in cases {
        let response = app.post(&path, body.clone(), Some(&ana.cookie)).await;
        assert_eq!(
            response.status,
            StatusCode::UNPROCESSABLE_ENTITY,
            "{body}: {}",
            response.body
        );
        let fields: Vec<&str> = response.body["error"]["fields"]
            .as_array()
            .unwrap()
            .iter()
            .map(|f| f["field"].as_str().unwrap())
            .collect();
        assert!(fields.contains(&field), "{body}: {fields:?}");
    }
    assert!(
        mock.starts().is_empty(),
        "nothing reached the agents service"
    );

    // The agents service's own refusal is a 422 too, and no run is kept.
    let rejected = app
        .post(
            &path,
            generate(&format!("REJECT {REQUIREMENT}")),
            Some(&ana.cookie),
        )
        .await;
    assert_eq!(rejected.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(app.get(&path, Some(&ana.cookie)).await.body["total"], 0);
}

#[sqlx::test]
async fn a_run_succeeds_with_its_events_output_and_usage(db: PgPool) {
    let (app, mock, ana) = setup(db, 3).await;
    let project = app.create_project(&ana, "CHK", "Checkout").await;

    let run = start(
        &app,
        &ana,
        json!({
            "task": "generate-test-cases",
            "project_id": project,
            "label": "Daily transfer limit",
            "input": { "requirement": REQUIREMENT, "maxCases": 10, "language": "pt-BR" }
        }),
    )
    .await;
    assert_eq!(run["status"], "running");
    assert_eq!(
        run["provider"], "replay",
        "the provider the agents service used"
    );
    assert_eq!(run["label"], "Daily transfer limit");
    // Only known fields reach the agents service, defaults are not invented.
    assert_eq!(
        mock.starts()[0]["input"],
        json!({ "requirement": REQUIREMENT, "maxCases": 10, "language": "pt-BR" })
    );
    assert_eq!(mock.starts()[0]["provider"], "claude-code");

    let id = run["id"].as_str().unwrap();
    let done = wait_finished(&app, &ana, id).await;
    assert_eq!(done["status"], "succeeded", "{done}");
    assert_eq!(done["output"]["testCases"].as_array().unwrap().len(), 3);
    assert_eq!(done["model"], "mock-model");
    assert_eq!(done["usage"]["output_tokens"], 340);
    assert_eq!(done["turns"], 3);
    assert!(done["error"].is_null());
    assert!(done["finished_at"].is_string());

    let events = app
        .get(
            &format!("{}/{id}/events", runs_path(&ana)),
            Some(&ana.cookie),
        )
        .await;
    assert_eq!(events.status, StatusCode::OK);
    assert!(
        events
            .content_type
            .as_deref()
            .unwrap()
            .starts_with("text/event-stream")
    );
    let stream = sse(&events.text);
    let progress: Vec<&Value> = stream
        .iter()
        .filter(|(e, _)| e == "progress")
        .map(|(_, d)| d)
        .collect();
    assert_eq!(progress.len(), 2);
    assert_eq!(progress[0]["seq"], 1);
    assert_eq!(progress[0]["type"], "status");
    assert_eq!(progress[1]["payload"]["message"], "Writing test cases");
    assert_eq!(stream.last().unwrap().0, "done");
    assert_eq!(stream.last().unwrap().1["status"], "succeeded");
    assert!(events.text.contains("id: 2\n"));

    let list = app
        .get(
            &format!(
                "{}?task=generate-test-cases&status=succeeded&project_id={project}",
                runs_path(&ana)
            ),
            Some(&ana.cookie),
        )
        .await;
    assert_eq!(list.body["total"], 1);
    assert_eq!(list.body["items"][0]["id"], id);
    assert!(list.body["items"][0].get("output").is_none());
    assert!(
        app.audit_actions()
            .await
            .contains(&"agent_run.started".to_owned())
    );

    let bad_filter = app
        .get(
            &format!("{}?status=done", runs_path(&ana)),
            Some(&ana.cookie),
        )
        .await;
    assert_eq!(bad_filter.status, StatusCode::UNPROCESSABLE_ENTITY);
}

#[sqlx::test]
async fn a_failed_run_keeps_the_reason(db: PgPool) {
    let (app, _mock, ana) = setup(db, 3).await;
    let run = start(&app, &ana, generate(&format!("FAIL {REQUIREMENT}"))).await;
    let done = wait_finished(&app, &ana, run["id"].as_str().unwrap()).await;
    assert_eq!(done["status"], "failed");
    assert_eq!(done["error"]["code"], "max_turns");
    assert!(done["output"].is_null());
}

#[sqlx::test]
async fn an_audit_keeps_static_analysis_and_its_score(db: PgPool) {
    let (app, _mock, ana) = setup(db, 3).await;
    let run = start(
        &app,
        &ana,
        json!({
            "task": "audit-repository",
            "input": { "repository": { "kind": "github", "url": "https://github.com/Acme/Shop.git" }, "coverageReport": "TN:\nend_of_record\n" }
        }),
    )
    .await;
    assert_eq!(run["label"], "Acme/Shop");
    assert_eq!(run["repository_url"], "https://github.com/acme/shop");
    let done = wait_finished(&app, &ana, run["id"].as_str().unwrap()).await;
    assert_eq!(done["static_analysis"]["status"], "ok");
    assert_eq!(done["static_analysis"]["facts"]["summary"]["testFiles"], 2);

    let history = app
        .get(
            &format!(
                "{}?repository=https://github.com/acme/shop/",
                runs_path(&ana)
            ),
            Some(&ana.cookie),
        )
        .await;
    assert_eq!(history.body["total"], 1);
    assert_eq!(history.body["items"][0]["reliability_score"], 42);
}

#[sqlx::test]
async fn cancel_stops_a_running_run(db: PgPool) {
    let (app, _mock, ana) = setup(db, 3).await;
    let run = start(&app, &ana, generate(&format!("HOLD {REQUIREMENT}"))).await;
    let id = run["id"].as_str().unwrap();
    let path = format!("{}/{id}/cancel", runs_path(&ana));

    let cancel = app.post(&path, json!({}), Some(&ana.cookie)).await;
    assert_eq!(cancel.status, StatusCode::ACCEPTED, "{}", cancel.body);
    let done = wait_finished(&app, &ana, id).await;
    assert_eq!(done["status"], "cancelled");

    let again = app.post(&path, json!({}), Some(&ana.cookie)).await;
    assert_eq!(again.status, StatusCode::CONFLICT);
    assert!(
        app.audit_actions()
            .await
            .contains(&"agent_run.cancelled".to_owned())
    );
}

#[sqlx::test]
async fn the_event_stream_replays_and_resumes_after_last_event_id(db: PgPool) {
    let (app, _mock, ana) = setup(db, 3).await;
    let run = start(&app, &ana, generate(REQUIREMENT)).await;
    let id = run["id"].as_str().unwrap();
    wait_finished(&app, &ana, id).await;
    let path = format!("{}/{id}/events", runs_path(&ana));

    let resumed = app
        .get_with_headers(&path, &[("last-event-id", "1")], Some(&ana.cookie))
        .await;
    let stream = sse(&resumed.text);
    assert_eq!(stream.len(), 2, "{}", resumed.text);
    assert_eq!(stream[0].1["seq"], 2);
    assert_eq!(stream[1].0, "done");

    let caught_up = app
        .get_with_headers(&path, &[("last-event-id", "2")], Some(&ana.cookie))
        .await;
    assert_eq!(sse(&caught_up.text).len(), 1);

    let outsider = app.register("Otto Outsider").await;
    assert_eq!(
        app.get(&path, Some(&outsider.cookie)).await.status,
        StatusCode::NOT_FOUND
    );
    let unknown = format!("{}/{}/events", runs_path(&ana), Uuid::now_v7());
    assert_eq!(
        app.get(&unknown, Some(&ana.cookie)).await.status,
        StatusCode::NOT_FOUND
    );
}

#[sqlx::test]
async fn the_event_stream_follows_a_live_run_until_it_ends(db: PgPool) {
    let (app, _mock, ana) = setup(db, 3).await;
    let run = start(&app, &ana, generate(&format!("SLOW {REQUIREMENT}"))).await;
    let id = run["id"].as_str().unwrap();

    // Opened while the run is still going: the body ends only after `done`.
    let events = app
        .get(
            &format!("{}/{id}/events", runs_path(&ana)),
            Some(&ana.cookie),
        )
        .await;
    let stream = sse(&events.text);
    let seqs: Vec<i64> = stream
        .iter()
        .filter(|(e, _)| e == "progress")
        .map(|(_, d)| d["seq"].as_i64().unwrap())
        .collect();
    assert_eq!(seqs, [1, 2, 3]);
    assert_eq!(stream.last().unwrap().0, "done");
    assert_eq!(stream.last().unwrap().1["status"], "succeeded");
    assert!(app.state.agents.hub.is_empty(), "channels are released");
}

#[sqlx::test]
async fn generated_cases_are_saved_to_the_library(db: PgPool) {
    let (app, _mock, ana) = setup(db, 3).await;
    let lib = app.library(&ana, "CHK").await;
    let folder = app.create_folder(&ana, &lib, "AI", None).await;
    let run = start(&app, &ana, generate(REQUIREMENT)).await;
    let id = run["id"].as_str().unwrap();
    wait_finished(&app, &ana, id).await;
    let save = lib.path(&format!("/agent-runs/{id}/save-cases"));

    let response = app
        .post(
            &save,
            json!({
                "folder_id": folder,
                "cases": [
                    { "index": 2 },
                    { "index": 0, "edits": { "title": "Edited by the reviewer", "priority": "low" } }
                ]
            }),
            Some(&ana.cookie),
        )
        .await;
    assert_eq!(response.status, StatusCode::CREATED, "{}", response.body);
    let created = response.body["created"].as_array().unwrap();
    assert_eq!(created[0]["key"], "CHK-T1");
    assert_eq!(created[0]["index"], 2);
    assert_eq!(created[1]["key"], "CHK-T2");
    assert_eq!(created[1]["title"], "Edited by the reviewer");

    let case = app.get(&lib.path("/cases/CHK-T2"), Some(&ana.cookie)).await;
    assert_eq!(case.body["source"], "ai");
    assert_eq!(case.body["source_meta"]["run_id"], id);
    assert_eq!(case.body["source_meta"]["task"], "generate-test-cases");
    assert_eq!(case.body["source_meta"]["model"], "mock-model");
    assert_eq!(case.body["priority"], "low");
    assert_eq!(case.body["status"], "draft");
    assert_eq!(case.body["folder_id"], folder.as_str());
    assert_eq!(case.body["steps"].as_array().unwrap().len(), 2);
    assert_eq!(case.body["labels"], json!(["boundary-values", "transfers"]));
    let versions = app
        .get(&lib.path("/cases/CHK-T2/versions"), Some(&ana.cookie))
        .await;
    assert_eq!(versions.body[0]["version"], 1);
    assert_eq!(versions.body[0]["change"], "created");

    let list = app.get(&lib.path("/cases"), Some(&ana.cookie)).await;
    assert!(
        list.body["items"]
            .as_array()
            .unwrap()
            .iter()
            .all(|c| c["source"] == "ai")
    );
    assert!(
        app.audit_actions()
            .await
            .contains(&"agent_run.cases_saved".to_owned())
    );

    // Bad selections are refused whole.
    for (body, field) in [
        (json!({ "cases": [{ "index": 3 }] }), "cases[0].index"),
        (
            json!({ "cases": [{ "index": 0 }, { "index": 0 }] }),
            "cases[1].index",
        ),
        (
            json!({ "cases": [{ "index": 1, "edits": { "title": " " } }] }),
            "cases[0].title",
        ),
        (json!({ "cases": [] }), "cases"),
        (
            json!({ "folder_id": Uuid::now_v7(), "cases": [{ "index": 1 }] }),
            "folder_id",
        ),
    ] {
        let refused = app.post(&save, body.clone(), Some(&ana.cookie)).await;
        assert_eq!(
            refused.status,
            StatusCode::UNPROCESSABLE_ENTITY,
            "{body}: {}",
            refused.body
        );
        assert_eq!(refused.body["error"]["fields"][0]["field"], field, "{body}");
    }
    let count = app.get(&lib.path("/cases"), Some(&ana.cookie)).await;
    assert_eq!(count.body["total"], 2);

    // A viewer may not write tests.
    let viewer = app.register("Vera Viewer").await;
    app.add_member(&ana, &viewer, "viewer").await;
    let as_viewer = app
        .post(
            &save,
            json!({ "cases": [{ "index": 1 }] }),
            Some(&viewer.cookie),
        )
        .await;
    assert_eq!(as_viewer.status, StatusCode::FORBIDDEN);
}

#[sqlx::test]
async fn only_succeeded_case_generation_runs_can_be_saved(db: PgPool) {
    let (app, _mock, ana) = setup(db, 3).await;
    let lib = app.library(&ana, "CHK").await;

    let failed = start(&app, &ana, generate(&format!("FAIL {REQUIREMENT}"))).await;
    let failed_id = failed["id"].as_str().unwrap();
    wait_finished(&app, &ana, failed_id).await;
    let audit = start(
        &app,
        &ana,
        json!({ "task": "audit-repository", "input": { "repository": { "kind": "github", "url": "https://github.com/a/b" } } }),
    )
    .await;
    let audit_id = audit["id"].as_str().unwrap();
    wait_finished(&app, &ana, audit_id).await;

    for id in [failed_id, audit_id] {
        let response = app
            .post(
                &lib.path(&format!("/agent-runs/{id}/save-cases")),
                json!({ "cases": [{ "index": 0 }] }),
                Some(&ana.cookie),
            )
            .await;
        assert_eq!(response.status, StatusCode::CONFLICT, "{}", response.body);
    }
    let unknown = app
        .post(
            &lib.path(&format!("/agent-runs/{}/save-cases", Uuid::now_v7())),
            json!({ "cases": [{ "index": 0 }] }),
            Some(&ana.cookie),
        )
        .await;
    assert_eq!(unknown.status, StatusCode::NOT_FOUND);
}

#[sqlx::test]
async fn runs_stay_inside_their_workspace(db: PgPool) {
    let (app, _mock, ana) = setup(db, 3).await;
    let lib = app.library(&ana, "CHK").await;
    let run = start(&app, &ana, generate(REQUIREMENT)).await;
    let id = run["id"].as_str().unwrap();
    wait_finished(&app, &ana, id).await;

    // Bruno owns another workspace with its own project and folder.
    let bruno = app.register("Bruno Costa").await;
    let bruno_lib = app.library(&bruno, "OTH").await;
    let bruno_folder = app.create_folder(&bruno, &bruno_lib, "Mine", None).await;
    let bruno_runs = runs_path(&bruno);

    // Ana's run through Bruno's workspace path does not exist.
    let get = app
        .get(&format!("{bruno_runs}/{id}"), Some(&bruno.cookie))
        .await;
    assert_eq!(get.status, StatusCode::NOT_FOUND, "{}", get.body);
    let events = app
        .get(&format!("{bruno_runs}/{id}/events"), Some(&bruno.cookie))
        .await;
    assert_eq!(events.status, StatusCode::NOT_FOUND);
    let cancel = app
        .post(
            &format!("{bruno_runs}/{id}/cancel"),
            json!({}),
            Some(&bruno.cookie),
        )
        .await;
    assert_eq!(cancel.status, StatusCode::NOT_FOUND);
    let save = app
        .post(
            &bruno_lib.path(&format!("/agent-runs/{id}/save-cases")),
            json!({ "cases": [{ "index": 0 }] }),
            Some(&bruno.cookie),
        )
        .await;
    assert_eq!(save.status, StatusCode::NOT_FOUND, "{}", save.body);
    let list = app.get(&bruno_runs, Some(&bruno.cookie)).await;
    assert_eq!(list.body["total"], 0, "{}", list.body);

    // Through Ana's own paths, Bruno is not a member: 404, not 403.
    let ana_runs = runs_path(&ana);
    for path in [
        format!("{ana_runs}/{id}"),
        ana_runs.clone(),
        format!("/v1/workspaces/{}/agents/providers", ana.workspace_id),
    ] {
        let response = app.get(&path, Some(&bruno.cookie)).await;
        assert_eq!(response.status, StatusCode::NOT_FOUND, "{path}");
    }
    let cancel = app
        .post(
            &format!("{ana_runs}/{id}/cancel"),
            json!({}),
            Some(&bruno.cookie),
        )
        .await;
    assert_eq!(cancel.status, StatusCode::NOT_FOUND);
    let save = app
        .post(
            &lib.path(&format!("/agent-runs/{id}/save-cases")),
            json!({ "cases": [{ "index": 0 }] }),
            Some(&bruno.cookie),
        )
        .await;
    assert_eq!(save.status, StatusCode::NOT_FOUND);

    // A folder of another project cannot be the target.
    let foreign_folder = app
        .post(
            &lib.path(&format!("/agent-runs/{id}/save-cases")),
            json!({ "folder_id": bruno_folder, "cases": [{ "index": 0 }] }),
            Some(&ana.cookie),
        )
        .await;
    assert_eq!(
        foreign_folder.status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "{}",
        foreign_folder.body
    );
}

#[sqlx::test]
async fn cancelling_a_finished_run_is_a_conflict(db: PgPool) {
    let (app, _mock, ana) = setup(db, 3).await;
    let run = start(&app, &ana, generate(REQUIREMENT)).await;
    let id = run["id"].as_str().unwrap();
    wait_finished(&app, &ana, id).await;

    let cancel = app
        .post(
            &format!("{}/{id}/cancel", runs_path(&ana)),
            json!({}),
            Some(&ana.cookie),
        )
        .await;
    assert_eq!(cancel.status, StatusCode::CONFLICT, "{}", cancel.body);
    let finished = app
        .get(&format!("{}/{id}", runs_path(&ana)), Some(&ana.cookie))
        .await;
    assert_eq!(finished.body["status"], "succeeded");
}

#[sqlx::test]
async fn a_workspace_runs_a_limited_number_of_runs_at_once(db: PgPool) {
    let (app, _mock, ana) = setup(db, 2).await;
    let hold = generate(&format!("HOLD {REQUIREMENT}"));
    let first = start(&app, &ana, hold.clone()).await;
    start(&app, &ana, hold.clone()).await;

    let third = app
        .post(&runs_path(&ana), hold.clone(), Some(&ana.cookie))
        .await;
    assert_eq!(third.status, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(third.error_code(), "too_many_runs");

    // Another workspace has its own allowance.
    let bia = app.register("Bia Lima").await;
    start(&app, &bia, hold.clone()).await;

    let id = first["id"].as_str().unwrap();
    app.post(
        &format!("{}/{id}/cancel", runs_path(&ana)),
        json!({}),
        Some(&ana.cookie),
    )
    .await;
    wait_finished(&app, &ana, id).await;
    start(&app, &ana, hold).await;
}

#[sqlx::test]
async fn runs_left_active_by_a_restart_are_resumed_or_failed(db: PgPool) {
    let (app, mock, ana) = setup(db, 3).await;
    let workspace = Uuid::parse_str(&ana.workspace_id).unwrap();
    let user = Uuid::parse_str(&ana.id).unwrap();
    mock.seed_succeeded_run("remote-known", mock_agents_output());

    let insert = |status: &'static str, remote: Option<&'static str>| {
        let db = app.db.clone();
        async move {
            let id = Uuid::now_v7();
            sqlx::query(
                "insert into agent_runs (id, workspace_id, task, provider, status, label, input, remote_run_id, created_by)
                 values ($1, $2, 'generate-test-cases', 'replay', $3::agent_run_status, 'Before the restart', '{}', $4, $5)",
            )
            .bind(id)
            .bind(workspace)
            .bind(status)
            .bind(remote)
            .bind(user)
            .execute(&db)
            .await
            .unwrap();
            id.to_string()
        }
    };
    let known = insert("running", Some("remote-known")).await;
    let forgotten = insert("running", Some("remote-forgotten")).await;
    let never_started = insert("queued", None).await;

    let resumed = qa_hub_api::agents::recover(&app.db, &app.state.agents)
        .await
        .unwrap();
    assert_eq!(resumed, 2);

    let known = wait_finished(&app, &ana, &known).await;
    assert_eq!(known["status"], "succeeded");
    assert_eq!(known["output"]["testCases"].as_array().unwrap().len(), 3);
    let events =
        sqlx::query_scalar::<_, i64>("select count(*) from agent_run_events where run_id = $1")
            .bind(Uuid::parse_str(known["id"].as_str().unwrap()).unwrap())
            .fetch_one(&app.db)
            .await
            .unwrap();
    assert_eq!(events, 2, "events are stored once");

    let forgotten = wait_finished(&app, &ana, &forgotten).await;
    assert_eq!(forgotten["status"], "failed");
    assert_eq!(forgotten["error"]["code"], "interrupted");
    let never_started = wait_finished(&app, &ana, &never_started).await;
    assert_eq!(never_started["error"]["code"], "interrupted");
}

fn mock_agents_output() -> Value {
    common::mock_agents::test_case_set()
}
