//! A wiremock stand-in for an Atlassian Cloud site, and helpers that connect
//! a workspace to it. The app under test runs with the test-only
//! `allow_insecure_base_url`, so it accepts the mock's `http://127.0.0.1` URL.

use axum::http::StatusCode;
use serde_json::{Value, json};
use wiremock::{
    Mock, MockServer, ResponseTemplate,
    matchers::{method, path, path_regex},
};

use super::{Library, TestApp, TestUser};

pub const EMAIL: &str = "qa-bot@example.com";
/// What a real token looks like; tests check it never comes back.
pub const TOKEN: &str = "ATATT3xFfGF0-test-only-token-9f3a";

pub async fn server() -> MockServer {
    let server = MockServer::start().await;
    mount_myself(&server, 200).await;
    server
}

pub async fn mount_myself(server: &MockServer, status: u16) {
    let response = if status == 200 {
        ResponseTemplate::new(200).set_body_json(json!({
            "accountId": "5b10ac8d82e05b22cc7d4ef5",
            "displayName": "QA Bot",
            "emailAddress": EMAIL,
            "active": true
        }))
    } else {
        ResponseTemplate::new(status).set_body_json(json!({ "errorMessages": ["Unauthorized"] }))
    };
    Mock::given(method("GET"))
        .and(path("/rest/api/3/myself"))
        .respond_with(response)
        .mount(server)
        .await;
}

pub async fn mount_catalog(server: &MockServer) {
    Mock::given(method("GET"))
        .and(path("/rest/api/3/project/search"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "values": [
                { "id": "10000", "key": "PAY", "name": "Payments" },
                { "id": "10001", "key": "WEB", "name": "Storefront" }
            ],
            "isLast": true
        })))
        .mount(server)
        .await;
    Mock::given(method("GET"))
        .and(path("/rest/api/3/issue/createmeta/PAY/issuetypes"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "issueTypes": [
                { "id": "10004", "name": "Bug", "subtask": false },
                { "id": "10010", "name": "Test", "subtask": false },
                { "id": "10005", "name": "Sub-task", "subtask": true }
            ],
            "startAt": 0,
            "total": 3
        })))
        .mount(server)
        .await;
    Mock::given(method("GET"))
        .and(path("/wiki/api/v2/spaces"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "results": [{ "id": "98304", "key": "QA", "name": "Quality" }],
            "_links": {}
        })))
        .mount(server)
        .await;
}

/// `POST /issue` answers `key`; attachments and remote links succeed.
pub async fn mount_create_issue(server: &MockServer, key: &str) {
    Mock::given(method("POST"))
        .and(path("/rest/api/3/issue"))
        .respond_with(
            ResponseTemplate::new(201).set_body_json(json!({ "id": "10100", "key": key })),
        )
        .mount(server)
        .await;
    Mock::given(method("POST"))
        .and(path_regex(r"^/rest/api/3/issue/[A-Z]+-\d+/attachments$"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!([
            { "id": "20001", "filename": "evidence.png", "size": 67, "mimeType": "image/png" }
        ])))
        .mount(server)
        .await;
    Mock::given(method("POST"))
        .and(path_regex(r"^/rest/api/3/issue/[A-Z]+-\d+/remotelink$"))
        .respond_with(ResponseTemplate::new(201).set_body_json(json!({ "id": 1 })))
        .mount(server)
        .await;
}

pub fn issue_json(server: &MockServer, key: &str, status: &str, category: &str) -> Value {
    json!({
        "id": "10200",
        "key": key,
        "self": format!("{}/rest/api/3/issue/10200", server.uri()),
        "fields": {
            "summary": format!("Summary of {key}"),
            "status": { "name": status, "statusCategory": { "key": category } },
            "issuetype": { "name": "Bug" },
            "priority": { "name": "High" },
            "assignee": { "displayName": "Ana Souza" }
        }
    })
}

/// A page as Confluence v2 returns it.
pub fn page_json(server: &MockServer, id: &str, title: &str, version: u32) -> Value {
    json!({
        "id": id,
        "title": title,
        "spaceId": "98304",
        "status": "current",
        "version": { "number": version },
        "body": { "storage": { "value": "<p>old</p>", "representation": "storage" } },
        "_links": { "webui": format!("/spaces/QA/pages/{id}"), "base": format!("{}/wiki", server.uri()) }
    })
}

/// The JSON bodies the mock received for `verb path`, oldest first.
pub async fn bodies(server: &MockServer, verb: &str, route: &str) -> Vec<Value> {
    server
        .received_requests()
        .await
        .unwrap_or_default()
        .into_iter()
        .filter(|r| r.method.as_str() == verb && r.url.path() == route)
        .map(|r| serde_json::from_slice(&r.body).unwrap_or(Value::Null))
        .collect()
}

/// How many requests the mock received for `verb` on paths matching `route`.
pub async fn count(server: &MockServer, verb: &str, route: &str) -> usize {
    server
        .received_requests()
        .await
        .unwrap_or_default()
        .iter()
        .filter(|r| r.method.as_str() == verb && r.url.path() == route)
        .count()
}

impl TestApp {
    /// Connects `owner`'s personal workspace to the mock.
    pub async fn connect_atlassian(&self, owner: &TestUser, server: &MockServer) -> Value {
        let response = self
            .post(
                &format!(
                    "/v1/workspaces/{}/integrations/atlassian",
                    owner.workspace_id
                ),
                json!({ "base_url": server.uri(), "email": EMAIL, "api_token": TOKEN }),
                Some(&owner.cookie),
            )
            .await;
        assert_eq!(response.status, StatusCode::CREATED, "{}", response.body);
        response.body
    }

    /// Points the library's project at Jira project PAY (Bug and Test
    /// types) and Confluence space 98304 under page 777.
    pub async fn configure_project(&self, owner: &TestUser, library: &Library) -> Value {
        let response = self
            .put(
                &format!(
                    "/v1/workspaces/{}/integrations/projects/{}",
                    library.workspace_id, library.project_id
                ),
                json!({
                    "jira_project_key": "pay",
                    "jira_bug_issue_type": { "id": "10004", "name": "Bug" },
                    "jira_test_issue_type": { "id": "10010", "name": "Test" },
                    "confluence_space": { "id": "98304", "key": "QA" },
                    "confluence_parent_page_id": "777"
                }),
                Some(&owner.cookie),
            )
            .await;
        assert_eq!(response.status, StatusCode::OK, "{}", response.body);
        response.body
    }
}
