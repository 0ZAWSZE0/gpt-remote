#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use anyhow::Result;
use service_supervisor::{config::SupervisorConfig, run};
use tracing::error;
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .with_target(false)
        .init();

    let config = SupervisorConfig::load()?;
    if let Err(error) = run(config).await {
        error!(%error, "Service Supervisor stopped");
        return Err(error);
    }

    Ok(())
}
