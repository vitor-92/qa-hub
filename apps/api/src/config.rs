use std::{env, fmt, net::SocketAddr, path::PathBuf, str::FromStr, time::Duration};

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
    /// Where execution evidence (screenshots, logs, videos) is stored.
    pub storage: StorageConfig,
    /// Largest evidence file accepted by an upload, in bytes.
    pub evidence_max_bytes: usize,
    /// Jira and Confluence: the credential key and the outbound URL policy.
    pub integrations: IntegrationsConfig,
}

/// Settings of the Atlassian integrations; see ADR 0010.
#[derive(Debug, Clone)]
pub struct IntegrationsConfig {
    /// The keys that encrypt connection secrets. `None` turns integrations
    /// off: their endpoints answer `503 integrations_disabled`.
    pub keyring: Option<crate::integrations::crypto::Keyring>,
    /// Accept any http(s) base URL instead of `https://*.atlassian.net`.
    /// For tests against a mock server only.
    pub allow_insecure_base_url: bool,
    /// Where the web app is served, for links back from Jira and Confluence.
    pub public_web_url: String,
    /// Largest evidence file attached to a Jira bug, in bytes.
    pub attachment_max_bytes: usize,
}

/// Default for `JIRA_ATTACHMENT_MAX_BYTES`: 10 MiB.
pub const JIRA_ATTACHMENT_MAX_BYTES_DEFAULT: usize = 10 * 1024 * 1024;

impl Default for IntegrationsConfig {
    fn default() -> Self {
        Self {
            keyring: None,
            allow_insecure_base_url: false,
            public_web_url: "http://127.0.0.1:3100".into(),
            attachment_max_bytes: JIRA_ATTACHMENT_MAX_BYTES_DEFAULT,
        }
    }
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

/// Default for `EVIDENCE_MAX_BYTES`: 20 MiB.
pub const EVIDENCE_MAX_BYTES_DEFAULT: usize = 20 * 1024 * 1024;

/// The evidence storage backend, chosen with `STORAGE_BACKEND`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StorageConfig {
    /// Process memory. For tests only: everything is lost on restart.
    Memory,
    /// A directory on the local disk (`STORAGE_FS_DIR`). The default, so
    /// development and CI need no object store.
    Fs { dir: PathBuf },
    /// An S3-compatible bucket: MinIO locally, AWS S3 or similar in production.
    S3(S3Config),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct S3Config {
    /// `S3_ENDPOINT`, e.g. `http://127.0.0.1:9100` for MinIO. `None` uses AWS.
    pub endpoint: Option<String>,
    pub bucket: String,
    pub region: String,
    pub access_key_id: String,
    pub secret_access_key: Secret,
}

/// A value that must not reach the logs: its `Debug` output is redacted.
#[derive(Clone, PartialEq, Eq)]
pub struct Secret(pub String);

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret(***)")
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
            storage: storage_from_env()?,
            evidence_max_bytes: parse_var("EVIDENCE_MAX_BYTES", EVIDENCE_MAX_BYTES_DEFAULT)?,
            integrations: integrations_from_env()?,
            agents: AgentsConfig::from_env()?,
        })
    }
}

fn integrations_from_env() -> Result<IntegrationsConfig> {
    let keyring = match env::var("INTEGRATIONS_ENCRYPTION_KEY") {
        Ok(current) if !current.trim().is_empty() => Some(
            crate::integrations::crypto::Keyring::from_env_values(
                &current,
                &var_or("INTEGRATIONS_ENCRYPTION_OLD_KEYS", ""),
            )
            .context(
                "INTEGRATIONS_ENCRYPTION_KEY or INTEGRATIONS_ENCRYPTION_OLD_KEYS is invalid",
            )?,
        ),
        _ => None,
    };
    let public_web_url = var_or("PUBLIC_WEB_URL", "http://127.0.0.1:3100")
        .trim()
        .trim_end_matches('/')
        .to_owned();
    Ok(IntegrationsConfig {
        keyring,
        allow_insecure_base_url: parse_var("INTEGRATIONS_ALLOW_INSECURE_BASE_URL", false)?,
        public_web_url,
        attachment_max_bytes: parse_var(
            "JIRA_ATTACHMENT_MAX_BYTES",
            JIRA_ATTACHMENT_MAX_BYTES_DEFAULT,
        )?,
    })
}

fn storage_from_env() -> Result<StorageConfig> {
    match var_or("STORAGE_BACKEND", "fs")
        .trim()
        .to_ascii_lowercase()
        .as_str()
    {
        "memory" => Ok(StorageConfig::Memory),
        "fs" => Ok(StorageConfig::Fs {
            dir: PathBuf::from(var_or("STORAGE_FS_DIR", "./data/evidence")),
        }),
        "s3" => {
            // The MinIO root account from docker-compose is the fallback, so a
            // local `STORAGE_BACKEND=s3` works with the stock .env.
            let access_key_id = env::var("S3_ACCESS_KEY_ID")
                .or_else(|_| env::var("MINIO_ROOT_USER"))
                .context(
                    "S3_ACCESS_KEY_ID (or MINIO_ROOT_USER) must be set for STORAGE_BACKEND=s3",
                )?;
            let secret_access_key = env::var("S3_SECRET_ACCESS_KEY")
                .or_else(|_| env::var("MINIO_ROOT_PASSWORD"))
                .context(
                    "S3_SECRET_ACCESS_KEY (or MINIO_ROOT_PASSWORD) must be set for STORAGE_BACKEND=s3",
                )?;
            Ok(StorageConfig::S3(S3Config {
                endpoint: env::var("S3_ENDPOINT")
                    .ok()
                    .filter(|value| !value.trim().is_empty()),
                bucket: var_or("S3_BUCKET", "qa-hub-evidence"),
                region: var_or("S3_REGION", "us-east-1"),
                access_key_id,
                secret_access_key: Secret(secret_access_key),
            }))
        }
        other => anyhow::bail!("STORAGE_BACKEND must be s3, fs or memory, not {other:?}"),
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
    use super::{Secret, split_list};

    #[test]
    fn secrets_are_redacted_in_debug_output() {
        assert_eq!(format!("{:?}", Secret("hunter2".into())), "Secret(***)");
    }

    #[test]
    fn split_list_trims_and_drops_empty_items() {
        assert_eq!(
            split_list(" http://a.test , ,http://b.test,"),
            vec!["http://a.test", "http://b.test"]
        );
    }
}
