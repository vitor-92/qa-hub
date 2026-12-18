//! HTTP client for the agents service's internal API (`apps/agents/src/http/app.ts`).

use std::time::Duration;

use reqwest::{Response, StatusCode};
use serde::Deserialize;
use serde_json::{Value, json};

/// Calls that should answer at once. The event stream has no total timeout.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(20);

#[derive(Debug, thiserror::Error)]
pub enum AgentsError {
    /// No answer: the service is down, unreachable or too slow.
    #[error("the agents service could not be reached: {0}")]
    Unreachable(#[source] reqwest::Error),
    /// The service refused the request (`400`, `404`, `422`).
    #[error("the agents service refused the request: {message}")]
    Rejected {
        status: StatusCode,
        code: String,
        message: String,
    },
    #[error("unexpected answer from the agents service: {0}")]
    Unexpected(String),
}

/// A provider as the agents service describes it.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteProvider {
    pub id: String,
    pub label: String,
    pub capabilities: RemoteCapabilities,
    pub status: RemoteProviderStatus,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteCapabilities {
    pub repository_access: bool,
    pub subagents: bool,
    pub native_skills: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RemoteProviderStatus {
    pub available: bool,
    pub detail: String,
}

/// What `POST /v1/runs` answers.
#[derive(Debug, Clone, Deserialize)]
pub struct RemoteRunSummary {
    pub id: String,
    /// The provider that will run it; `replay` in demo mode, whatever was asked.
    pub provider: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RemoteError {
    pub code: String,
    pub message: String,
}

/// `GET /v1/runs/:id`: the run with its events and, once finished, its outcome.
#[derive(Debug, Clone, Deserialize)]
pub struct RemoteRun {
    pub status: String,
    #[serde(default)]
    pub events: Vec<Value>,
    #[serde(default)]
    pub outcome: Option<RemoteOutcome>,
    #[serde(default)]
    pub error: Option<RemoteError>,
}

/// `RunOutcome` in `apps/agents/src/runner.ts`.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteOutcome {
    pub output: Value,
    #[serde(default)]
    pub usage: Option<RemoteUsage>,
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub turns: Option<i32>,
    #[serde(default)]
    pub duration_ms: Option<i64>,
    #[serde(default)]
    pub static_analysis: Option<Value>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteUsage {
    #[serde(default)]
    pub input_tokens: Option<i64>,
    #[serde(default)]
    pub output_tokens: Option<i64>,
    #[serde(default)]
    pub cost_usd: Option<f64>,
}

/// Result of asking the service to cancel a run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CancelOutcome {
    /// The run is being stopped; its stream ends with `cancelled`.
    Accepted,
    /// The service has no running run with that id.
    NotRunning,
}

#[derive(Clone)]
pub struct AgentsClient {
    http: reqwest::Client,
    base_url: String,
    token: String,
}

// The token never reaches a log line.
impl std::fmt::Debug for AgentsClient {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AgentsClient")
            .field("base_url", &self.base_url)
            .finish_non_exhaustive()
    }
}

impl AgentsClient {
    #[must_use]
    pub fn new(base_url: &str, token: &str) -> Self {
        let http = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(5))
            .build()
            .unwrap_or_default();
        Self {
            http,
            base_url: base_url.trim_end_matches('/').to_owned(),
            token: token.to_owned(),
        }
    }

    fn url(&self, path: &str) -> String {
        format!("{}{path}", self.base_url)
    }

    async fn send(&self, request: reqwest::RequestBuilder) -> Result<Response, AgentsError> {
        request
            .bearer_auth(&self.token)
            .send()
            .await
            .map_err(AgentsError::Unreachable)
    }

    async fn rejected(response: Response) -> AgentsError {
        #[derive(Deserialize)]
        struct Envelope {
            error: RemoteError,
        }
        let status = response.status();
        let text = response.text().await.unwrap_or_default();
        match serde_json::from_str::<Envelope>(&text) {
            Ok(Envelope { error }) => AgentsError::Rejected {
                status,
                code: error.code,
                message: error.message,
            },
            Err(_) => AgentsError::Unexpected(format!("status {status}")),
        }
    }

    async fn json<T: serde::de::DeserializeOwned>(response: Response) -> Result<T, AgentsError> {
        response
            .json()
            .await
            .map_err(|error| AgentsError::Unexpected(error.to_string()))
    }

    pub async fn providers(&self) -> Result<Vec<RemoteProvider>, AgentsError> {
        let response = self
            .send(
                self.http
                    .get(self.url("/v1/providers"))
                    .timeout(REQUEST_TIMEOUT),
            )
            .await?;
        if !response.status().is_success() {
            return Err(Self::rejected(response).await);
        }
        Self::json(response).await
    }

    pub async fn start(
        &self,
        task: &str,
        provider: &str,
        input: &Value,
    ) -> Result<RemoteRunSummary, AgentsError> {
        let response = self
            .send(
                self.http
                    .post(self.url("/v1/runs"))
                    .timeout(REQUEST_TIMEOUT)
                    .json(&json!({ "taskId": task, "provider": provider, "input": input })),
            )
            .await?;
        if !response.status().is_success() {
            return Err(Self::rejected(response).await);
        }
        Self::json(response).await
    }

    /// The run, or `None` when the service does not know it (it restarted,
    /// or evicted the run long after it ended).
    pub async fn run(&self, remote_id: &str) -> Result<Option<RemoteRun>, AgentsError> {
        let response = self
            .send(
                self.http
                    .get(self.url(&format!("/v1/runs/{remote_id}")))
                    .timeout(REQUEST_TIMEOUT),
            )
            .await?;
        match response.status() {
            StatusCode::NOT_FOUND => Ok(None),
            status if status.is_success() => Self::json(response).await.map(Some),
            _ => Err(Self::rejected(response).await),
        }
    }

    pub async fn cancel(&self, remote_id: &str) -> Result<CancelOutcome, AgentsError> {
        let response = self
            .send(
                self.http
                    .post(self.url(&format!("/v1/runs/{remote_id}/cancel")))
                    .timeout(REQUEST_TIMEOUT),
            )
            .await?;
        match response.status() {
            StatusCode::CONFLICT | StatusCode::NOT_FOUND => Ok(CancelOutcome::NotRunning),
            status if status.is_success() => Ok(CancelOutcome::Accepted),
            _ => Err(Self::rejected(response).await),
        }
    }

    /// Opens the run's event stream: every past event, then live ones, then
    /// `done`. Read it with [`Response::chunk`].
    pub async fn events(&self, remote_id: &str) -> Result<Response, AgentsError> {
        let response = self
            .send(
                self.http
                    .get(self.url(&format!("/v1/runs/{remote_id}/events")))
                    .header(reqwest::header::ACCEPT, "text/event-stream"),
            )
            .await?;
        if !response.status().is_success() {
            return Err(Self::rejected(response).await);
        }
        Ok(response)
    }
}
