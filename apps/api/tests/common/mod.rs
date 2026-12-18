//! Test harness: builds the production router against a throwaway database
//! and drives it in-process, without opening a socket.

#![allow(
    dead_code,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::missing_panics_doc
)]

pub mod atlassian;
pub mod mock_agents;

use std::time::Duration;

use axum::{
    Router,
    body::Body,
    http::{HeaderMap, Method, Request, StatusCode, header},
};
use http_body_util::BodyExt;
use qa_hub_api::{
    config::{
        AgentsConfig, Config, EVIDENCE_MAX_BYTES_DEFAULT, IntegrationsConfig, LogFormat,
        StorageConfig,
    },
    http,
    state::AppState,
    storage::MemoryStorage,
};
use serde_json::{Value, json};
use sqlx::PgPool;
use tower::ServiceExt;

pub const PASSWORD: &str = "a long test passphrase";

pub struct TestApp {
    router: Router,
    pub db: PgPool,
    /// The evidence store behind the app, to check what uploads left behind.
    pub storage: std::sync::Arc<MemoryStorage>,
    /// The app's state, to reach the agent run hub.
    pub state: AppState,
}

pub struct TestResponse {
    pub status: StatusCode,
    /// The body parsed as JSON, or `Null` when it is not JSON.
    pub body: Value,
    /// The raw body.
    pub text: String,
    pub content_type: Option<String>,
    pub content_disposition: Option<String>,
    /// Raw `Set-Cookie` header, when the response set one.
    pub set_cookie: Option<String>,
    pub headers: HeaderMap,
}

impl TestResponse {
    /// The `name=value` pair to send back in a `Cookie` header.
    pub fn session_cookie(&self) -> String {
        let raw = self.set_cookie.as_deref().expect("response set no cookie");
        raw.split(';').next().unwrap().to_owned()
    }

    pub fn error_code(&self) -> &str {
        self.body["error"]["code"].as_str().unwrap_or_default()
    }
}

/// A signed-in user created through the public API.
pub struct TestUser {
    pub id: String,
    pub email: String,
    pub cookie: String,
    /// The personal workspace created at registration.
    pub workspace_id: String,
}

/// The configuration [`TestApp::new`] uses: memory storage, default caps.
pub fn config() -> Config {
    Config {
        database_url: String::new(),
        bind_addr: ([127, 0, 0, 1], 0).into(),
        session_ttl: Duration::from_secs(3600),
        cors_origins: vec!["http://localhost:3100".into()],
        cookie_secure: false,
        log_format: LogFormat::Pretty,
        storage: StorageConfig::Memory,
        evidence_max_bytes: EVIDENCE_MAX_BYTES_DEFAULT,
        integrations: IntegrationsConfig {
            keyring: Some(qa_hub_api::integrations::crypto::Keyring::single(
                1,
                &TEST_ENCRYPTION_KEY,
            )),
            // Integration tests talk to a wiremock server on 127.0.0.1.
            allow_insecure_base_url: true,
            public_web_url: "http://127.0.0.1:3100".into(),
            attachment_max_bytes: 1024 * 1024,
        },
        agents: AgentsConfig::disabled(),
    }
}

/// The integrations key of [`config`]; a fixed test value, never a real one.
pub const TEST_ENCRYPTION_KEY: [u8; 32] = [42; 32];

impl TestApp {
    pub fn new(db: PgPool) -> Self {
        Self::with_config(db, config())
    }

    /// An app that reaches the agents service described by `agents`.
    pub fn with_agents(db: PgPool, agents: AgentsConfig) -> Self {
        Self::with_config(db, Config { agents, ..config() })
    }

    /// An app with a changed configuration, such as a smaller upload cap.
    pub fn with_config(db: PgPool, config: Config) -> Self {
        let storage = std::sync::Arc::new(MemoryStorage::default());
        let state = AppState::new(db.clone(), config, storage.clone());
        Self {
            router: http::router(state.clone()),
            db,
            storage,
            state,
        }
    }

    /// A GET with extra headers, such as `Last-Event-ID`.
    pub async fn get_with_headers(
        &self,
        path: &str,
        headers: &[(&str, &str)],
        cookie: Option<&str>,
    ) -> TestResponse {
        let mut request = Request::builder().method(Method::GET).uri(path);
        if let Some(cookie) = cookie {
            request = request.header(header::COOKIE, cookie);
        }
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        self.dispatch(request.body(Body::empty()).unwrap()).await
    }

    pub async fn get(&self, path: &str, cookie: Option<&str>) -> TestResponse {
        self.send(Method::GET, path, None, cookie).await
    }

    pub async fn post(&self, path: &str, body: Value, cookie: Option<&str>) -> TestResponse {
        self.send(Method::POST, path, Some(body), cookie).await
    }

    pub async fn patch(&self, path: &str, body: Value, cookie: Option<&str>) -> TestResponse {
        self.send(Method::PATCH, path, Some(body), cookie).await
    }

    pub async fn put(&self, path: &str, body: Value, cookie: Option<&str>) -> TestResponse {
        self.send(Method::PUT, path, Some(body), cookie).await
    }

    /// Posts a multipart form with one `file` field and an optional `step`.
    pub async fn upload(
        &self,
        path: &str,
        filename: &str,
        bytes: &[u8],
        step: Option<i32>,
        cookie: Option<&str>,
    ) -> TestResponse {
        const BOUNDARY: &str = "qa-hub-test-boundary-7f3a";
        let mut body = Vec::new();
        if let Some(step) = step {
            body.extend_from_slice(
                format!(
                    "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"step\"\r\n\r\n{step}\r\n"
                )
                .as_bytes(),
            );
        }
        body.extend_from_slice(
            format!(
                "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{filename}\"\r\n\
                 Content-Type: application/octet-stream\r\n\r\n"
            )
            .as_bytes(),
        );
        body.extend_from_slice(bytes);
        body.extend_from_slice(format!("\r\n--{BOUNDARY}--\r\n").as_bytes());
        self.post_raw(
            path,
            &format!("multipart/form-data; boundary={BOUNDARY}"),
            body,
            cookie,
        )
        .await
    }

    pub async fn delete(&self, path: &str, cookie: Option<&str>) -> TestResponse {
        self.send(Method::DELETE, path, None, cookie).await
    }

    /// Sends `body` as is, with the given content type.
    pub async fn post_raw(
        &self,
        path: &str,
        content_type: &str,
        body: impl Into<Vec<u8>>,
        cookie: Option<&str>,
    ) -> TestResponse {
        let mut request = Request::builder()
            .method(Method::POST)
            .uri(path)
            .header(header::CONTENT_TYPE, content_type);
        if let Some(cookie) = cookie {
            request = request.header(header::COOKIE, cookie);
        }
        self.dispatch(request.body(Body::from(body.into())).unwrap())
            .await
    }

    async fn send(
        &self,
        method: Method,
        path: &str,
        body: Option<Value>,
        cookie: Option<&str>,
    ) -> TestResponse {
        let mut request = Request::builder().method(method).uri(path);
        if let Some(cookie) = cookie {
            request = request.header(header::COOKIE, cookie);
        }
        let request = match body {
            Some(json) => request
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(json.to_string())),
            None => request.body(Body::empty()),
        }
        .unwrap();
        self.dispatch(request).await
    }

    async fn dispatch(&self, request: Request<Body>) -> TestResponse {
        let response = self.router.clone().oneshot(request).await.unwrap();

        let status = response.status();
        let header_value = |name| {
            response
                .headers()
                .get(name)
                .map(|value: &axum::http::HeaderValue| value.to_str().unwrap().to_owned())
        };
        let set_cookie = header_value(header::SET_COOKIE);
        let content_type = header_value(header::CONTENT_TYPE);
        let content_disposition = header_value(header::CONTENT_DISPOSITION);
        let headers = response.headers().clone();
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        let body = serde_json::from_slice(&bytes).unwrap_or(Value::Null);

        TestResponse {
            status,
            body,
            text: String::from_utf8_lossy(&bytes).into_owned(),
            content_type,
            content_disposition,
            set_cookie,
            headers,
        }
    }

    /// Registers a user and returns their session and personal workspace.
    pub async fn register(&self, name: &str) -> TestUser {
        let email = format!("{}@example.com", name.to_lowercase().replace(' ', "."));
        let response = self
            .post(
                "/v1/auth/register",
                json!({ "email": email, "name": name, "password": PASSWORD }),
                None,
            )
            .await;
        assert_eq!(response.status, StatusCode::CREATED, "{}", response.body);
        let cookie = response.session_cookie();

        let me = self.get("/v1/me", Some(&cookie)).await;
        TestUser {
            id: response.body["user"]["id"].as_str().unwrap().to_owned(),
            email,
            cookie,
            workspace_id: me.body["memberships"][0]["workspace"]["id"]
                .as_str()
                .unwrap()
                .to_owned(),
        }
    }

    /// Creates a project in `owner`'s personal workspace and returns its id.
    pub async fn create_project(&self, owner: &TestUser, key: &str, name: &str) -> String {
        let response = self
            .post(
                &format!("/v1/workspaces/{}/projects", owner.workspace_id),
                json!({ "key": key, "name": name }),
                Some(&owner.cookie),
            )
            .await;
        assert_eq!(response.status, StatusCode::CREATED, "{}", response.body);
        response.body["id"].as_str().unwrap().to_owned()
    }

    /// Audit actions recorded so far, oldest first.
    pub async fn audit_actions(&self) -> Vec<String> {
        sqlx::query_scalar("select action from audit_log order by created_at, id")
            .fetch_all(&self.db)
            .await
            .unwrap()
    }

    /// Adds `member` to `owner`'s personal workspace with the given role.
    pub async fn add_member(&self, owner: &TestUser, member: &TestUser, role: &str) {
        let response = self
            .post(
                &format!("/v1/workspaces/{}/members", owner.workspace_id),
                json!({ "email": member.email, "role": role }),
                Some(&owner.cookie),
            )
            .await;
        assert_eq!(response.status, StatusCode::NO_CONTENT, "{}", response.body);
    }
}

/// A project with a test case library, owned by `owner`.
pub struct Library {
    pub workspace_id: String,
    pub project_id: String,
}

impl Library {
    /// `/v1/workspaces/{w}/projects/{p}` followed by `rest`.
    pub fn path(&self, rest: &str) -> String {
        format!(
            "/v1/workspaces/{}/projects/{}{rest}",
            self.workspace_id, self.project_id
        )
    }
}

impl TestApp {
    /// Creates a project in `owner`'s personal workspace for test case tests.
    pub async fn library(&self, owner: &TestUser, key: &str) -> Library {
        let project_id = self
            .create_project(owner, key, &format!("Project {key}"))
            .await;
        Library {
            workspace_id: owner.workspace_id.clone(),
            project_id,
        }
    }

    pub async fn create_folder(
        &self,
        owner: &TestUser,
        library: &Library,
        name: &str,
        parent_id: Option<&str>,
    ) -> String {
        let response = self
            .post(
                &library.path("/folders"),
                json!({ "name": name, "parent_id": parent_id }),
                Some(&owner.cookie),
            )
            .await;
        assert_eq!(response.status, StatusCode::CREATED, "{}", response.body);
        response.body["id"].as_str().unwrap().to_owned()
    }

    /// Creates a test case from `body` and returns it.
    pub async fn create_case(&self, owner: &TestUser, library: &Library, body: Value) -> Value {
        let response = self
            .post(&library.path("/cases"), body, Some(&owner.cookie))
            .await;
        assert_eq!(response.status, StatusCode::CREATED, "{}", response.body);
        response.body
    }
}

/// A case with three steps, for execution tests.
pub fn three_step_case(title: &str) -> Value {
    json!({
        "title": title,
        "priority": "high",
        "status": "ready",
        "preconditions": "A product in stock",
        "steps": [
            { "action": "Add the product to the cart", "expected_result": "The cart shows 1 item" },
            { "action": "Pay with Pix", "test_data": "R$ 10.00", "expected_result": "A QR code is shown" },
            { "action": "Confirm the payment", "expected_result": "The order is confirmed" }
        ]
    })
}

impl TestApp {
    /// Creates a cycle and returns its key.
    pub async fn create_cycle(&self, user: &TestUser, library: &Library, name: &str) -> String {
        let response = self
            .post(
                &library.path("/cycles"),
                json!({ "name": name, "environment": "staging", "build": "2.4.0" }),
                Some(&user.cookie),
            )
            .await;
        assert_eq!(response.status, StatusCode::CREATED, "{}", response.body);
        response.body["key"].as_str().unwrap().to_owned()
    }

    /// Adds the cases to the cycle and returns the cycle's execution ids in
    /// order.
    pub async fn add_to_cycle(
        &self,
        user: &TestUser,
        library: &Library,
        cycle: &str,
        case_ids: &[&str],
    ) -> Vec<String> {
        let response = self
            .post(
                &library.path(&format!("/cycles/{cycle}/executions")),
                json!({ "case_ids": case_ids }),
                Some(&user.cookie),
            )
            .await;
        assert_eq!(response.status, StatusCode::OK, "{}", response.body);
        self.execution_ids(user, library, cycle).await
    }

    pub async fn execution_ids(
        &self,
        user: &TestUser,
        library: &Library,
        cycle: &str,
    ) -> Vec<String> {
        let list = self
            .get(
                &library.path(&format!("/cycles/{cycle}/executions")),
                Some(&user.cookie),
            )
            .await;
        assert_eq!(list.status, StatusCode::OK, "{}", list.body);
        list.body
            .as_array()
            .unwrap()
            .iter()
            .map(|e| e["id"].as_str().unwrap().to_owned())
            .collect()
    }

    /// Records a step result and returns the execution.
    pub async fn record_step(
        &self,
        user: &TestUser,
        library: &Library,
        execution: &str,
        position: i32,
        status: &str,
    ) -> TestResponse {
        self.put(
            &library.path(&format!("/executions/{execution}/steps/{position}")),
            json!({ "status": status, "actual_result": "" }),
            Some(&user.cookie),
        )
        .await
    }

    /// Sets the overall result of the current attempt.
    pub async fn record_result(
        &self,
        user: &TestUser,
        library: &Library,
        execution: &str,
        status: &str,
    ) -> TestResponse {
        self.patch(
            &library.path(&format!("/executions/{execution}/result")),
            json!({ "status": status }),
            Some(&user.cookie),
        )
        .await
    }

    /// Starts another attempt.
    pub async fn rerun(&self, user: &TestUser, library: &Library, execution: &str) -> TestResponse {
        self.post(
            &library.path(&format!("/executions/{execution}/runs")),
            json!({}),
            Some(&user.cookie),
        )
        .await
    }
}

/// The smallest valid PNG: one transparent pixel.
pub const PNG: &[u8] = &[
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F, 0x15, 0xC4,
    0x89, 0x00, 0x00, 0x00, 0x0A, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0x00, 0x01, 0x00, 0x00,
    0x05, 0x00, 0x01, 0x0D, 0x0A, 0x2D, 0xB4, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE,
    0x42, 0x60, 0x82,
];
