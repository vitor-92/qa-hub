//! Atlassian integration: connecting with encrypted credentials, the SSRF
//! policy, project settings, Jira bugs from executions, issue links and
//! statuses, cases pushed to Jira, error mapping and who may do what. Jira
//! and Confluence are a wiremock server.

#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use axum::http::StatusCode;
use common::{
    Library, PNG, TestApp, TestUser,
    atlassian::{self, EMAIL, TOKEN},
    config, three_step_case,
};
use serde_json::{Value, json};
use sqlx::PgPool;
use wiremock::{
    Mock, MockServer, ResponseTemplate,
    matchers::{method, path},
};

fn integrations(user: &TestUser) -> String {
    format!("/v1/workspaces/{}/integrations", user.workspace_id)
}

/// Every string anywhere in a JSON value, for "the token never appears" checks.
fn all_text(value: &Value) -> String {
    value.to_string()
}

#[sqlx::test]
async fn connect_test_and_disconnect_without_ever_returning_the_token(db: PgPool) {
    let app = TestApp::new(db);
    let owner = app.register("Olga Owner").await;
    let server = atlassian::server().await;

    let connected = app.connect_atlassian(&owner, &server).await;
    assert_eq!(connected["base_url"], server.uri());
    assert_eq!(connected["account_email"], EMAIL);
    assert_eq!(connected["account_name"], "QA Bot");
    assert_eq!(connected["status"], "connected");
    assert_eq!(connected["token_hint"], "•••• 9f3a");
    assert!(!all_text(&connected).contains(TOKEN));

    // The credentials reached Atlassian as HTTP Basic auth.
    let requests = server.received_requests().await.unwrap();
    let auth = requests[0]
        .headers
        .get("authorization")
        .unwrap()
        .to_str()
        .unwrap();
    assert!(auth.starts_with("Basic "));

    // At rest the token is ciphertext: version byte, nonce, ciphertext.
    let (blob, version, hint): (Vec<u8>, i16, String) = sqlx::query_as(
        "select secret_ciphertext, key_version, secret_hint from integration_connections",
    )
    .fetch_one(&app.db)
    .await
    .unwrap();
    assert_eq!(version, 1);
    assert_eq!(blob[0], 1);
    assert_eq!(hint, "9f3a");
    assert!(!blob.windows(TOKEN.len()).any(|w| w == TOKEN.as_bytes()));
    assert!(blob.len() >= 1 + 12 + TOKEN.len() + 16);

    let overview = app.get(&integrations(&owner), Some(&owner.cookie)).await;
    assert_eq!(overview.status, StatusCode::OK, "{}", overview.body);
    assert!(!overview.text.contains(TOKEN));
    assert_eq!(overview.body["atlassian"]["token_hint"], "•••• 9f3a");

    // The audit log names the site and account, never the token.
    let metadata: Vec<Value> =
        sqlx::query_scalar("select metadata from audit_log where action like 'integration.%'")
            .fetch_all(&app.db)
            .await
            .unwrap();
    assert_eq!(metadata.len(), 1);
    assert!(!all_text(&metadata[0]).contains(TOKEN));

    let tested = app
        .post(
            &format!("{}/atlassian/test", integrations(&owner)),
            json!({}),
            Some(&owner.cookie),
        )
        .await;
    assert_eq!(tested.status, StatusCode::OK, "{}", tested.body);
    assert_eq!(tested.body["status"], "connected");

    // Atlassian starts refusing the token: the test records it.
    server.reset().await;
    atlassian::mount_myself(&server, 401).await;
    let failing = app
        .post(
            &format!("{}/atlassian/test", integrations(&owner)),
            json!({}),
            Some(&owner.cookie),
        )
        .await;
    assert_eq!(failing.status, StatusCode::OK);
    assert_eq!(failing.body["status"], "failing");
    assert!(
        failing.body["last_check_error"]
            .as_str()
            .unwrap()
            .contains("401")
    );

    let gone = app
        .delete(
            &format!("{}/atlassian", integrations(&owner)),
            Some(&owner.cookie),
        )
        .await;
    assert_eq!(gone.status, StatusCode::NO_CONTENT);
    let overview = app.get(&integrations(&owner), Some(&owner.cookie)).await;
    assert!(overview.body["atlassian"].is_null());
    let actions: Vec<String> = app
        .audit_actions()
        .await
        .into_iter()
        .filter(|action| action.starts_with("integration."))
        .collect();
    assert_eq!(
        actions,
        ["integration.connected", "integration.disconnected"]
    );
}

#[sqlx::test]
async fn wrong_credentials_are_not_stored(db: PgPool) {
    let app = TestApp::new(db);
    let owner = app.register("Olga Owner").await;
    let server = MockServer::start().await;
    atlassian::mount_myself(&server, 401).await;

    let response = app
        .post(
            &format!("{}/atlassian", integrations(&owner)),
            json!({ "base_url": server.uri(), "email": EMAIL, "api_token": TOKEN }),
            Some(&owner.cookie),
        )
        .await;
    assert_eq!(
        response.status,
        StatusCode::BAD_GATEWAY,
        "{}",
        response.body
    );
    assert_eq!(response.error_code(), "jira_unauthorized");
    let rows: i64 = sqlx::query_scalar("select count(*) from integration_connections")
        .fetch_one(&app.db)
        .await
        .unwrap();
    assert_eq!(rows, 0);
}

#[sqlx::test]
async fn only_atlassian_cloud_urls_are_accepted_without_the_test_flag(db: PgPool) {
    let mut strict = config();
    strict.integrations.allow_insecure_base_url = false;
    let app = TestApp::with_config(db.clone(), strict);
    let owner = app.register("Olga Owner").await;
    let server = atlassian::server().await;

    for base_url in [
        server.uri(),
        "https://evil.example.com".to_owned(),
        "http://acme.atlassian.net".to_owned(),
        "https://acme.atlassian.net.evil.com".to_owned(),
        "https://169.254.169.254".to_owned(),
    ] {
        let response = app
            .post(
                &format!("{}/atlassian", integrations(&owner)),
                json!({ "base_url": base_url, "email": EMAIL, "api_token": TOKEN }),
                Some(&owner.cookie),
            )
            .await;
        assert_eq!(
            response.status,
            StatusCode::UNPROCESSABLE_ENTITY,
            "{base_url}"
        );
        assert_eq!(response.body["error"]["fields"][0]["field"], "base_url");
    }
    assert!(server.received_requests().await.unwrap().is_empty());

    // A connection stored while the flag was on is refused once it is off.
    let lenient = TestApp::new(db);
    lenient.connect_atlassian(&owner, &server).await;
    let refused = app
        .get(
            &format!("{}/atlassian/jira/projects", integrations(&owner)),
            Some(&owner.cookie),
        )
        .await;
    assert_eq!(refused.status, StatusCode::CONFLICT);
    assert_eq!(refused.error_code(), "integration_base_url_refused");
}

#[sqlx::test]
async fn without_a_key_integrations_are_disabled(db: PgPool) {
    let mut disabled = config();
    disabled.integrations.keyring = None;
    let app = TestApp::with_config(db, disabled);
    let owner = app.register("Olga Owner").await;

    let response = app.get(&integrations(&owner), Some(&owner.cookie)).await;
    assert_eq!(response.status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(response.error_code(), "integrations_disabled");
    assert!(
        response.body["error"]["message"]
            .as_str()
            .unwrap()
            .contains("INTEGRATIONS_ENCRYPTION_KEY")
    );

    // Documents still work: only publishing needs Confluence.
    let doc = app
        .post(
            &format!("/v1/workspaces/{}/documents", owner.workspace_id),
            json!({ "title": "Plan", "kind": "test_plan" }),
            Some(&owner.cookie),
        )
        .await;
    assert_eq!(doc.status, StatusCode::CREATED);
}

#[sqlx::test]
async fn a_token_encrypted_with_another_key_is_reported_not_leaked(db: PgPool) {
    let app = TestApp::new(db.clone());
    let owner = app.register("Olga Owner").await;
    let server = atlassian::server().await;
    app.connect_atlassian(&owner, &server).await;

    let mut other_key = config();
    other_key.integrations.keyring = Some(qa_hub_api::integrations::crypto::Keyring::single(
        1, &[7; 32],
    ));
    let rotated_badly = TestApp::with_config(db, other_key);
    let response = rotated_badly
        .post(
            &format!("{}/atlassian/test", integrations(&owner)),
            json!({}),
            Some(&owner.cookie),
        )
        .await;
    assert_eq!(response.status, StatusCode::CONFLICT);
    assert_eq!(response.error_code(), "integration_secret_unreadable");
}

#[sqlx::test]
async fn managing_needs_manage_integrations_and_strangers_get_404(db: PgPool) {
    let app = TestApp::new(db);
    let owner = app.register("Olga Owner").await;
    let server = atlassian::server().await;
    let lib = app.library(&owner, "CHK").await;
    app.connect_atlassian(&owner, &server).await;

    let base = integrations(&owner);
    let settings = format!("{base}/projects/{}", lib.project_id);
    for role in ["viewer", "tester", "lead"] {
        let user = app.register(&format!("{role} user")).await;
        app.add_member(&owner, &user, role).await;
        let read = app.get(&base, Some(&user.cookie)).await;
        assert_eq!(read.status, StatusCode::OK, "{role} reads the status");
        assert!(!read.text.contains(TOKEN));
        for response in [
            app.post(
                &format!("{base}/atlassian"),
                json!({ "base_url": server.uri(), "email": EMAIL, "api_token": TOKEN }),
                Some(&user.cookie),
            )
            .await,
            app.patch(&format!("{base}/atlassian"), json!({}), Some(&user.cookie))
                .await,
            app.delete(&format!("{base}/atlassian"), Some(&user.cookie))
                .await,
            app.post(
                &format!("{base}/atlassian/test"),
                json!({}),
                Some(&user.cookie),
            )
            .await,
            app.get(
                &format!("{base}/atlassian/jira/projects"),
                Some(&user.cookie),
            )
            .await,
            app.put(&settings, json!({}), Some(&user.cookie)).await,
        ] {
            assert_eq!(
                response.status,
                StatusCode::FORBIDDEN,
                "{role}: {}",
                response.body
            );
        }
    }
    let admin = app.register("Adam Admin").await;
    app.add_member(&owner, &admin, "admin").await;
    let updated = app
        .patch(
            &format!("{base}/atlassian"),
            json!({ "email": "other@example.com" }),
            Some(&admin.cookie),
        )
        .await;
    assert_eq!(updated.status, StatusCode::OK, "{}", updated.body);
    assert_eq!(updated.body["account_email"], "other@example.com");
    assert_eq!(updated.body["token_hint"], "•••• 9f3a");

    let stranger = app.register("Stan Stranger").await;
    assert_eq!(
        app.get(&base, Some(&stranger.cookie)).await.status,
        StatusCode::NOT_FOUND
    );
    assert_eq!(app.get(&base, None).await.status, StatusCode::UNAUTHORIZED);
}

#[sqlx::test]
async fn project_settings_come_from_jira_and_confluence_listings(db: PgPool) {
    let app = TestApp::new(db);
    let owner = app.register("Olga Owner").await;
    let server = atlassian::server().await;
    atlassian::mount_catalog(&server).await;
    let lib = app.library(&owner, "CHK").await;
    let base = integrations(&owner);

    // Not connected yet.
    let early = app
        .get(
            &format!("{base}/atlassian/jira/projects"),
            Some(&owner.cookie),
        )
        .await;
    assert_eq!(early.status, StatusCode::CONFLICT);
    assert_eq!(early.error_code(), "integration_not_connected");

    app.connect_atlassian(&owner, &server).await;
    let projects = app
        .get(
            &format!("{base}/atlassian/jira/projects"),
            Some(&owner.cookie),
        )
        .await;
    assert_eq!(projects.status, StatusCode::OK, "{}", projects.body);
    assert_eq!(projects.body[0]["key"], "PAY");
    let types = app
        .get(
            &format!("{base}/atlassian/jira/projects/pay/issue-types"),
            Some(&owner.cookie),
        )
        .await;
    assert_eq!(types.status, StatusCode::OK, "{}", types.body);
    let names: Vec<&str> = types
        .body
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["Bug", "Test"], "sub-tasks are left out");
    let spaces = app
        .get(
            &format!("{base}/atlassian/confluence/spaces"),
            Some(&owner.cookie),
        )
        .await;
    assert_eq!(spaces.body[0]["key"], "QA");

    let overview = app.get(&base, Some(&owner.cookie)).await;
    assert_eq!(overview.body["projects"][0]["project_key"], "CHK");
    assert_eq!(overview.body["projects"][0]["jira_bugs_ready"], false);

    let saved = app.configure_project(&owner, &lib).await;
    assert_eq!(saved["jira_project_key"], "PAY");
    assert_eq!(saved["jira_bug_issue_type"]["name"], "Bug");
    assert_eq!(saved["jira_bugs_ready"], true);
    assert_eq!(saved["jira_tests_ready"], true);
    assert_eq!(saved["confluence_ready"], true);

    let invalid = app
        .put(
            &format!("{base}/projects/{}", lib.project_id),
            json!({ "jira_project_key": "pay one", "confluence_parent_page_id": "../x" }),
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
    assert_eq!(fields, ["jira_project_key", "confluence_parent_page_id"]);
}

/// Owner, a CHK project configured for PAY, and one failed execution of a
/// three-step case with a screenshot on step 2.
struct BugSetup {
    app: TestApp,
    owner: TestUser,
    lib: Library,
    server: MockServer,
    execution: String,
}

impl BugSetup {
    fn bug_path(&self) -> String {
        self.lib
            .path(&format!("/executions/{}/jira-bug", self.execution))
    }
}

async fn failed_execution(db: PgPool) -> BugSetup {
    let app = TestApp::new(db);
    let owner = app.register("Olga Owner").await;
    let lib = app.library(&owner, "CHK").await;
    let case = app
        .create_case(&owner, &lib, three_step_case("Pay with Pix"))
        .await;
    let cycle = app.create_cycle(&owner, &lib, "Sprint 43").await;
    let execution = app
        .add_to_cycle(&owner, &lib, &cycle, &[case["id"].as_str().unwrap()])
        .await
        .remove(0);
    assert_eq!(
        app.record_step(&owner, &lib, &execution, 1, "passed")
            .await
            .status,
        StatusCode::OK
    );
    let step = app
        .put(
            &lib.path(&format!("/executions/{execution}/steps/2")),
            json!({ "status": "failed", "actual_result": "Error 500 on the QR code screen" }),
            Some(&owner.cookie),
        )
        .await;
    assert_eq!(step.status, StatusCode::OK, "{}", step.body);
    let upload = app
        .upload(
            &lib.path(&format!("/executions/{execution}/evidence")),
            "qr-error.png",
            PNG,
            Some(2),
            Some(&owner.cookie),
        )
        .await;
    assert_eq!(upload.status, StatusCode::CREATED, "{}", upload.body);
    assert_eq!(
        app.record_result(&owner, &lib, &execution, "failed")
            .await
            .status,
        StatusCode::OK
    );
    let server = atlassian::server().await;
    BugSetup {
        app,
        owner,
        lib,
        server,
        execution,
    }
}

#[sqlx::test]
async fn a_bug_needs_a_connection_and_a_configured_project(db: PgPool) {
    let s = failed_execution(db).await;
    let early = s
        .app
        .post(&s.bug_path(), json!({}), Some(&s.owner.cookie))
        .await;
    assert_eq!(early.status, StatusCode::CONFLICT);
    assert_eq!(early.error_code(), "integration_not_configured");

    s.app.configure_project(&s.owner, &s.lib).await;
    let unconnected = s
        .app
        .post(&s.bug_path(), json!({}), Some(&s.owner.cookie))
        .await;
    assert_eq!(unconnected.status, StatusCode::CONFLICT);
    assert_eq!(unconnected.error_code(), "integration_not_connected");
}

#[sqlx::test]
async fn a_bug_is_filed_with_steps_evidence_and_a_link_back(db: PgPool) {
    let s = failed_execution(db).await;
    s.app.connect_atlassian(&s.owner, &s.server).await;
    s.app.configure_project(&s.owner, &s.lib).await;
    atlassian::mount_create_issue(&s.server, "PAY-101").await;

    let response = s
        .app
        .post(
            &s.bug_path(),
            json!({ "priority": "High", "labels": ["checkout", "pix"] }),
            Some(&s.owner.cookie),
        )
        .await;
    assert_eq!(response.status, StatusCode::CREATED, "{}", response.body);
    assert_eq!(response.body["issue"]["key"], "PAY-101");
    assert!(
        response.body["issue"]["url"]
            .as_str()
            .unwrap()
            .ends_with("/browse/PAY-101")
    );
    assert_eq!(response.body["attachments_uploaded"], 1);
    assert_eq!(response.body["warnings"], json!([]));

    // The issue: project, type, labels, priority, and the steps table.
    let created = atlassian::bodies(&s.server, "POST", "/rest/api/3/issue").await;
    let fields = &created[0]["fields"];
    assert_eq!(fields["project"]["key"], "PAY");
    assert_eq!(fields["issuetype"]["id"], "10004");
    assert_eq!(fields["priority"]["name"], "High");
    assert_eq!(fields["labels"], json!(["qa-hub", "checkout", "pix"]));
    assert!(
        fields["summary"]
            .as_str()
            .unwrap()
            .starts_with("[CHK-T1] Pay with Pix")
    );
    let description = fields["description"].to_string();
    assert_eq!(fields["description"]["type"], "doc");
    assert!(description.contains(r#""type":"table""#));
    for text in [
        "Steps to reproduce",
        "Pay with Pix",
        "Error 500 on the QR code screen",
        "A QR code is shown",
        "FAILED",
    ] {
        assert!(
            description.contains(text),
            "{text} missing from {description}"
        );
    }

    // The screenshot was attached, as multipart with the no-check header.
    let requests = s.server.received_requests().await.unwrap();
    let attachment = requests
        .iter()
        .find(|r| r.url.path() == "/rest/api/3/issue/PAY-101/attachments")
        .expect("attachment upload");
    assert_eq!(
        attachment.headers.get("x-atlassian-token").unwrap(),
        "no-check"
    );
    assert!(String::from_utf8_lossy(&attachment.body).contains("filename=\"qr-error.png\""));
    assert!(attachment.body.windows(PNG.len()).any(|w| w == PNG));

    // A remote link points back at the execution in QA Hub.
    let links = atlassian::bodies(&s.server, "POST", "/rest/api/3/issue/PAY-101/remotelink").await;
    let url = links[0]["object"]["url"].as_str().unwrap();
    assert_eq!(
        url,
        format!(
            "http://127.0.0.1:3100/tests/cycles/CHK-C1/executions/{}",
            s.execution
        )
    );

    // The issue is a defect link of the execution.
    let defects = &response.body["execution"]["defects"];
    assert_eq!(defects[0]["kind"], "jira_issue");
    assert_eq!(defects[0]["ref"], "PAY-101");
    assert!(
        s.app
            .audit_actions()
            .await
            .contains(&"test_execution.jira_bug_created".to_owned())
    );

    // A second bug for the same attempt is a warning, unless forced.
    let again = s
        .app
        .post(&s.bug_path(), json!({}), Some(&s.owner.cookie))
        .await;
    assert_eq!(again.status, StatusCode::CONFLICT);
    assert_eq!(again.error_code(), "jira_bug_exists");
    assert!(
        again.body["error"]["message"]
            .as_str()
            .unwrap()
            .contains("PAY-101")
    );
    let forced = s
        .app
        .post(
            &s.bug_path(),
            json!({ "force": true, "summary": "Pix QR code fails" }),
            Some(&s.owner.cookie),
        )
        .await;
    assert_eq!(forced.status, StatusCode::CREATED, "{}", forced.body);
    let created = atlassian::bodies(&s.server, "POST", "/rest/api/3/issue").await;
    assert_eq!(created[1]["fields"]["summary"], "Pix QR code fails");
}

#[sqlx::test]
async fn filing_bugs_needs_execute_tests(db: PgPool) {
    let s = failed_execution(db).await;
    s.app.connect_atlassian(&s.owner, &s.server).await;
    s.app.configure_project(&s.owner, &s.lib).await;
    let viewer = s.app.register("Vera Viewer").await;
    s.app.add_member(&s.owner, &viewer, "viewer").await;
    let refused = s
        .app
        .post(&s.bug_path(), json!({}), Some(&viewer.cookie))
        .await;
    assert_eq!(refused.status, StatusCode::FORBIDDEN);

    let stranger = s.app.register("Stan Stranger").await;
    let hidden = s
        .app
        .post(&s.bug_path(), json!({}), Some(&stranger.cookie))
        .await;
    assert_eq!(hidden.status, StatusCode::NOT_FOUND);
    assert!(
        s.server
            .received_requests()
            .await
            .unwrap()
            .iter()
            .all(|r| r.url.path() == "/rest/api/3/myself")
    );
}

#[sqlx::test]
async fn jira_errors_map_to_clear_codes(db: PgPool) {
    let s = failed_execution(db).await;
    s.app.connect_atlassian(&s.owner, &s.server).await;
    s.app.configure_project(&s.owner, &s.lib).await;

    let invalid_label = s
        .app
        .post(
            &s.bug_path(),
            json!({ "labels": ["two words"] }),
            Some(&s.owner.cookie),
        )
        .await;
    assert_eq!(invalid_label.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        invalid_label.body["error"]["fields"][0]["field"],
        "labels[0]"
    );

    Mock::given(method("POST"))
        .and(path("/rest/api/3/issue"))
        .respond_with(ResponseTemplate::new(400).set_body_json(json!({
            "errorMessages": [],
            "errors": { "priority": "Specify the Priority (name) in the string format" }
        })))
        .up_to_n_times(1)
        .mount(&s.server)
        .await;
    let validation = s
        .app
        .post(
            &s.bug_path(),
            json!({ "priority": "P0" }),
            Some(&s.owner.cookie),
        )
        .await;
    assert_eq!(validation.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(validation.error_code(), "jira_validation");
    assert_eq!(validation.body["error"]["fields"][0]["field"], "priority");

    Mock::given(method("POST"))
        .and(path("/rest/api/3/issue"))
        .respond_with(ResponseTemplate::new(429).insert_header("retry-after", "120"))
        .up_to_n_times(1)
        .mount(&s.server)
        .await;
    let limited = s
        .app
        .post(&s.bug_path(), json!({}), Some(&s.owner.cookie))
        .await;
    assert_eq!(limited.status, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(limited.error_code(), "jira_rate_limited");

    Mock::given(method("POST"))
        .and(path("/rest/api/3/issue"))
        .respond_with(
            ResponseTemplate::new(403)
                .set_body_json(json!({ "errorMessages": ["You cannot create issues"] })),
        )
        .up_to_n_times(1)
        .mount(&s.server)
        .await;
    let forbidden = s
        .app
        .post(&s.bug_path(), json!({}), Some(&s.owner.cookie))
        .await;
    assert_eq!(forbidden.status, StatusCode::BAD_GATEWAY);
    assert_eq!(forbidden.error_code(), "jira_forbidden");

    Mock::given(method("POST"))
        .and(path("/rest/api/3/issue"))
        .respond_with(ResponseTemplate::new(401))
        .up_to_n_times(1)
        .mount(&s.server)
        .await;
    let unauthorized = s
        .app
        .post(&s.bug_path(), json!({}), Some(&s.owner.cookie))
        .await;
    assert_eq!(unauthorized.error_code(), "jira_unauthorized");
    // A refused token marks the connection failing.
    let overview = s
        .app
        .get(&integrations(&s.owner), Some(&s.owner.cookie))
        .await;
    assert_eq!(overview.body["atlassian"]["status"], "failing");

    // A site that is down: a port nothing listens on any more.
    let dead_uri = {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        format!("http://{}", listener.local_addr().unwrap())
    };
    sqlx::query("update integration_connections set base_url = $1")
        .bind(&dead_uri)
        .execute(&s.app.db)
        .await
        .unwrap();
    let unreachable = s
        .app
        .post(&s.bug_path(), json!({}), Some(&s.owner.cookie))
        .await;
    assert_eq!(unreachable.status, StatusCode::BAD_GATEWAY);
    assert_eq!(unreachable.error_code(), "jira_unreachable");
}

#[sqlx::test]
async fn issues_are_linked_to_cases_and_their_status_is_cached(db: PgPool) {
    let app = TestApp::new(db);
    let owner = app.register("Olga Owner").await;
    let lib = app.library(&owner, "CHK").await;
    let case = app
        .create_case(&owner, &lib, three_step_case("Pay with Pix"))
        .await;
    let server = atlassian::server().await;
    app.connect_atlassian(&owner, &server).await;
    Mock::given(method("GET"))
        .and(path("/rest/api/3/issue/PAY-7"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(atlassian::issue_json(
                &server,
                "PAY-7",
                "In Progress",
                "indeterminate",
            )),
        )
        // The two link requests check the issue; the status requests below
        // are answered from the cache.
        .expect(2)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/rest/api/3/issue/PAY-404"))
        .respond_with(ResponseTemplate::new(404).set_body_json(json!({
            "errorMessages": ["Issue does not exist or you do not have permission to see it."]
        })))
        .mount(&server)
        .await;

    let link_path = lib.path("/cases/CHK-T1/jira-links");
    let linked = app
        .post(
            &link_path,
            json!({ "key": "pay-7", "version": 1 }),
            Some(&owner.cookie),
        )
        .await;
    assert_eq!(linked.status, StatusCode::OK, "{}", linked.body);
    assert_eq!(linked.body["version"], 2);
    assert_eq!(
        linked.body["links"],
        json!([{ "kind": "jira_issue", "ref": "PAY-7", "title": "Summary of PAY-7" }])
    );
    // Linking again changes nothing.
    let again = app
        .post(&link_path, json!({ "key": "PAY-7" }), Some(&owner.cookie))
        .await;
    assert_eq!(again.body["version"], 2);
    let stale = app
        .post(
            &link_path,
            json!({ "key": "PAY-404", "version": 1 }),
            Some(&owner.cookie),
        )
        .await;
    assert_eq!(stale.status, StatusCode::NOT_FOUND, "{}", stale.body);
    assert_eq!(stale.error_code(), "jira_not_found");

    // Statuses: PAY-7 came from the link above and is served from the cache
    // (the mock expects exactly one call); the unknown key is reported.
    let statuses_path = format!(
        "{}/jira/issues?keys=PAY-7,pay-404,PAY-7",
        integrations(&owner)
    );
    for _ in 0..2 {
        let statuses = app.get(&statuses_path, Some(&owner.cookie)).await;
        assert_eq!(statuses.status, StatusCode::OK, "{}", statuses.body);
        let list = statuses.body.as_array().unwrap();
        assert_eq!(list.len(), 2);
        assert_eq!(list[0]["key"], "PAY-7");
        assert_eq!(list[0]["found"], true);
        assert_eq!(list[0]["status"], "In Progress");
        assert_eq!(list[0]["category"], "in_progress");
        assert_eq!(list[0]["assignee"], "Ana Souza");
        assert_eq!(list[1]["key"], "PAY-404");
        assert_eq!(list[1]["found"], false);
    }
    assert_eq!(
        atlassian::count(&server, "GET", "/rest/api/3/issue/PAY-404").await,
        2
    );

    let bad = app
        .get(
            &format!("{}/jira/issues?keys=not-a-key", integrations(&owner)),
            Some(&owner.cookie),
        )
        .await;
    assert_eq!(bad.status, StatusCode::UNPROCESSABLE_ENTITY);

    // A viewer sees statuses but cannot link.
    let viewer = app.register("Vera Viewer").await;
    app.add_member(&owner, &viewer, "viewer").await;
    assert_eq!(
        app.get(&statuses_path, Some(&viewer.cookie)).await.status,
        StatusCode::OK
    );
    assert_eq!(
        app.post(&link_path, json!({ "key": "PAY-7" }), Some(&viewer.cookie))
            .await
            .status,
        StatusCode::FORBIDDEN
    );
    let _ = case;
}

#[sqlx::test]
async fn the_picker_searches_with_escaped_jql(db: PgPool) {
    let app = TestApp::new(db);
    let owner = app.register("Olga Owner").await;
    let lib = app.library(&owner, "CHK").await;
    let server = atlassian::server().await;
    app.connect_atlassian(&owner, &server).await;
    app.configure_project(&owner, &lib).await;
    Mock::given(method("POST"))
        .and(path("/rest/api/3/search/jql"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "issues": [atlassian::issue_json(&server, "PAY-12", "Done", "done")],
            "isLast": true
        })))
        .mount(&server)
        .await;

    let search = app
        .get(
            &format!(
                "{}/jira/search?q=pay-12%20%22quoted%22&project_id={}",
                integrations(&owner),
                lib.project_id
            ),
            Some(&owner.cookie),
        )
        .await;
    assert_eq!(search.status, StatusCode::OK, "{}", search.body);
    assert_eq!(search.body[0]["key"], "PAY-12");
    assert_eq!(search.body[0]["category"], "done");
    assert_eq!(search.body[0]["summary"], "Summary of PAY-12");
    let sent = atlassian::bodies(&server, "POST", "/rest/api/3/search/jql").await;
    assert_eq!(
        sent[0]["jql"],
        r#"project = "PAY" AND (summary ~ "pay 12 quoted") ORDER BY updated DESC"#
    );
    assert_eq!(sent[0]["maxResults"], 20);

    let key = app
        .get(
            &format!("{}/jira/search?q=PAY-12", integrations(&owner)),
            Some(&owner.cookie),
        )
        .await;
    assert_eq!(key.status, StatusCode::OK);
    let sent = atlassian::bodies(&server, "POST", "/rest/api/3/search/jql").await;
    assert_eq!(
        sent[1]["jql"],
        r#"summary ~ "PAY 12" OR key = "PAY-12" ORDER BY updated DESC"#
    );
}

#[sqlx::test]
async fn a_case_is_pushed_to_jira_with_its_steps(db: PgPool) {
    let app = TestApp::new(db);
    let owner = app.register("Olga Owner").await;
    let lib = app.library(&owner, "CHK").await;
    app.create_case(&owner, &lib, three_step_case("Pay with Pix"))
        .await;
    let server = atlassian::server().await;
    app.connect_atlassian(&owner, &server).await;
    app.configure_project(&owner, &lib).await;
    atlassian::mount_create_issue(&server, "PAY-55").await;

    let push = lib.path("/cases/CHK-T1/jira-issue");
    let pushed = app.post(&push, json!({}), Some(&owner.cookie)).await;
    assert_eq!(pushed.status, StatusCode::CREATED, "{}", pushed.body);
    assert_eq!(pushed.body["issue"]["key"], "PAY-55");
    assert_eq!(pushed.body["case"]["version"], 2);
    assert_eq!(pushed.body["case"]["links"][0]["ref"], "PAY-55");

    let created = atlassian::bodies(&server, "POST", "/rest/api/3/issue").await;
    let fields = &created[0]["fields"];
    assert_eq!(fields["issuetype"]["id"], "10010");
    assert_eq!(fields["summary"], "[CHK-T1] Pay with Pix");
    assert_eq!(fields["labels"], json!(["qa-hub", "test-case"]));
    let description = fields["description"].to_string();
    for text in [
        "Steps",
        "Test data",
        "Add the product to the cart",
        "R$ 10.00",
        "The order is confirmed",
    ] {
        assert!(description.contains(text), "{text} missing");
    }
    assert!(description.contains("http://127.0.0.1:3100/tests/cases/CHK-T1"));

    let again = app.post(&push, json!({}), Some(&owner.cookie)).await;
    assert_eq!(again.status, StatusCode::CONFLICT);
    assert_eq!(again.error_code(), "jira_issue_exists");

    let tester = app.register("Tess Tester").await;
    app.add_member(&owner, &tester, "tester").await;
    let forced = app
        .post(&push, json!({ "force": true }), Some(&tester.cookie))
        .await;
    assert_eq!(forced.status, StatusCode::CREATED, "{}", forced.body);
    let viewer = app.register("Vera Viewer").await;
    app.add_member(&owner, &viewer, "viewer").await;
    assert_eq!(
        app.post(&push, json!({ "force": true }), Some(&viewer.cookie))
            .await
            .status,
        StatusCode::FORBIDDEN
    );
}

#[sqlx::test]
async fn strangers_and_other_workspaces_reach_nothing(db: PgPool) {
    let s = failed_execution(db).await;
    s.app.connect_atlassian(&s.owner, &s.server).await;
    s.app.configure_project(&s.owner, &s.lib).await;
    s.app
        .create_case(&s.owner, &s.lib, three_step_case("Refund"))
        .await;
    let calls_before = s.server.received_requests().await.unwrap().len();

    // Someone with their own workspace, connected to their own site.
    let stranger = s.app.register("Stan Stranger").await;
    let their_server = atlassian::server().await;
    s.app.connect_atlassian(&stranger, &their_server).await;
    let base = integrations(&s.owner);
    let cookie = Some(stranger.cookie.as_str());
    let responses = [
        s.app
            .post(
                &format!("{base}/atlassian"),
                json!({ "base_url": s.server.uri(), "email": EMAIL, "api_token": TOKEN }),
                cookie,
            )
            .await,
        s.app
            .patch(&format!("{base}/atlassian"), json!({}), cookie)
            .await,
        s.app
            .put(
                &format!("{base}/projects/{}", s.lib.project_id),
                json!({}),
                cookie,
            )
            .await,
        s.app
            .get(&format!("{base}/jira/search?q=pay"), cookie)
            .await,
        s.app
            .get(&format!("{base}/jira/issues?keys=PAY-1"), cookie)
            .await,
        s.app
            .get(&format!("{base}/atlassian/confluence/spaces"), cookie)
            .await,
        // A bad body still answers 404: authorization comes first.
        s.app
            .post(&s.bug_path(), json!({ "labels": ["has space"] }), cookie)
            .await,
        s.app
            .post(
                &s.lib.path("/cases/CHK-T2/jira-links"),
                json!({ "key": "not a key" }),
                cookie,
            )
            .await,
        s.app
            .post(&s.lib.path("/cases/CHK-T2/jira-issue"), json!({}), cookie)
            .await,
    ];
    for response in responses {
        assert_eq!(response.status, StatusCode::NOT_FOUND, "{}", response.body);
    }

    // The owner's project and execution, addressed through the stranger's
    // own workspace, are not found either.
    let theirs = |rest: &str| {
        format!(
            "/v1/workspaces/{}/projects/{}{rest}",
            stranger.workspace_id, s.lib.project_id
        )
    };
    for response in [
        s.app
            .post(
                &theirs(&format!("/executions/{}/jira-bug", s.execution)),
                json!({}),
                cookie,
            )
            .await,
        s.app
            .post(&theirs("/cases/CHK-T2/jira-issue"), json!({}), cookie)
            .await,
        s.app
            .put(
                &format!("{}/projects/{}", integrations(&stranger), s.lib.project_id),
                json!({ "jira_project_key": "PAY" }),
                cookie,
            )
            .await,
        s.app
            .get(
                &format!(
                    "{}/jira/search?q=pay&project_id={}",
                    integrations(&stranger),
                    s.lib.project_id
                ),
                cookie,
            )
            .await,
    ] {
        assert_eq!(response.status, StatusCode::NOT_FOUND, "{}", response.body);
    }

    // Nothing reached the owner's Jira, and the stranger's site saw no writes.
    assert_eq!(
        s.server.received_requests().await.unwrap().len(),
        calls_before
    );
    assert_eq!(
        atlassian::count(&their_server, "POST", "/rest/api/3/issue").await,
        0
    );
}
