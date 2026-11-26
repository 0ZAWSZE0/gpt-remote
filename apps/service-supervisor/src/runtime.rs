use crate::config::SupervisorConfig;
use crate::definition::ServiceDefinition;
use crate::health::{probe_gateway, probe_host_agent};
use crate::observation::ObservationStore;
use crate::operations_contract::{FailureCategory, GatewayConnectivity, ServiceId};
use crate::process::ManagedInstance;
use reqwest::Client;
use std::time::Duration;
use tokio::task::JoinHandle;
use tracing::error;

pub struct RuntimeTasks {
    handles: Vec<JoinHandle<()>>,
}

impl RuntimeTasks {
    pub async fn start(
        config: &SupervisorConfig,
        observations: ObservationStore,
        host_management_port: u16,
        host_management_token: &str,
    ) -> Self {
        let mut handles = Vec::new();
        handles.extend(Self::start_gateway(config, observations.clone()).await);
        handles.extend(
            Self::start_host_agent(
                config,
                observations,
                host_management_port,
                host_management_token,
            )
            .await,
        );
        Self { handles }
    }

    async fn start_gateway(
        config: &SupervisorConfig,
        observations: ObservationStore,
    ) -> Vec<JoinHandle<()>> {
        let definition = ServiceDefinition::gateway(config);
        let generation = observations.begin_start(ServiceId::Gateway);
        let instance = match ManagedInstance::spawn(&definition) {
            Ok(instance) => instance,
            Err(error) => {
                let message = format!("Gateway process failed to start: {error:#}");
                observations.mark_spawn_failed(
                    ServiceId::Gateway,
                    generation,
                    &message,
                    FailureCategory::GatewayUnreachable,
                );
                error!(%error, "Gateway process failed to start");
                return Vec::new();
            }
        };
        let identity = instance.identity().clone();
        observations.mark_running(
            ServiceId::Gateway,
            generation,
            identity.pid,
            &identity.instance_id,
        );

        let monitor_store = observations.clone();
        let monitor = tokio::spawn(async move {
            let mut instance = instance;
            let status = instance
                .wait()
                .await
                .map(|status| status.to_string())
                .unwrap_or_else(|error| format!("wait failed: {error:#}"));
            monitor_store.process_exited(
                ServiceId::Gateway,
                generation,
                &status,
                FailureCategory::GatewayUnreachable,
            );
        });

        let health = definition.health.clone();
        let client = Client::builder()
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(health.timeout)
            .build()
            .expect("build Gateway health client");
        let health_store = observations.clone();
        let expected_instance_id = identity.instance_id.clone();
        let health_task = tokio::spawn(async move {
            tokio::time::sleep(health.startup_interval).await;
            loop {
                let report = probe_gateway(&client, &health, &expected_instance_id).await;
                health_store.record_probe(
                    ServiceId::Gateway,
                    generation,
                    report.result,
                    report.failure_category,
                    report.checked_at,
                );
                let next_interval = if health_store.is_healthy(ServiceId::Gateway, generation) {
                    health.interval
                } else {
                    health.startup_interval
                };
                tokio::time::sleep(next_interval).await;
            }
        });

        let stale_after = definition.health.stale_after;
        let stale_interval = stale_interval(stale_after);
        let stale_store = observations;
        let stale_task = tokio::spawn(async move {
            let mut ticker = tokio::time::interval(stale_interval);
            ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            loop {
                ticker.tick().await;
                stale_store.mark_stale(ServiceId::Gateway, generation, stale_after);
            }
        });

        vec![monitor, health_task, stale_task]
    }

    async fn start_host_agent(
        config: &SupervisorConfig,
        observations: ObservationStore,
        management_port: u16,
        management_token: &str,
    ) -> Vec<JoinHandle<()>> {
        let definition = ServiceDefinition::host_agent(config, management_port, management_token);
        let generation = observations.begin_start(ServiceId::HostAgent);
        let instance = match ManagedInstance::spawn(&definition) {
            Ok(instance) => instance,
            Err(error) => {
                let message = format!("Host Agent process failed to start: {error:#}");
                observations.mark_spawn_failed(
                    ServiceId::HostAgent,
                    generation,
                    &message,
                    FailureCategory::HostAgentUnreachable,
                );
                observations.mark_app_server_unavailable(
                    FailureCategory::HostAgentUnreachable,
                    "Codex app-server cannot be observed because Host Agent failed to start.",
                );
                error!(%error, "Host Agent process failed to start");
                return Vec::new();
            }
        };
        let identity = instance.identity().clone();
        observations.mark_running(
            ServiceId::HostAgent,
            generation,
            identity.pid,
            &identity.instance_id,
        );

        let monitor_store = observations.clone();
        let monitor = tokio::spawn(async move {
            let mut instance = instance;
            let status = instance
                .wait()
                .await
                .map(|status| status.to_string())
                .unwrap_or_else(|error| format!("wait failed: {error:#}"));
            monitor_store.process_exited(
                ServiceId::HostAgent,
                generation,
                &status,
                FailureCategory::HostAgentUnreachable,
            );
            monitor_store.mark_app_server_unavailable(
                FailureCategory::HostAgentUnreachable,
                "Codex app-server cannot be observed because Host Agent exited.",
            );
        });

        let management = definition
            .management
            .clone()
            .expect("Host Agent definition must include management endpoint");
        let health = definition.health.clone();
        let client = Client::builder()
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(health.timeout)
            .build()
            .expect("build Host Agent health client");
        let health_store = observations.clone();
        let expected_instance_id = identity.instance_id.clone();
        let health_task = tokio::spawn(async move {
            tokio::time::sleep(health.startup_interval).await;
            loop {
                let report = probe_host_agent(&client, &management, &expected_instance_id).await;
                if let Some(connectivity) = report.gateway_connectivity {
                    health_store.set_gateway_connectivity(ServiceId::HostAgent, connectivity);
                } else {
                    health_store.set_gateway_connectivity(
                        ServiceId::HostAgent,
                        GatewayConnectivity::Unknown,
                    );
                }
                health_store.record_probe(
                    ServiceId::HostAgent,
                    generation,
                    report.result,
                    report.failure_category,
                    report.checked_at.clone(),
                );
                if let Some(app_server) = &report.app_server {
                    health_store.update_app_server(app_server);
                } else if let Some(category) = report.app_server_failure {
                    health_store.mark_app_server_unavailable(
                        category,
                        "Codex app-server observation is unavailable through Host Agent.",
                    );
                } else {
                    let category = report
                        .failure_category
                        .unwrap_or(FailureCategory::HostAgentUnreachable);
                    health_store.mark_app_server_unavailable(
                        category,
                        "Codex app-server cannot be observed without valid Host Agent health evidence.",
                    );
                }
                let next_interval = if health_store.is_healthy(ServiceId::HostAgent, generation) {
                    health.interval
                } else {
                    health.startup_interval
                };
                tokio::time::sleep(next_interval).await;
            }
        });

        let stale_after = definition.health.stale_after;
        let stale_interval = stale_interval(stale_after);
        let stale_store = observations;
        let stale_task = tokio::spawn(async move {
            let mut ticker = tokio::time::interval(stale_interval);
            ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            loop {
                ticker.tick().await;
                stale_store.mark_stale(ServiceId::HostAgent, generation, stale_after);
            }
        });

        vec![monitor, health_task, stale_task]
    }
}

fn stale_interval(stale_after: Duration) -> Duration {
    stale_after
        .checked_div(5)
        .unwrap_or(Duration::from_secs(1))
        .min(Duration::from_secs(1))
        .max(Duration::from_millis(10))
}

impl Drop for RuntimeTasks {
    fn drop(&mut self) {
        for handle in &self.handles {
            handle.abort();
        }
    }
}
