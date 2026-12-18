//! Behaviour shared by every call: retries, timeouts, error mapping and
//! credential hygiene.

#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use std::time::{Duration, Instant};

use common::{TOKEN, api, client_with, fast_options, setup};
use qa_hub_atlassian::{AtlassianClient, AtlassianSite, ClientOptions, Error};
use serde_json::json;
use wiremock::{MockServer, ResponseTemplate};

fn me() -> serde_json::Value {
    json!({ "accountId": "5b10a", "displayName": "Quinn Tester", "active": true })
}

#[tokio::test]
async fn retries_a_429_once_after_retry_after() {
    let (server, client) = setup().await;
    api("GET", "/rest/api/3/myself")
        .respond_with(ResponseTemplate::new(429).insert_header("Retry-After", "1"))
        .up_to_n_times(1)
        .expect(1)
        .mount(&server)
        .await;
    api("GET", "/rest/api/3/myself")
        .respond_with(ResponseTemplate::new(200).set_body_json(me()))
        .expect(1)
        .mount(&server)
        .await;

    let started = Instant::now();
    let user = client.jira().myself().await.unwrap();
    assert_eq!(user.display_name, "Quinn Tester");
    assert!(
        started.elapsed() >= Duration::from_millis(950),
        "waited only {:?}",
        started.elapsed()
    );
}

#[tokio::test]
async fn a_second_429_is_returned_as_rate_limited() {
    let (server, client) = setup().await;
    api("GET", "/rest/api/3/myself")
        .respond_with(ResponseTemplate::new(429).insert_header("Retry-After", "0"))
        .expect(2)
        .mount(&server)
        .await;

    let error = client.jira().myself().await.unwrap_err();
    match error {
        Error::RateLimited { retry_after } => assert_eq!(retry_after, Some(Duration::ZERO)),
        other => panic!("expected RateLimited, got {other:?}"),
    }
}

#[tokio::test]
async fn a_retry_after_above_the_cap_fails_fast() {
    let (server, client) = setup().await;
    api("GET", "/rest/api/3/myself")
        .respond_with(ResponseTemplate::new(429).insert_header("Retry-After", "120"))
        .expect(1)
        .mount(&server)
        .await;

    let started = Instant::now();
    let error = client.jira().myself().await.unwrap_err();
    assert!(started.elapsed() < Duration::from_secs(2));
    assert!(matches!(
        error,
        Error::RateLimited { retry_after: Some(d) } if d == Duration::from_secs(120)
    ));
}

#[tokio::test]
async fn retries_a_503_with_the_default_delay() {
    let (server, client) = setup().await;
    api("GET", "/rest/api/3/myself")
        .respond_with(ResponseTemplate::new(503))
        .up_to_n_times(1)
        .expect(1)
        .mount(&server)
        .await;
    api("GET", "/rest/api/3/myself")
        .respond_with(ResponseTemplate::new(200).set_body_json(me()))
        .expect(1)
        .mount(&server)
        .await;

    assert!(client.jira().myself().await.is_ok());
}

#[tokio::test]
async fn retry_can_be_disabled() {
    let server = MockServer::start().await;
    let client = client_with(
        &server,
        ClientOptions {
            retry: false,
            ..fast_options()
        },
    );
    api("GET", "/rest/api/3/myself")
        .respond_with(ResponseTemplate::new(503).set_body_string("maintenance"))
        .expect(1)
        .mount(&server)
        .await;

    let error = client.jira().myself().await.unwrap_err();
    assert!(
        matches!(error, Error::Http { status: Some(503), ref message } if message == "maintenance"),
        "{error:?}"
    );
}

#[tokio::test]
async fn a_post_is_retried_with_the_same_body() {
    let (server, client) = setup().await;
    api("POST", "/rest/api/3/issue/QA-1/comment")
        .respond_with(ResponseTemplate::new(429).insert_header("Retry-After", "0"))
        .up_to_n_times(1)
        .mount(&server)
        .await;
    api("POST", "/rest/api/3/issue/QA-1/comment")
        .respond_with(ResponseTemplate::new(201).set_body_json(json!({ "id": "1" })))
        .mount(&server)
        .await;

    let body = qa_hub_atlassian::markdown_to_adf("hello");
    client.jira().add_comment("QA-1", &body).await.unwrap();
    let requests = server.received_requests().await.unwrap();
    assert_eq!(requests.len(), 2);
    assert_eq!(requests[0].body, requests[1].body);
    assert!(!requests[1].body.is_empty());
}

#[tokio::test]
async fn multipart_uploads_are_rebuilt_for_the_retry() {
    let (server, client) = setup().await;
    api("POST", "/rest/api/3/issue/QA-1/attachments")
        .respond_with(ResponseTemplate::new(429).insert_header("Retry-After", "0"))
        .up_to_n_times(1)
        .mount(&server)
        .await;
    api("POST", "/rest/api/3/issue/QA-1/attachments")
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(json!([{ "id": "9", "filename": "log.txt", "size": 5 }])),
        )
        .mount(&server)
        .await;

    let attachment = client
        .jira()
        .add_attachment("QA-1", "log.txt", b"hello".to_vec(), "text/plain")
        .await
        .unwrap();
    assert_eq!(attachment.filename, "log.txt");
    let requests = server.received_requests().await.unwrap();
    assert_eq!(requests.len(), 2);
    assert!(String::from_utf8_lossy(&requests[1].body).contains("hello"));
}

#[tokio::test]
async fn slow_responses_time_out() {
    let server = MockServer::start().await;
    let client = client_with(
        &server,
        ClientOptions {
            timeout: Duration::from_millis(200),
            ..fast_options()
        },
    );
    api("GET", "/rest/api/3/myself")
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(me())
                .set_delay(Duration::from_secs(2)),
        )
        .mount(&server)
        .await;

    assert!(matches!(
        client.jira().myself().await.unwrap_err(),
        Error::Timeout
    ));
}

#[tokio::test]
async fn unexpected_shapes_are_decode_errors() {
    let (server, client) = setup().await;
    api("GET", "/rest/api/3/myself")
        .respond_with(ResponseTemplate::new(200).set_body_string("<html>login</html>"))
        .mount(&server)
        .await;

    assert!(matches!(
        client.jira().myself().await.unwrap_err(),
        Error::Decode(_)
    ));
}

#[tokio::test]
async fn server_errors_keep_the_atlassian_message() {
    let (server, client) = setup().await;
    api("GET", "/rest/api/3/myself")
        .respond_with(ResponseTemplate::new(500).set_body_json(json!({
            "errorMessages": ["Internal server error"], "errors": {}
        })))
        .mount(&server)
        .await;

    let error = client.jira().myself().await.unwrap_err();
    assert_eq!(error.to_string(), "HTTP error 500: Internal server error");
}

#[tokio::test]
async fn connection_failures_are_http_errors_without_status() {
    // wiremock pools its servers, so dropping one does not close the port.
    // Bind a port and release it instead.
    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let site =
        AtlassianSite::for_testing(&format!("http://127.0.0.1:{port}"), "qa@example.com", TOKEN)
            .unwrap();
    let client = AtlassianClient::with_options(site, fast_options()).unwrap();

    let error = client.jira().myself().await.unwrap_err();
    assert!(
        matches!(error, Error::Http { status: None, .. } | Error::Timeout),
        "{error:?}"
    );
}

#[tokio::test]
async fn the_token_never_shows_in_debug_or_errors() {
    let (server, client) = setup().await;
    api("GET", "/rest/api/3/myself")
        .respond_with(ResponseTemplate::new(400).set_body_string("bad"))
        .mount(&server)
        .await;

    let error = client.jira().myself().await.unwrap_err();
    for printed in [
        format!("{client:?}"),
        format!("{:?}", client.site()),
        format!("{error:?}"),
        error.to_string(),
    ] {
        assert!(!printed.contains(TOKEN), "{printed}");
    }
}

#[test]
fn production_sites_build_a_client() {
    let site = AtlassianSite::new("https://acme.atlassian.net", "qa@example.com", TOKEN).unwrap();
    let client = AtlassianClient::new(site).unwrap();
    assert_eq!(
        client.site().base_url().as_str(),
        "https://acme.atlassian.net/"
    );
    assert_eq!(
        client.jira().browse_url("QA-1"),
        "https://acme.atlassian.net/browse/QA-1"
    );
}
