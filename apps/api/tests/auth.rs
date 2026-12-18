//! Account and session behavior, exercised through the HTTP API.

#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use axum::http::StatusCode;
use common::{PASSWORD, TestApp};
use serde_json::json;
use sqlx::PgPool;

#[sqlx::test]
async fn register_signs_the_user_in_and_creates_a_personal_workspace(db: PgPool) {
    let app = TestApp::new(db);

    let user = app.register("Ana Souza").await;
    let me = app.get("/v1/me", Some(&user.cookie)).await;

    assert_eq!(me.status, StatusCode::OK);
    assert_eq!(me.body["user"]["email"], "ana.souza@example.com");
    assert_eq!(me.body["user"]["name"], "Ana Souza");
    assert_eq!(me.body["memberships"].as_array().unwrap().len(), 1);
    assert_eq!(me.body["memberships"][0]["role"], "owner");
    assert_eq!(
        me.body["memberships"][0]["workspace"]["name"],
        "Ana Souza's workspace"
    );
}

#[sqlx::test]
async fn register_never_returns_or_stores_the_password(db: PgPool) {
    let app = TestApp::new(db);

    let response = app
        .post(
            "/v1/auth/register",
            json!({ "email": "ana@example.com", "name": "Ana", "password": PASSWORD }),
            None,
        )
        .await;

    assert!(!response.body.to_string().contains(PASSWORD));
    assert!(response.body["user"].get("password_hash").is_none());

    let stored: String = sqlx::query_scalar("select password_hash from users")
        .fetch_one(&app.db)
        .await
        .unwrap();
    assert!(stored.starts_with("$argon2id$"));
    assert!(!stored.contains(PASSWORD));
}

#[sqlx::test]
async fn register_rejects_an_email_that_differs_only_by_case(db: PgPool) {
    let app = TestApp::new(db);
    app.register("Ana Souza").await;

    let response = app
        .post(
            "/v1/auth/register",
            json!({ "email": "Ana.Souza@Example.com", "name": "Other Ana", "password": PASSWORD }),
            None,
        )
        .await;

    assert_eq!(response.status, StatusCode::CONFLICT);
    assert_eq!(response.error_code(), "conflict");
}

#[sqlx::test]
async fn register_reports_every_invalid_field(db: PgPool) {
    let app = TestApp::new(db);

    let response = app
        .post(
            "/v1/auth/register",
            json!({ "email": "not-an-email", "name": "", "password": "short" }),
            None,
        )
        .await;

    assert_eq!(response.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(response.error_code(), "validation_failed");
    let fields: Vec<&str> = response.body["error"]["fields"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["field"].as_str().unwrap())
        .collect();
    assert_eq!(fields, ["email", "name", "password"]);
}

#[sqlx::test]
async fn malformed_json_is_a_bad_request(db: PgPool) {
    let app = TestApp::new(db);

    let response = app
        .post(
            "/v1/auth/login",
            json!({ "email": "ana@example.com" }),
            None,
        )
        .await;

    assert_eq!(response.status, StatusCode::BAD_REQUEST);
    assert_eq!(response.error_code(), "bad_request");
}

#[sqlx::test]
async fn login_succeeds_with_the_right_password(db: PgPool) {
    let app = TestApp::new(db);
    let user = app.register("Ana Souza").await;

    let response = app
        .post(
            "/v1/auth/login",
            json!({ "email": " ANA.SOUZA@example.com ", "password": PASSWORD }),
            None,
        )
        .await;

    assert_eq!(response.status, StatusCode::OK, "{}", response.body);
    assert_eq!(response.body["user"]["id"], user.id);
    let me = app.get("/v1/me", Some(&response.session_cookie())).await;
    assert_eq!(me.status, StatusCode::OK);
}

/// A wrong password and an unknown email must be indistinguishable, otherwise
/// the login form can be used to find out who has an account.
#[sqlx::test]
async fn login_failures_do_not_reveal_whether_the_account_exists(db: PgPool) {
    let app = TestApp::new(db);
    app.register("Ana Souza").await;

    let wrong_password = app
        .post(
            "/v1/auth/login",
            json!({ "email": "ana.souza@example.com", "password": "not the password" }),
            None,
        )
        .await;
    let unknown_email = app
        .post(
            "/v1/auth/login",
            json!({ "email": "nobody@example.com", "password": PASSWORD }),
            None,
        )
        .await;

    assert_eq!(wrong_password.status, StatusCode::UNAUTHORIZED);
    assert_eq!(unknown_email.status, StatusCode::UNAUTHORIZED);
    assert_eq!(wrong_password.body, unknown_email.body);
    assert!(wrong_password.set_cookie.is_none());
}

#[sqlx::test]
async fn session_cookie_is_http_only_and_same_site_lax(db: PgPool) {
    let app = TestApp::new(db);

    let response = app
        .post(
            "/v1/auth/register",
            json!({ "email": "ana@example.com", "name": "Ana", "password": PASSWORD }),
            None,
        )
        .await;

    let cookie = response.set_cookie.unwrap();
    assert!(cookie.starts_with("qa_session="));
    assert!(cookie.contains("HttpOnly"));
    assert!(cookie.contains("SameSite=Lax"));
    assert!(cookie.contains("Path=/"));
}

#[sqlx::test]
async fn only_a_hash_of_the_session_token_is_stored(db: PgPool) {
    let app = TestApp::new(db);
    let user = app.register("Ana Souza").await;
    let token = user.cookie.trim_start_matches("qa_session=");

    let stored: Vec<u8> = sqlx::query_scalar("select token_hash from sessions")
        .fetch_one(&app.db)
        .await
        .unwrap();

    assert_eq!(stored.len(), 32, "expected a SHA-256 digest");
    assert_ne!(stored, token.as_bytes());
    assert_ne!(hex::encode(&stored), token);
}

#[sqlx::test]
async fn requests_without_a_valid_session_are_unauthorized(db: PgPool) {
    let app = TestApp::new(db);

    let no_cookie = app.get("/v1/me", None).await;
    let forged = app.get("/v1/me", Some("qa_session=deadbeef")).await;

    assert_eq!(no_cookie.status, StatusCode::UNAUTHORIZED);
    assert_eq!(forged.status, StatusCode::UNAUTHORIZED);
    assert_eq!(forged.error_code(), "unauthorized");
}

#[sqlx::test]
async fn an_expired_session_is_rejected(db: PgPool) {
    let app = TestApp::new(db);
    let user = app.register("Ana Souza").await;

    sqlx::query("update sessions set expires_at = now() - interval '1 second'")
        .execute(&app.db)
        .await
        .unwrap();

    let me = app.get("/v1/me", Some(&user.cookie)).await;
    assert_eq!(me.status, StatusCode::UNAUTHORIZED);
}

#[sqlx::test]
async fn logout_revokes_the_session_on_the_server(db: PgPool) {
    let app = TestApp::new(db);
    let user = app.register("Ana Souza").await;

    let logout = app
        .post("/v1/auth/logout", json!({}), Some(&user.cookie))
        .await;
    assert_eq!(logout.status, StatusCode::NO_CONTENT);

    // Replaying the old cookie must fail: clearing it in the browser is not
    // what ends the session.
    let me = app.get("/v1/me", Some(&user.cookie)).await;
    assert_eq!(me.status, StatusCode::UNAUTHORIZED);
}
