use anyhow::{Context, Result, bail};
use directories::ProjectDirs;
use std::env;
use std::path::PathBuf;
use std::time::Duration;
use uuid::Uuid;

const DEFAULT_APP_SERVER_RESTART_TIMEOUT: Duration = Duration::from_secs(15);

#[derive(Clone)]
pub struct AgentConfig {
    pub gateway_url: String,
    pub data_dir: PathBuf,
    pub codex_command: String,
    pub host_name: String,
    pub instance_id: String,
    pub management: Option<ManagementConfig>,
}

#[derive(Clone)]
pub struct ManagementConfig {
    pub port: u16,
    pub token: String,
    pub app_server_restart_timeout: Duration,
}

impl AgentConfig {
    pub fn load() -> Result<Self> {
        let data_dir = match env::var_os("GPT_REMOTE_AGENT_DATA_DIR") {
            Some(value) => PathBuf::from(value),
            None => ProjectDirs::from("cc", "gpt-remote", "gpt-remote-host")
                .context("could not determine application data directory")?
                .data_local_dir()
                .to_path_buf(),
        };
        let host_name = env::var("GPT_REMOTE_HOST_NAME")
            .ok()
            .filter(|value| !value.trim().is_empty())
            .or_else(|| {
                hostname::get()
                    .ok()
                    .and_then(|value| value.into_string().ok())
            })
            .unwrap_or_else(|| "Codex Host".to_string());

        let management_port = optional_env("GPT_REMOTE_MANAGEMENT_PORT");
        let management_token = optional_env("GPT_REMOTE_MANAGEMENT_TOKEN");
        let management = match (management_port, management_token) {
            (None, None) => None,
            (Some(port), Some(token)) => {
                let port = port
                    .parse::<u16>()
                    .context("GPT_REMOTE_MANAGEMENT_PORT must be a u16")?;
                if token.len() < 32 {
                    bail!("GPT_REMOTE_MANAGEMENT_TOKEN must contain at least 32 characters");
                }
                Some(ManagementConfig {
                    port,
                    token,
                    app_server_restart_timeout: env_duration(
                        "GPT_REMOTE_APP_SERVER_RESTART_TIMEOUT_MS",
                        DEFAULT_APP_SERVER_RESTART_TIMEOUT,
                    )?,
                })
            }
            _ => bail!(
                "GPT_REMOTE_MANAGEMENT_PORT and GPT_REMOTE_MANAGEMENT_TOKEN must be provided together"
            ),
        };

        Ok(Self {
            gateway_url: env::var("GPT_REMOTE_GATEWAY_URL")
                .unwrap_or_else(|_| "ws://127.0.0.1:8787/ws/host".to_string()),
            data_dir,
            codex_command: env::var("GPT_REMOTE_CODEX_PATH")
                .unwrap_or_else(|_| "codex".to_string()),
            host_name,
            instance_id: env::var("GPT_REMOTE_INSTANCE_ID")
                .ok()
                .filter(|value| !value.is_empty())
                .unwrap_or_else(|| Uuid::new_v4().to_string()),
            management,
        })
    }
}

impl std::fmt::Debug for AgentConfig {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("AgentConfig")
            .field("gateway_url", &self.gateway_url)
            .field("data_dir", &self.data_dir)
            .field("codex_command", &self.codex_command)
            .field("host_name", &self.host_name)
            .field("instance_id", &self.instance_id)
            .field(
                "management",
                &self.management.as_ref().map(|management| management.port),
            )
            .finish()
    }
}

fn optional_env(name: &str) -> Option<String> {
    env::var(name).ok().filter(|value| !value.trim().is_empty())
}

fn env_duration(name: &str, fallback: Duration) -> Result<Duration> {
    let Some(value) = optional_env(name) else {
        return Ok(fallback);
    };
    let milliseconds = value
        .parse::<u64>()
        .with_context(|| format!("{name} must be a positive integer number of milliseconds"))?;
    if milliseconds == 0 {
        bail!("{name} must be greater than zero");
    }
    Ok(Duration::from_millis(milliseconds))
}
