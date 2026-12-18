//! The HTTP core: authentication, headers, timeouts, the retry and the
//! mapping from status codes to [`Error`].

use std::time::{Duration, Instant};

use reqwest::header::{ACCEPT, HeaderMap, HeaderValue, RETRY_AFTER};
use reqwest::{Method, RequestBuilder, Response, StatusCode};
use serde::Serialize;
use serde::de::DeserializeOwned;
use url::Url;

use crate::confluence::Confluence;
use crate::error::{Error, Result};
use crate::jira::Jira;
use crate::site::AtlassianSite;

/// The `User-Agent` sent with every request.
pub const USER_AGENT: &str = concat!("qa-hub/", env!("CARGO_PKG_VERSION"));

/// Timeouts and retry settings.
#[derive(Clone, Debug)]
pub struct ClientOptions {
    /// Total time for one request, connection included. Default 30 s.
    pub timeout: Duration,
    /// Time to establish a connection. Default 10 s.
    pub connect_timeout: Duration,
    /// Total time for an attachment upload. Default 120 s.
    pub upload_timeout: Duration,
    /// Retry once on 429 and 503. Default `true`.
    pub retry: bool,
    /// Wait before the retry when the response has no usable `Retry-After`.
    /// Default 1 s.
    pub retry_delay: Duration,
    /// The longest `Retry-After` this client will wait for. When the server
    /// asks for more, the call fails at once with [`Error::RateLimited`] so a
    /// caller holding a user request does not stall. Default 10 s.
    pub max_retry_delay: Duration,
}

impl Default for ClientOptions {
    fn default() -> Self {
        Self {
            timeout: Duration::from_secs(30),
            connect_timeout: Duration::from_secs(10),
            upload_timeout: Duration::from_secs(120),
            retry: true,
            retry_delay: Duration::from_secs(1),
            max_retry_delay: Duration::from_secs(10),
        }
    }
}

/// A client for one Atlassian Cloud site. Cheap to clone; clones share the
/// connection pool.
///
/// ```no_run
/// # async fn demo() -> qa_hub_atlassian::Result<()> {
/// use qa_hub_atlassian::{AtlassianClient, AtlassianSite};
///
/// let site = AtlassianSite::new("https://acme.atlassian.net", "qa@acme.com", "api-token")?;
/// let client = AtlassianClient::new(site)?;
/// let me = client.jira().myself().await?;
/// let spaces = client.confluence().list_spaces().await?;
/// # let _ = (me, spaces);
/// # Ok(())
/// # }
/// ```
#[derive(Clone, Debug)]
pub struct AtlassianClient {
    http: reqwest::Client,
    site: AtlassianSite,
    options: ClientOptions,
}

impl AtlassianClient {
    /// A client with default options.
    pub fn new(site: AtlassianSite) -> Result<Self> {
        Self::with_options(site, ClientOptions::default())
    }

    /// A client with explicit timeouts and retry settings.
    pub fn with_options(site: AtlassianSite, options: ClientOptions) -> Result<Self> {
        let mut headers = HeaderMap::new();
        headers.insert(ACCEPT, HeaderValue::from_static("application/json"));
        let http = reqwest::Client::builder()
            .user_agent(USER_AGENT)
            .default_headers(headers)
            .timeout(options.timeout)
            .connect_timeout(options.connect_timeout)
            .redirect(reqwest::redirect::Policy::limited(3))
            .https_only(!site.is_custom())
            .build()
            .map_err(|e| Error::InvalidInput(format!("could not build the HTTP client: {e}")))?;
        Ok(Self {
            http,
            site,
            options,
        })
    }

    /// Jira Cloud REST API v3.
    pub fn jira(&self) -> Jira<'_> {
        Jira::new(self)
    }

    /// Confluence Cloud REST API v2.
    pub fn confluence(&self) -> Confluence<'_> {
        Confluence::new(self)
    }

    /// The site this client talks to.
    pub fn site(&self) -> &AtlassianSite {
        &self.site
    }

    pub(crate) fn options(&self) -> &ClientOptions {
        &self.options
    }

    pub(crate) fn url(&self, segments: &[&str]) -> Result<Url> {
        self.site.url(segments)
    }

    pub(crate) fn request(&self, method: Method, url: Url) -> RequestBuilder {
        self.http.request(method, url)
    }

    /// Sends the request built by `build`, retrying once on 429/503. `build`
    /// runs once per attempt, so bodies that cannot be cloned (multipart)
    /// are rebuilt.
    pub(crate) async fn execute<F>(&self, build: F) -> Result<Response>
    where
        F: Fn() -> RequestBuilder,
    {
        let mut attempt = 0u8;
        loop {
            let request = build()
                .basic_auth(self.site.email(), Some(self.site.api_token()))
                .build()
                .map_err(|e| Error::transport(&e))?;
            let method = request.method().clone();
            let path = request.url().path().to_owned();
            let started = Instant::now();
            let response = self
                .http
                .execute(request)
                .await
                .map_err(|e| Error::transport(&e))?;
            let status = response.status();
            tracing::debug!(
                %method,
                path,
                status = status.as_u16(),
                elapsed_ms = started.elapsed().as_millis() as u64,
                "atlassian request"
            );
            if status.is_success() {
                return Ok(response);
            }

            let retry_after = parse_retry_after(response.headers());
            let retryable = status == StatusCode::TOO_MANY_REQUESTS
                || status == StatusCode::SERVICE_UNAVAILABLE;
            if retryable && self.options.retry && attempt == 0 {
                let wait = retry_after.unwrap_or(self.options.retry_delay);
                if wait <= self.options.max_retry_delay {
                    tracing::warn!(
                        %method,
                        path,
                        status = status.as_u16(),
                        wait_ms = wait.as_millis() as u64,
                        "atlassian asked to slow down; retrying once"
                    );
                    tokio::time::sleep(wait).await;
                    attempt += 1;
                    continue;
                }
            }

            let body = response.text().await.unwrap_or_default();
            if retryable && status == StatusCode::SERVICE_UNAVAILABLE && retry_after.is_some() {
                return Err(Error::RateLimited { retry_after });
            }
            return Err(Error::from_response(status.as_u16(), &body, retry_after));
        }
    }

    pub(crate) async fn get_json<T: DeserializeOwned>(&self, url: Url) -> Result<T> {
        let response = self
            .execute(|| self.request(Method::GET, url.clone()))
            .await?;
        decode(response).await
    }

    pub(crate) async fn send_json<B, T>(&self, method: Method, url: Url, body: &B) -> Result<T>
    where
        B: Serialize + ?Sized,
        T: DeserializeOwned,
    {
        let response = self
            .execute(|| self.request(method.clone(), url.clone()).json(body))
            .await?;
        decode(response).await
    }

    pub(crate) async fn send_json_no_content<B>(
        &self,
        method: Method,
        url: Url,
        body: &B,
    ) -> Result<()>
    where
        B: Serialize + ?Sized,
    {
        self.execute(|| self.request(method.clone(), url.clone()).json(body))
            .await?;
        Ok(())
    }
}

pub(crate) async fn decode<T: DeserializeOwned>(response: Response) -> Result<T> {
    let bytes = response.bytes().await.map_err(|e| Error::transport(&e))?;
    serde_json::from_slice(&bytes).map_err(|e| Error::Decode(e.to_string()))
}

/// `Retry-After` in seconds. Atlassian sends whole seconds; an HTTP date or
/// anything unparsable counts as absent.
fn parse_retry_after(headers: &HeaderMap) -> Option<Duration> {
    let value = headers.get(RETRY_AFTER)?.to_str().ok()?.trim();
    value.parse::<u64>().ok().map(Duration::from_secs)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn user_agent_carries_the_crate_version() {
        assert_eq!(USER_AGENT, format!("qa-hub/{}", env!("CARGO_PKG_VERSION")));
    }

    #[test]
    fn parses_retry_after_seconds_only() {
        let mut headers = HeaderMap::new();
        headers.insert(RETRY_AFTER, HeaderValue::from_static(" 7 "));
        assert_eq!(parse_retry_after(&headers), Some(Duration::from_secs(7)));
        headers.insert(
            RETRY_AFTER,
            HeaderValue::from_static("Wed, 21 Oct 2015 07:28:00 GMT"),
        );
        assert_eq!(parse_retry_after(&headers), None);
        assert_eq!(parse_retry_after(&HeaderMap::new()), None);
    }
}
