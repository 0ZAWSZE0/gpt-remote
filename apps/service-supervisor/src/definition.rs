use crate::config::SupervisorConfig;
use crate::operations_contract::{RestartPolicy, ServiceId};
use std::ffi::OsString;
use std::path::PathBuf;
use std::time::Duration;
use tokio::process::Command;

pub const GATEWAY_HEALTH_SERVICE_IDENTITY: &str = "gpt-remote-gateway";

#[derive(Clone, Debug)]
pub struct ServiceDefinition {
    pub service_id: ServiceId,
    pub parent_service_id: Option<ServiceId>,
    pub restart_policy: RestartPolicy,
    pub launch: LaunchSpec,
    pub health: HealthCheckSpec,
}

#[derive(Clone, Debug)]
pub struct LaunchSpec {
    pub program: PathBuf,
    pub arguments: Vec<OsString>,
    pub environment: Vec<(OsString, OsString)>,
}

#[derive(Clone, Debug)]
pub struct HealthCheckSpec {
    pub url: String,
    pub expected_service: String,
    pub startup_interval: Duration,
    pub interval: Duration,
    pub timeout: Duration,
    pub stale_after: Duration,
}

impl ServiceDefinition {
    pub fn gateway(config: &SupervisorConfig) -> Self {
        let gateway = &config.gateway;
        Self {
            service_id: ServiceId::Gateway,
            parent_service_id: None,
            restart_policy: RestartPolicy { automatic: true },
            launch: LaunchSpec {
                program: gateway.node_program.clone(),
                arguments: vec![gateway.entrypoint.clone().into_os_string()],
                environment: vec![
                    (
                        OsString::from("GPT_REMOTE_HOST"),
                        OsString::from(&gateway.host),
                    ),
                    (
                        OsString::from("GPT_REMOTE_PORT"),
                        OsString::from(gateway.port.to_string()),
                    ),
                    (
                        OsString::from("GPT_REMOTE_DATA_DIR"),
                        gateway.data_dir.clone().into_os_string(),
                    ),
                    (
                        OsString::from("GPT_REMOTE_WEB_DIST"),
                        gateway.web_dist_dir.clone().into_os_string(),
                    ),
                    (OsString::from("NODE_ENV"), OsString::from("production")),
                ],
            },
            health: HealthCheckSpec {
                url: format!("http://127.0.0.1:{}/api/health", gateway.port),
                expected_service: GATEWAY_HEALTH_SERVICE_IDENTITY.to_string(),
                startup_interval: config.health.startup_interval,
                interval: config.health.interval,
                timeout: config.health.timeout,
                stale_after: config.health.stale_after,
            },
        }
    }

    pub fn command(&self) -> Command {
        let mut command = Command::new(&self.launch.program);
        command.args(&self.launch.arguments);
        command.envs(
            self.launch
                .environment
                .iter()
                .map(|(name, value)| (name, value)),
        );
        command.kill_on_drop(true);
        command
    }
}
