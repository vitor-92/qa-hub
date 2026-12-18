use anyhow::{Context, Result};
use qa_hub_api::{agents, config::Config, db, http, state::AppState, storage, telemetry};
use tokio::{net::TcpListener, signal};

#[tokio::main]
async fn main() -> Result<()> {
    // A missing .env is fine: in containers the variables come from the runtime.
    let _ = dotenvy::dotenv();

    let config = Config::from_env()?;
    telemetry::init(config.log_format);

    let pool = db::connect(&config.database_url).await?;
    db::migrate(&pool).await?;

    let storage = storage::from_config(&config.storage)?;
    tracing::info!(backend = storage.backend(), "evidence storage ready");

    if config.integrations.keyring.is_none() {
        tracing::info!("integrations disabled: INTEGRATIONS_ENCRYPTION_KEY is not set");
    }
    if config.integrations.allow_insecure_base_url {
        tracing::warn!(
            "INTEGRATIONS_ALLOW_INSECURE_BASE_URL is on: Atlassian connections may use any http(s) URL. For tests against a mock server only; never enable it in production"
        );
    }

    let bind_addr = config.bind_addr;
    let state = AppState::new(pool, config, storage);
    if state.agents.client.is_none() {
        tracing::warn!("AGENTS_TOKEN is not set: AI features answer 503 agents_unavailable");
    }
    // Runs left active by a previous process are followed again or failed.
    let resumed = agents::recover(&state.db, &state.agents).await?;
    if resumed > 0 {
        tracing::info!(
            resumed,
            "following agent runs left running by the previous process"
        );
    }
    let app = http::router(state);

    let listener = TcpListener::bind(bind_addr)
        .await
        .with_context(|| format!("failed to bind {bind_addr}"))?;
    tracing::info!(%bind_addr, "QA Hub API listening; docs at /docs");

    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await
        .context("server error")
}

/// Resolves on Ctrl+C or SIGTERM so in-flight requests can finish before the
/// process exits, which is what container orchestrators expect.
async fn shutdown_signal() {
    let ctrl_c = async {
        if let Err(error) = signal::ctrl_c().await {
            tracing::error!(%error, "failed to listen for Ctrl+C");
        }
    };

    #[cfg(unix)]
    let terminate = async {
        match signal::unix::signal(signal::unix::SignalKind::terminate()) {
            Ok(mut stream) => {
                stream.recv().await;
            }
            Err(error) => tracing::error!(%error, "failed to listen for SIGTERM"),
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        () = ctrl_c => {},
        () = terminate => {},
    }
    tracing::info!("shutdown signal received, draining connections");
}
