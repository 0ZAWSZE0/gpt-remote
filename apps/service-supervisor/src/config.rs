use anyhow::{Context, Result};
use directories::BaseDirs;
use std::env;
use std::path::PathBuf;

#[derive(Clone, Debug)]
pub struct SupervisorConfig {
    pub runtime_dir: PathBuf,
}

impl SupervisorConfig {
    pub fn load() -> Result<Self> {
        let runtime_dir = if let Some(value) = env::var_os("GPT_REMOTE_OPERATIONS_RUNTIME_DIR") {
            PathBuf::from(value)
        } else {
            let local_app_data = env::var_os("LOCALAPPDATA")
                .map(PathBuf::from)
                .or_else(|| {
                    BaseDirs::new().map(|directories| directories.data_local_dir().to_path_buf())
                })
                .context("could not determine the current user's local application data")?;
            local_app_data.join("GPT Remote Operations").join("run")
        };

        Ok(Self { runtime_dir })
    }
}
