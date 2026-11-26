use anyhow::{Context, Result, bail};
use directories::BaseDirs;
use std::env;
use std::path::PathBuf;
use std::time::Duration;

const DEFAULT_HEALTH_INTERVAL: Duration = Duration::from_secs(5);
const DEFAULT_HEALTH_TIMEOUT: Duration = Duration::from_secs(3);
const DEFAULT_HEALTH_STALE_AFTER: Duration = Duration::from_secs(15);
const DEFAULT_START_TIMEOUT: Duration = Duration::from_secs(60);
const DEFAULT_STOP_TIMEOUT: Duration = Duration::from_secs(15);

#[derive(Clone, Debug)]
pub struct SupervisorConfig {
    pub runtime_dir: PathBuf,
    pub gateway: GatewayConfig,
    pub health: HealthCheckConfig,
}

#[derive(Clone, Debug)]
pub struct GatewayConfig {
    pub node_program: PathBuf,
    pub entrypoint: PathBuf,
    pub data_dir: PathBuf,
    pub web_dist_dir: PathBuf,
    pub host: String,
    pub port: u16,
    pub start_timeout: Duration,
    pub stop_timeout: Duration,
}

#[derive(Clone, Debug)]
pub struct HealthCheckConfig {
    pub startup_interval: Duration,
    pub interval: Duration,
    pub timeout: Duration,
    pub stale_after: Duration,
}

impl SupervisorConfig {
    pub fn load() -> Result<Self> {
        let local_app_data = env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .or_else(|| {
                BaseDirs::new().map(|directories| directories.data_local_dir().to_path_buf())
            })
            .context("could not determine the current user's local application data")?;
        let data_root = local_app_data.join("GPT Remote Operations");
        let runtime_dir =
            env_path("GPT_REMOTE_OPERATIONS_RUNTIME_DIR").unwrap_or_else(|| data_root.join("run"));
        let install_root = env_path("GPT_REMOTE_OPERATIONS_INSTALL_ROOT")
            .or_else(|| {
                env::current_exe()
                    .ok()
                    .and_then(|path| path.parent().map(PathBuf::from))
            })
            .context("could not determine the installed Supervisor directory")?;
        let node_program =
            env_path("GPT_REMOTE_OPERATIONS_NODE").unwrap_or_else(|| PathBuf::from("node"));
        let entrypoint = env_path("GPT_REMOTE_OPERATIONS_GATEWAY_ENTRYPOINT")
            .unwrap_or_else(|| install_root.join("gateway").join("dist").join("index.js"));
        let data_dir = env_path("GPT_REMOTE_OPERATIONS_GATEWAY_DATA_DIR")
            .unwrap_or_else(|| data_root.join("gateway-data"));
        let web_dist_dir = env_path("GPT_REMOTE_OPERATIONS_GATEWAY_WEB_DIST")
            .unwrap_or_else(|| install_root.join("web").join("dist"));
        let port = env_u16("GPT_REMOTE_OPERATIONS_GATEWAY_PORT").unwrap_or(8787);
        let interval = env_duration(
            "GPT_REMOTE_OPERATIONS_HEALTH_INTERVAL_MS",
            DEFAULT_HEALTH_INTERVAL,
        )?;
        let startup_interval = env_duration(
            "GPT_REMOTE_OPERATIONS_HEALTH_STARTUP_INTERVAL_MS",
            interval.min(Duration::from_secs(2)),
        )?;
        let stale_default =
            DEFAULT_HEALTH_STALE_AFTER.max(interval.saturating_mul(2) + Duration::from_secs(2));
        let health = HealthCheckConfig {
            startup_interval,
            interval,
            timeout: env_duration(
                "GPT_REMOTE_OPERATIONS_HEALTH_TIMEOUT_MS",
                DEFAULT_HEALTH_TIMEOUT,
            )?,
            stale_after: env_duration("GPT_REMOTE_OPERATIONS_HEALTH_STALE_MS", stale_default)?,
        };
        if health.stale_after < health.interval {
            bail!("health stale threshold must not be shorter than the steady probe interval");
        }

        Ok(Self {
            runtime_dir,
            gateway: GatewayConfig {
                node_program,
                entrypoint,
                data_dir,
                web_dist_dir,
                host: "0.0.0.0".to_string(),
                port,
                start_timeout: env_duration(
                    "GPT_REMOTE_OPERATIONS_START_TIMEOUT_MS",
                    DEFAULT_START_TIMEOUT,
                )?,
                stop_timeout: env_duration(
                    "GPT_REMOTE_OPERATIONS_STOP_TIMEOUT_MS",
                    DEFAULT_STOP_TIMEOUT,
                )?,
            },
            health,
        })
    }
}

fn env_path(name: &str) -> Option<PathBuf> {
    env::var_os(name)
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
}

fn env_u16(name: &str) -> Option<u16> {
    env::var(name).ok()?.trim().parse().ok()
}

fn env_duration(name: &str, fallback: Duration) -> Result<Duration> {
    let Some(value) = env::var(name).ok() else {
        return Ok(fallback);
    };
    let milliseconds = value
        .trim()
        .parse::<u64>()
        .with_context(|| format!("{name} must be a positive integer number of milliseconds"))?;
    if milliseconds == 0 {
        bail!("{name} must be greater than zero");
    }
    Ok(Duration::from_millis(milliseconds))
}
