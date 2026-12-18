//! The API's side of AI agent runs: a client for the agents service, the
//! background task that follows each run and stores its events and result,
//! and the hub that streams live events to browsers.
//!
//! The browser never reaches the agents service. The API authorizes the
//! caller, records the run, starts it on the agents service with the shared
//! token, and follows it from a background task (see ADR 0009).

pub mod client;
pub mod follow;
pub mod hub;
pub mod sse;

use sqlx::PgPool;

pub use client::{AgentsClient, AgentsError};
pub use hub::{HubMessage, RunHub};

use crate::{config::AgentsConfig, db};

/// Agent-run machinery held in `AppState`.
#[derive(Debug, Clone)]
pub struct Agents {
    /// `None` when `AGENTS_TOKEN` is not set: AI features answer `503`.
    pub client: Option<AgentsClient>,
    pub hub: RunHub,
    /// Most queued or running runs per workspace.
    pub max_active_runs: i64,
}

impl Agents {
    #[must_use]
    pub fn new(config: &AgentsConfig) -> Self {
        Self {
            client: config
                .token
                .as_deref()
                .map(|token| AgentsClient::new(&config.url, token)),
            hub: RunHub::default(),
            max_active_runs: config.max_active_runs,
        }
    }
}

/// What a follower task needs.
#[derive(Debug, Clone)]
pub struct RunContext {
    pub db: PgPool,
    pub client: AgentsClient,
    pub hub: RunHub,
}

/// Picks up the runs a previous process left queued or running.
///
/// A run the agents service still has is followed again: its stream replays
/// every event from the start, and the events already stored are skipped. A
/// run that never reached the agents service, or that the agents service no
/// longer knows (it restarted too), is marked failed with `interrupted`.
/// Returns how many runs were resumed.
pub async fn recover(db: &PgPool, agents: &Agents) -> anyhow::Result<usize> {
    let active = db::agent_runs::active(db).await?;
    let mut resumed = 0;
    for run in active {
        match (&agents.client, run.remote_run_id) {
            (Some(client), Some(remote_id)) => {
                let context = RunContext {
                    db: db.clone(),
                    client: client.clone(),
                    hub: agents.hub.clone(),
                };
                follow::spawn(context, run.id, remote_id);
                resumed += 1;
            }
            _ => {
                db::agent_runs::finish(
                    db,
                    run.id,
                    crate::domain::agent_run::AgentRunStatus::Failed,
                    db::agent_runs::RunResult {
                        error_code: Some("interrupted".to_owned()),
                        error_message: Some(
                            "The API restarted before the run reached the agents service."
                                .to_owned(),
                        ),
                        ..db::agent_runs::RunResult::default()
                    },
                )
                .await?;
            }
        }
    }
    Ok(resumed)
}
