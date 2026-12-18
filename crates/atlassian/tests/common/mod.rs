//! Shared setup for the wiremock integration tests.

#![allow(dead_code, clippy::unwrap_used, clippy::expect_used)]

use std::time::Duration;

use qa_hub_atlassian::{AtlassianClient, AtlassianSite, ClientOptions, USER_AGENT};
use wiremock::matchers::{header, method, path};
use wiremock::{MockBuilder, MockServer};

pub const EMAIL: &str = "qa@example.com";
pub const TOKEN: &str = "secret-token";
/// `Basic base64("qa@example.com:secret-token")`.
pub const AUTH: &str = "Basic cWFAZXhhbXBsZS5jb206c2VjcmV0LXRva2Vu";

/// Options with short delays so retry tests stay fast.
pub fn fast_options() -> ClientOptions {
    ClientOptions {
        timeout: Duration::from_secs(5),
        connect_timeout: Duration::from_secs(2),
        upload_timeout: Duration::from_secs(5),
        retry: true,
        retry_delay: Duration::from_millis(10),
        max_retry_delay: Duration::from_secs(2),
    }
}

pub fn client_with(server: &MockServer, options: ClientOptions) -> AtlassianClient {
    let site = AtlassianSite::for_testing(&server.uri(), EMAIL, TOKEN).expect("site");
    AtlassianClient::with_options(site, options).expect("client")
}

pub async fn setup() -> (MockServer, AtlassianClient) {
    let server = MockServer::start().await;
    let client = client_with(&server, fast_options());
    (server, client)
}

/// A mock for `verb path` that also requires the Basic auth header, the
/// QA Hub user agent and a JSON `Accept`.
pub fn api(verb: &str, route: &str) -> MockBuilder {
    wiremock::Mock::given(method(verb))
        .and(path(route))
        .and(header("authorization", AUTH))
        .and(header("user-agent", USER_AGENT))
        .and(header("accept", "application/json"))
}
