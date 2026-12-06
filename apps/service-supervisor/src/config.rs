use anyhow::{Context, Result, bail};
use directories::BaseDirs;
use std::env;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::Duration;

const DEFAULT_HEALTH_INTERVAL: Duration = Duration::from_secs(5);
const DEFAULT_HEALTH_TIMEOUT: Duration = Duration::from_secs(3);
const DEFAULT_HEALTH_STALE_AFTER: Duration = Duration::from_secs(15);
const DEFAULT_START_TIMEOUT: Duration = Duration::from_secs(60);
const DEFAULT_STOP_TIMEOUT: Duration = Duration::from_secs(15);
const DEFAULT_RECOVERY_WINDOW: Duration = Duration::from_secs(10 * 60);
const DEFAULT_RECOVERY_HEALTHY_RESET: Duration = Duration::from_secs(10 * 60);

#[derive(Clone, Debug)]
pub struct SupervisorConfig {
    pub runtime_dir: PathBuf,
    pub data_dir: PathBuf,
    pub supervisor_log_path: PathBuf,
    pub gateway: GatewayConfig,
    pub host_agent: HostAgentConfig,
    pub health: HealthCheckConfig,
    pub recovery: RecoveryConfig,
}

#[derive(Clone, Debug)]
pub struct RecoveryConfig {
    pub delays: [Duration; 3],
    pub window: Duration,
    pub healthy_reset: Duration,
}

#[derive(Clone, Debug)]
pub struct GatewayConfig {
    pub node_program: PathBuf,
    pub entrypoint: PathBuf,
    pub password_admin_entrypoint: PathBuf,
    pub data_dir: PathBuf,
    pub web_dist_dir: PathBuf,
    pub host: String,
    pub port: u16,
    pub start_timeout: Duration,
    pub stop_timeout: Duration,
}

#[derive(Clone, Debug)]
pub struct HostAgentConfig {
    pub program: PathBuf,
    pub arguments: Vec<OsString>,
    pub data_dir: PathBuf,
    pub codex_path: PathBuf,
    pub display_name: Option<String>,
    pub management_port: Option<u16>,
    pub start_timeout: Duration,
    pub stop_timeout: Duration,
    pub app_server_restart_timeout: Duration,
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
        let runtime_override = env_path("GPT_REMOTE_OPERATIONS_RUNTIME_DIR");
        let runtime_dir = runtime_override
            .clone()
            .unwrap_or_else(|| data_root.join("run"));
        let operations_data_dir = env_path("GPT_REMOTE_OPERATIONS_DATA_DIR").unwrap_or_else(|| {
            if runtime_override.is_some() {
                runtime_dir.join("data")
            } else {
                data_root.join("data")
            }
        });
        let install_root = env_path("GPT_REMOTE_OPERATIONS_INSTALL_ROOT")
            .or_else(|| {
                env::current_exe()
                    .ok()
                    .and_then(|path| path.parent().map(PathBuf::from))
            })
            .context("could not determine the installed Supervisor directory")?;
        let node_program = env_path("GPT_REMOTE_OPERATIONS_NODE")
            .unwrap_or_else(|| install_root.join("node").join("node.exe"));
        let entrypoint = env_path("GPT_REMOTE_OPERATIONS_GATEWAY_ENTRYPOINT")
            .unwrap_or_else(|| install_root.join("gateway").join("dist").join("index.js"));
        let password_admin_entrypoint = env_path(
            "GPT_REMOTE_OPERATIONS_GATEWAY_PASSWORD_ADMIN_ENTRYPOINT",
        )
        .unwrap_or_else(|| {
            entrypoint
                .parent()
                .unwrap_or_else(|| Path::new("."))
                .join("cli")
                .join("password-admin.js")
        });
        let data_dir = env_path("GPT_REMOTE_OPERATIONS_GATEWAY_DATA_DIR")
            .unwrap_or_else(|| data_root.join("gateway-data"));
        let web_dist_dir = env_path("GPT_REMOTE_OPERATIONS_GATEWAY_WEB_DIST")
            .unwrap_or_else(|| install_root.join("web").join("dist"));
        let host_agent_program = env_path("GPT_REMOTE_OPERATIONS_HOST_AGENT_PROGRAM")
            .unwrap_or_else(|| {
                install_root
                    .join("host-agent")
                    .join("gpt-remote-host-agent.exe")
            });
        let host_agent_arguments = env_path("GPT_REMOTE_OPERATIONS_HOST_AGENT_ENTRYPOINT")
            .map(|entrypoint| vec![entrypoint.into_os_string()])
            .unwrap_or_default();
        let host_agent_data_dir = env_path("GPT_REMOTE_OPERATIONS_HOST_AGENT_DATA_DIR")
            .unwrap_or_else(|| data_root.join("host-agent-data"));
        let codex_path =
            env_path("GPT_REMOTE_OPERATIONS_CODEX_PATH").unwrap_or_else(|| PathBuf::from("codex"));
        let host_agent_display_name = optional_env("GPT_REMOTE_OPERATIONS_HOST_AGENT_NAME");
        let host_agent_management_port =
            optional_u16("GPT_REMOTE_OPERATIONS_HOST_AGENT_MANAGEMENT_PORT")?;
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
        let recovery = RecoveryConfig {
            delays: env_recovery_delays("GPT_REMOTE_OPERATIONS_RECOVERY_DELAYS_MS")?,
            window: env_duration(
                "GPT_REMOTE_OPERATIONS_RECOVERY_WINDOW_MS",
                DEFAULT_RECOVERY_WINDOW,
            )?,
            healthy_reset: env_duration(
                "GPT_REMOTE_OPERATIONS_RECOVERY_HEALTHY_RESET_MS",
                DEFAULT_RECOVERY_HEALTHY_RESET,
            )?,
        };
        if recovery.window < recovery.delays[2] {
            bail!("recovery window must not be shorter than the third retry delay");
        }

        let supervisor_log_path =
            env_path("GPT_REMOTE_OPERATIONS_SUPERVISOR_LOG").unwrap_or_else(|| {
                let log_root = if runtime_override.is_some() {
                    runtime_dir.join("logs")
                } else {
                    data_root.join("logs")
                };
                log_root.join("supervisor.log")
            });

        Ok(Self {
            runtime_dir,
            data_dir: operations_data_dir,
            supervisor_log_path,
            gateway: GatewayConfig {
                node_program,
                entrypoint,
                password_admin_entrypoint,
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
            host_agent: HostAgentConfig {
                program: host_agent_program,
                arguments: host_agent_arguments,
                data_dir: host_agent_data_dir,
                codex_path,
                display_name: host_agent_display_name,
                management_port: host_agent_management_port,
                start_timeout: env_duration(
                    "GPT_REMOTE_OPERATIONS_HOST_AGENT_START_TIMEOUT_MS",
                    DEFAULT_START_TIMEOUT,
                )?,
                stop_timeout: env_duration(
                    "GPT_REMOTE_OPERATIONS_HOST_AGENT_STOP_TIMEOUT_MS",
                    DEFAULT_STOP_TIMEOUT,
                )?,
                app_server_restart_timeout: env_duration(
                    "GPT_REMOTE_OPERATIONS_APP_SERVER_RESTART_TIMEOUT_MS",
                    DEFAULT_STOP_TIMEOUT,
                )?,
            },
            health,
            recovery,
        })
    }
}

fn env_recovery_delays(name: &str) -> Result<[Duration; 3]> {
    let Some(value) = env::var(name).ok() else {
        return Ok([
            Duration::from_secs(5),
            Duration::from_secs(15),
            Duration::from_secs(30),
        ]);
    };
    let values = value
        .split(',')
        .map(str::trim)
        .map(|part| part.parse::<u64>())
        .collect::<Result<Vec<_>, _>>()
        .with_context(|| format!("{name} must contain three positive millisecond values"))?;
    if values.len() != 3 || values.contains(&0) {
        bail!("{name} must contain exactly three positive millisecond values");
    }
    Ok([
        Duration::from_millis(values[0]),
        Duration::from_millis(values[1]),
        Duration::from_millis(values[2]),
    ])
}

fn env_path(name: &str) -> Option<PathBuf> {
    env::var_os(name)
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
}

fn env_u16(name: &str) -> Option<u16> {
    env::var(name).ok()?.trim().parse().ok()
}

fn optional_env(name: &str) -> Option<String> {
    env::var(name).ok().filter(|value| !value.trim().is_empty())
}

fn optional_u16(name: &str) -> Result<Option<u16>> {
    let Some(value) = optional_env(name) else {
        return Ok(None);
    };
    let port = value
        .parse::<u16>()
        .with_context(|| format!("{name} must be a valid u16 port"))?;
    if port == 0 {
        bail!("{name} must be greater than zero");
    }
    Ok(Some(port))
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
