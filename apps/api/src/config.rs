use std::{env, net::SocketAddr, str::FromStr, time::Duration};

use anyhow::{Context, Result};

/// Runtime configuration, read once at startup from environment variables.
#[derive(Debug, Clone)]
pub struct Config {
    pub database_url: String,
    pub bind_addr: SocketAddr,
    pub session_ttl: Duration,
    pub cors_origins: Vec<String>,
    /// Marks the session cookie `Secure`. Must be true whenever the app is
    /// served over HTTPS.
    pub cookie_secure: bool,
    pub log_format: LogFormat,
    pub agents: AgentsConfig,
}

/// How the API reaches the agents service (`apps/agents`).
#[derive(Clone)]
pub struct AgentsConfig {
    /// `AGENTS_URL`, default `http://127.0.0.1:4100`.
    pub url: String,
    /// `AGENTS_TOKEN`, the shared secret. Without it, AI features answer
    /// `503 agents_unavailable`.
    pub token: Option<String>,
    /// `AGENT_RUNS_PER_WORKSPACE`: most runs queued or running at once in one
    /// workspace. Default 3.
    pub max_active_runs: i64,
}

impl AgentsConfig {
    /// AI features off: no token.
    #[must_use]
    pub fn disabled() -> Self {
        Self {
            url: "http://127.0.0.1:4100".to_owned(),
            token: None,
            max_active_runs: 3,
        }
    }

    fn from_env() -> Result<Self> {
        let max_active_runs: i64 = parse_var("AGENT_RUNS_PER_WORKSPACE", 3)?;
        anyhow::ensure!(
            max_active_runs >= 1,
            "AGENT_RUNS_PER_WORKSPACE must be at least 1"
        );
        Ok(Self {
            url: var_or("AGENTS_URL", "http://127.0.0.1:4100")
                .trim_end_matches('/')
                .to_owned(),
            token: env::var("AGENTS_TOKEN")
                .ok()
                .map(|token| token.trim().to_owned())
                .filter(|token| !token.is_empty()),
            max_active_runs,
        })
    }
}

// The token never reaches a log line.
impl std::fmt::Debug for AgentsConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AgentsConfig")
            .field("url", &self.url)
            .field("token", &self.token.as_ref().map(|_| "<redacted>"))
            .field("max_active_runs", &self.max_active_runs)
            .finish()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogFormat {
    Pretty,
    Json,
}

impl Config {
    pub fn from_env() -> Result<Self> {
        let host = var_or("API_HOST", "127.0.0.1");
        let port = var_or("API_PORT", "4000");
        let bind_addr = format!("{host}:{port}").parse().with_context(|| {
            format!("API_HOST/API_PORT do not form a socket address: {host}:{port}")
        })?;

        let session_ttl_hours: u64 = parse_var("SESSION_TTL_HOURS", 168)?;

        Ok(Self {
            database_url: env::var("DATABASE_URL").context("DATABASE_URL must be set")?,
            bind_addr,
            session_ttl: Duration::from_secs(session_ttl_hours * 60 * 60),
            cors_origins: split_list(&var_or("CORS_ORIGINS", "http://localhost:3100")),
            cookie_secure: parse_var("COOKIE_SECURE", false)?,
            log_format: match var_or("LOG_FORMAT", "pretty").as_str() {
                "json" => LogFormat::Json,
                _ => LogFormat::Pretty,
            },
            agents: AgentsConfig::from_env()?,
        })
    }
}

fn var_or(name: &str, default: &str) -> String {
    env::var(name).unwrap_or_else(|_| default.to_owned())
}

fn parse_var<T>(name: &str, default: T) -> Result<T>
where
    T: FromStr,
    T::Err: std::error::Error + Send + Sync + 'static,
{
    match env::var(name) {
        Ok(raw) => raw
            .trim()
            .parse()
            .with_context(|| format!("{name} has an invalid value: {raw:?}")),
        Err(_) => Ok(default),
    }
}

fn split_list(raw: &str) -> Vec<String> {
    raw.split(',')
        .map(str::trim)
        .filter(|item| !item.is_empty())
        .map(str::to_owned)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::split_list;

    #[test]
    fn split_list_trims_and_drops_empty_items() {
        assert_eq!(
            split_list(" http://a.test , ,http://b.test,"),
            vec!["http://a.test", "http://b.test"]
        );
    }
}
