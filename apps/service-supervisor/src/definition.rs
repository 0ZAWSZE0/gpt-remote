use crate::config::SupervisorConfig;
use crate::operations_contract::{
    HOST_AGENT_SERVICE_IDENTITY, HostAgentConfiguration, RestartPolicy, ServiceId,
};
use crate::persistence::ServiceConfiguration;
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
    pub management: Option<ManagementEndpointSpec>,
}

#[derive(Clone, Debug)]
pub struct LaunchSpec {
    pub program: PathBuf,
    pub arguments: Vec<OsString>,
    pub environment: Vec<(OsString, OsString)>,
}

#[derive(Clone, Debug)]
pub struct ManagementEndpointSpec {
    pub health_url: String,
    pub app_server_url: String,
    pub app_server_operations_url: String,
    pub token: String,
    pub expected_service: String,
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
            management: None,
        }
    }

    pub fn host_agent(
        config: &SupervisorConfig,
        management_port: u16,
        management_token: &str,
    ) -> Self {
        let host_agent = &config.host_agent;
        let gateway_url = format!("ws://127.0.0.1:{}/ws/host", config.gateway.port);
        let mut environment = vec![
            (
                OsString::from("GPT_REMOTE_GATEWAY_URL"),
                OsString::from(gateway_url),
            ),
            (
                OsString::from("GPT_REMOTE_AGENT_DATA_DIR"),
                host_agent.data_dir.clone().into_os_string(),
            ),
            (
                OsString::from("GPT_REMOTE_CODEX_PATH"),
                host_agent.codex_path.clone().into_os_string(),
            ),
            (
                OsString::from("GPT_REMOTE_MANAGEMENT_PORT"),
                OsString::from(management_port.to_string()),
            ),
            (
                OsString::from("GPT_REMOTE_MANAGEMENT_TOKEN"),
                OsString::from(management_token),
            ),
            (
                OsString::from("GPT_REMOTE_APP_SERVER_RESTART_TIMEOUT_MS"),
                OsString::from(
                    config
                        .host_agent
                        .app_server_restart_timeout
                        .as_millis()
                        .to_string(),
                ),
            ),
        ];
        if let Some(display_name) = &host_agent.display_name {
            environment.push((
                OsString::from("GPT_REMOTE_HOST_NAME"),
                OsString::from(display_name),
            ));
        }
        Self {
            service_id: ServiceId::HostAgent,
            parent_service_id: None,
            restart_policy: RestartPolicy { automatic: true },
            launch: LaunchSpec {
                program: host_agent.program.clone(),
                arguments: host_agent.arguments.clone(),
                environment,
            },
            health: HealthCheckSpec {
                url: format!("http://127.0.0.1:{management_port}/v1/health"),
                expected_service: HOST_AGENT_SERVICE_IDENTITY.to_string(),
                startup_interval: config.health.startup_interval,
                interval: config.health.interval,
                timeout: config.health.timeout,
                stale_after: config.health.stale_after,
            },
            management: Some(ManagementEndpointSpec {
                health_url: format!("http://127.0.0.1:{management_port}/v1/health"),
                app_server_url: format!("http://127.0.0.1:{management_port}/v1/app-server"),
                app_server_operations_url: format!(
                    "http://127.0.0.1:{management_port}/v1/app-server/operations"
                ),
                token: management_token.to_string(),
                expected_service: HOST_AGENT_SERVICE_IDENTITY.to_string(),
            }),
        }
    }

    pub fn observed_app_server() -> Self {
        Self {
            service_id: ServiceId::CodexAppServer,
            parent_service_id: Some(ServiceId::HostAgent),
            restart_policy: RestartPolicy { automatic: false },
            launch: LaunchSpec {
                program: PathBuf::new(),
                arguments: Vec::new(),
                environment: Vec::new(),
            },
            health: HealthCheckSpec {
                url: String::new(),
                expected_service: String::new(),
                startup_interval: Duration::from_secs(1),
                interval: Duration::from_secs(1),
                timeout: Duration::from_secs(1),
                stale_after: Duration::from_secs(1),
            },
            management: None,
        }
    }

    pub fn apply_configuration(
        &self,
        configuration: &ServiceConfiguration,
        active_gateway_port: Option<u16>,
    ) -> anyhow::Result<Self> {
        let mut effective = self.clone();
        match (self.service_id, configuration) {
            (ServiceId::Gateway, ServiceConfiguration::Gateway(configuration)) => {
                effective
                    .launch
                    .set_environment("GPT_REMOTE_PORT", configuration.port.to_string());
                effective
                    .launch
                    .set_environment("GPT_REMOTE_DATA_DIR", configuration.data_directory.clone());
                effective.health.url =
                    format!("http://127.0.0.1:{}/api/health", configuration.port);
            }
            (ServiceId::HostAgent, ServiceConfiguration::HostAgent(configuration)) => {
                let gateway_port = active_gateway_port
                    .ok_or_else(|| anyhow::anyhow!("active Gateway port is unavailable"))?;
                apply_host_agent_configuration(&mut effective, configuration, gateway_port);
            }
            _ => anyhow::bail!("configuration does not match the Managed Service"),
        }
        Ok(effective)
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

impl LaunchSpec {
    fn set_environment(&mut self, name: &str, value: impl Into<OsString>) {
        let name = OsString::from(name);
        let value = value.into();
        if let Some((_, existing)) = self
            .environment
            .iter_mut()
            .find(|(candidate, _)| candidate == &name)
        {
            *existing = value;
        } else {
            self.environment.push((name, value));
        }
    }
}

fn apply_host_agent_configuration(
    definition: &mut ServiceDefinition,
    configuration: &HostAgentConfiguration,
    gateway_port: u16,
) {
    definition.launch.set_environment(
        "GPT_REMOTE_GATEWAY_URL",
        format!("ws://127.0.0.1:{gateway_port}/ws/host"),
    );
    definition.launch.set_environment(
        "GPT_REMOTE_CODEX_PATH",
        configuration.codex_cli_path.clone(),
    );
    definition
        .launch
        .set_environment("GPT_REMOTE_HOST_NAME", configuration.display_name.clone());
}
