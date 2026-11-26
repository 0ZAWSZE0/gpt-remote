use crate::config::SupervisorConfig;
use crate::definition::ServiceDefinition;
use crate::health::probe_gateway;
use crate::observation::ObservationStore;
use crate::process::ManagedInstance;
use reqwest::Client;
use std::time::Duration;
use tokio::task::JoinHandle;
use tracing::error;

pub struct RuntimeTasks {
    handles: Vec<JoinHandle<()>>,
}

impl RuntimeTasks {
    pub async fn start_gateway(config: &SupervisorConfig, observations: ObservationStore) -> Self {
        let definition = ServiceDefinition::gateway(config);
        let generation = observations.begin_start();
        let instance = match ManagedInstance::spawn(&definition) {
            Ok(instance) => instance,
            Err(error) => {
                let message = format!("Gateway process failed to start: {error:#}");
                observations.mark_spawn_failed(generation, &message);
                error!(%error, "Gateway process failed to start");
                return Self {
                    handles: Vec::new(),
                };
            }
        };
        let identity = instance.identity().clone();
        observations.mark_running(generation, identity.pid, &identity.instance_id);

        let monitor_store = observations.clone();
        let monitor = tokio::spawn(async move {
            let mut instance = instance;
            let status = instance
                .wait()
                .await
                .map(|status| status.to_string())
                .unwrap_or_else(|error| format!("wait failed: {error:#}"));
            monitor_store.process_exited(generation, &status);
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
                    generation,
                    report.result,
                    report.failure_category,
                    report.checked_at,
                );
                let next_interval = if health_store.is_healthy(generation) {
                    health.interval
                } else {
                    health.startup_interval
                };
                tokio::time::sleep(next_interval).await;
            }
        });

        let stale_after = definition.health.stale_after;
        let stale_interval = stale_after
            .checked_div(5)
            .unwrap_or(Duration::from_secs(1))
            .min(Duration::from_secs(1))
            .max(Duration::from_millis(10));
        let stale_store = observations;
        let stale_task = tokio::spawn(async move {
            let mut ticker = tokio::time::interval(stale_interval);
            ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            loop {
                ticker.tick().await;
                stale_store.mark_stale(generation, stale_after);
            }
        });

        Self {
            handles: vec![monitor, health_task, stale_task],
        }
    }
}

impl Drop for RuntimeTasks {
    fn drop(&mut self) {
        for handle in &self.handles {
            handle.abort();
        }
    }
}
