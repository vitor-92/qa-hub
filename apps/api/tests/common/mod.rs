//! Test harness: builds the production router against a throwaway database
//! and drives it in-process, without opening a socket.

#![allow(
    dead_code,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::missing_panics_doc
)]

use std::time::Duration;

use axum::{
    Router,
    body::Body,
    http::{Method, Request, StatusCode, header},
};
use http_body_util::BodyExt;
use qa_hub_api::{
    config::{Config, LogFormat},
    http,
    state::AppState,
};
use serde_json::{Value, json};
use sqlx::PgPool;
use tower::ServiceExt;

pub const PASSWORD: &str = "a long test passphrase";

pub struct TestApp {
    router: Router,
    pub db: PgPool,
}

pub struct TestResponse {
    pub status: StatusCode,
    pub body: Value,
    /// Raw `Set-Cookie` header, when the response set one.
    pub set_cookie: Option<String>,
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

impl TestApp {
    pub fn new(db: PgPool) -> Self {
        let config = Config {
            database_url: String::new(),
            bind_addr: ([127, 0, 0, 1], 0).into(),
            session_ttl: Duration::from_secs(3600),
            cors_origins: vec!["http://localhost:3100".into()],
            cookie_secure: false,
            log_format: LogFormat::Pretty,
        };
        Self {
            router: http::router(AppState::new(db.clone(), config)),
            db,
        }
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

    pub async fn delete(&self, path: &str, cookie: Option<&str>) -> TestResponse {
        self.send(Method::DELETE, path, None, cookie).await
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

        let response = self.router.clone().oneshot(request).await.unwrap();

        let status = response.status();
        let set_cookie = response
            .headers()
            .get(header::SET_COOKIE)
            .map(|value| value.to_str().unwrap().to_owned());
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        let body = serde_json::from_slice(&bytes).unwrap_or(Value::Null);

        TestResponse {
            status,
            body,
            set_cookie,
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
