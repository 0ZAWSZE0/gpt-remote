mod app_server;
mod app_server_manager;
mod config;
mod connectivity;
mod control;
mod gateway;
mod log_relay;
mod management;
mod redaction;
mod state;

#[allow(dead_code)]
#[path = "../../../packages/operations-protocol/generated/rust/operations_contract.rs"]
mod operations_contract;

use anyhow::Result;
use app_server_manager::AppServerManager;
use connectivity::GatewayConnectivityState;
use std::sync::Arc;
use std::time::Duration;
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

    let connectivity = GatewayConnectivityState::default();
    let app_server_restart_timeout = config
        .management
        .as_ref()
        .map(|management| management.app_server_restart_timeout)
        .unwrap_or(Duration::from_secs(15));
    let app_server = Arc::new(AppServerManager::start(
        config.codex_command.clone(),
        app_server_restart_timeout,
    ));
    let gateway_config = config.clone();
    let gateway_identity = Arc::clone(&identity);
    let gateway_app_server = Arc::clone(&app_server);
    let gateway_connectivity = connectivity.clone();
    let gateway_task = tokio::spawn(async move {
        if let Err(error) = gateway::run(
            gateway_config,
            gateway_identity,
            gateway_app_server,
            gateway_connectivity,
        )
        .await
        {
            error!(%error, "Gateway connection loop stopped");
        }
    });
    let control_task = tokio::spawn(control::wait_for_shutdown());

    if let Some(management) = config.management.clone() {
        let state = management::ManagementState::new(
            config.instance_id.clone(),
            env!("CARGO_PKG_VERSION").to_string(),
            connectivity,
            app_server,
        );
        management::run(management, state, async move {
            let _ = control_task.await;
        })
        .await?;
        gateway_task.abort();
    } else {
        tokio::select! {
            _ = gateway_task => {}
            _ = control_task => {}
        }
    }

    Ok(())
}
