use anyhow::{Context, Result};
use directories::ProjectDirs;
use std::env;
use std::path::PathBuf;

#[derive(Clone, Debug)]
pub struct AgentConfig {
    pub gateway_url: String,
    pub data_dir: PathBuf,
    pub codex_command: String,
    pub host_name: String,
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

        Ok(Self {
            gateway_url: env::var("GPT_REMOTE_GATEWAY_URL")
                .unwrap_or_else(|_| "ws://127.0.0.1:8787/ws/host".to_string()),
            data_dir,
            codex_command: env::var("GPT_REMOTE_CODEX_PATH")
                .unwrap_or_else(|_| "codex".to_string()),
            host_name,
        })
    }
}
