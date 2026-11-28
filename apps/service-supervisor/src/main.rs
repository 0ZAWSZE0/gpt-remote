#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use anyhow::Result;
use service_supervisor::{config::SupervisorConfig, run, security};
use std::fs::{OpenOptions, create_dir_all};
use std::sync::Mutex;
use tracing::error;
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() -> Result<()> {
    let config = SupervisorConfig::load()?;
    if let Some(parent) = config.supervisor_log_path.parent() {
        create_dir_all(parent)?;
        security::secure_directory(parent)?;
    }
    let log = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&config.supervisor_log_path)?;
    security::secure_file(&config.supervisor_log_path)?;
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .with_target(false)
        .with_writer(Mutex::new(log))
        .init();

    if let Err(error) = run(config).await {
        error!(%error, "Service Supervisor stopped");
        return Err(error);
    }

    Ok(())
}
