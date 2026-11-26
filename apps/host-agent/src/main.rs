mod app_server;
mod config;
mod gateway;
mod state;

use anyhow::Result;
use std::sync::Arc;
use tokio::sync::Mutex;
use tracing::{error, info};
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .with_target(false)
        .init();

    let config = config::AgentConfig::load()?;
    let identity = Arc::new(Mutex::new(state::AgentIdentity::load(
        &config.data_dir,
        &config.host_name,
    )?));
    let (host_id, enrolled) = {
        let identity = identity.lock().await;
        (identity.host_id().to_string(), identity.enrolled())
    };
    info!(
        data_dir = %config.data_dir.display(),
        host_id,
        enrolled,
        "starting GPT Remote Host Agent"
    );

    let app_server = app_server::AppServer::start(&config.codex_command).await?;
    if let Err(error) = gateway::run(config, identity, app_server).await {
        error!(%error, "Host Agent stopped");
        return Err(error);
    }
    Ok(())
}
