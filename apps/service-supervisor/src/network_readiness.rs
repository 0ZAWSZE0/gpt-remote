use crate::observation::ObservationStore;
use crate::operations_contract::{
    NetworkReadinessCheckStatus, NetworkReadinessInput, NetworkReadinessOverall,
    NetworkReadinessReport, NetworkReadinessState, ServiceId,
};
use crate::persistence::StateStore;
use crate::redaction::{redact_json, redact_text};
use anyhow::Result;
use chrono::DateTime;
use futures_util::future::BoxFuture;
use std::collections::HashSet;
use std::env;
use std::net::Ipv4Addr;
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncReadExt};
use tokio::sync::Mutex;

pub const PREFLIGHT_SCHEMA_VERSION: u16 = 1;
const PREFLIGHT_TIMEOUT: Duration = Duration::from_secs(30);
const MAX_PREFLIGHT_OUTPUT_BYTES: usize = 256 * 1024;
const MAX_STDERR_BYTES: usize = 64 * 1024;

#[derive(Clone, Debug)]
pub struct NetworkReadinessError {
    pub code: &'static str,
    pub message: String,
    pub remediation: &'static str,
    pub unavailable: bool,
}

impl NetworkReadinessError {
    fn invalid_address(message: impl Into<String>) -> Self {
        Self {
            code: "invalid_configuration",
            message: message.into(),
            remediation: "Set an explicit RFC1918 LAN address in Settings before running Network Readiness.",
            unavailable: false,
        }
    }

    fn preflight(message: impl Into<String>) -> Self {
        Self {
            code: "network_preflight_unavailable",
            message: message.into(),
            remediation: "Rerun the read-only check; if it persists, inspect the Supervisor log and the installed preflight script.",
            unavailable: true,
        }
    }

    fn internal(message: impl Into<String>) -> Self {
        Self {
            code: "network_preflight_unavailable",
            message: message.into(),
            remediation: "Restart the Service Supervisor and retry the read-only check.",
            unavailable: true,
        }
    }
}

pub trait PreflightPort: Send + Sync {
    fn check(
        &self,
        input: NetworkReadinessInput,
    ) -> BoxFuture<'static, Result<NetworkReadinessReport, NetworkReadinessError>>;
}

#[derive(Clone)]
pub struct PowerShellPreflight {
    script: PathBuf,
    powershell: PathBuf,
}

enum BoundedOutputError {
    Io {
        operation: String,
        source: std::io::Error,
    },
    Exceeded {
        stream: &'static str,
    },
}

impl BoundedOutputError {
    fn into_preflight_error(self) -> NetworkReadinessError {
        match self {
            Self::Io { operation, source } => NetworkReadinessError::preflight(format!(
                "Network Readiness preflight could not {operation}: {source}"
            )),
            Self::Exceeded { stream } => NetworkReadinessError::preflight(format!(
                "Network Readiness preflight {stream} output exceeded the bounded response limit."
            )),
        }
    }
}

async fn read_bounded<R>(
    mut reader: R,
    limit: usize,
    stream: &'static str,
) -> Result<Vec<u8>, BoundedOutputError>
where
    R: AsyncRead + Unpin,
{
    let mut output = Vec::with_capacity(limit.min(16 * 1024));
    let mut buffer = [0_u8; 8 * 1024];
    loop {
        let read = reader
            .read(&mut buffer)
            .await
            .map_err(|source| BoundedOutputError::Io {
                operation: format!("read {stream}"),
                source,
            })?;
        if read == 0 {
            return Ok(output);
        }
        if output.len().saturating_add(read) > limit {
            return Err(BoundedOutputError::Exceeded { stream });
        }
        output.extend_from_slice(&buffer[..read]);
    }
}

impl PowerShellPreflight {
    pub fn production() -> Self {
        let install_root = env::current_exe()
            .ok()
            .and_then(|path| path.parent().map(PathBuf::from))
            .unwrap_or_default();
        let script = env::var_os("GPT_REMOTE_OPERATIONS_PREFLIGHT_SCRIPT")
            .filter(|value| !value.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| install_root.join("scripts").join("Test-LanReadiness.ps1"));
        Self {
            script,
            powershell: PathBuf::from("powershell.exe"),
        }
    }

    pub fn new(script: PathBuf) -> Self {
        Self {
            script,
            powershell: PathBuf::from("powershell.exe"),
        }
    }

    async fn run_fixed(
        &self,
        input: NetworkReadinessInput,
    ) -> Result<NetworkReadinessReport, NetworkReadinessError> {
        if !self.script.is_absolute() || !self.script.is_file() {
            return Err(NetworkReadinessError::preflight(
                "The installed Network Readiness preflight script is unavailable.",
            ));
        }
        let mut command = tokio::process::Command::new(&self.powershell);
        command
            .arg("-NoProfile")
            .arg("-NonInteractive")
            .arg("-ExecutionPolicy")
            .arg("Bypass")
            .arg("-File")
            .arg(&self.script)
            .arg("-LanAddress")
            .arg(&input.lan_address)
            .arg("-Port")
            .arg(input.gateway_port.to_string())
            .arg("-TimeoutSeconds")
            .arg("3")
            .arg("-OutputFormat")
            .arg("Json")
            .kill_on_drop(true)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());

        #[cfg(windows)]
        command.creation_flags(windows_sys::Win32::System::Threading::CREATE_NO_WINDOW);

        let mut child = command.spawn().map_err(|error| {
            NetworkReadinessError::preflight(format!(
                "Network Readiness preflight could not start: {error}"
            ))
        })?;
        let stdout = child.stdout.take().ok_or_else(|| {
            NetworkReadinessError::preflight(
                "Network Readiness preflight stdout pipe is unavailable.",
            )
        })?;
        let stderr = child.stderr.take().ok_or_else(|| {
            NetworkReadinessError::preflight(
                "Network Readiness preflight stderr pipe is unavailable.",
            )
        })?;

        let read_result = tokio::time::timeout(PREFLIGHT_TIMEOUT, async {
            let (stdout, stderr, _) = tokio::try_join!(
                read_bounded(stdout, MAX_PREFLIGHT_OUTPUT_BYTES, "stdout"),
                read_bounded(stderr, MAX_STDERR_BYTES, "stderr"),
                async {
                    child.wait().await.map_err(|source| BoundedOutputError::Io {
                        operation: "wait for process completion".to_string(),
                        source,
                    })
                }
            )?;
            Ok::<_, BoundedOutputError>((stdout, stderr))
        })
        .await;

        let (stdout, stderr) = match read_result {
            Ok(Ok(output)) => output,
            Ok(Err(error)) => {
                let _ = child.kill().await;
                let _ = child.wait().await;
                return Err(error.into_preflight_error());
            }
            Err(_) => {
                let _ = child.kill().await;
                let _ = child.wait().await;
                return Err(NetworkReadinessError::preflight(
                    "Network Readiness preflight timed out.",
                ));
            }
        };
        let stdout = String::from_utf8(stdout).map_err(|_| {
            NetworkReadinessError::preflight(
                "Network Readiness preflight returned non-UTF-8 output.",
            )
        })?;
        let report = serde_json::from_str::<NetworkReadinessReport>(&stdout).map_err(|error| {
            let stderr = String::from_utf8_lossy(&stderr);
            let detail = stderr.lines().next().unwrap_or("no structured result");
            NetworkReadinessError::preflight(format!(
                "Network Readiness preflight returned an invalid structured report: {error}; {detail}"
            ))
        })?;
        normalize_and_validate_report(report, input)
    }
}

impl PreflightPort for PowerShellPreflight {
    fn check(
        &self,
        input: NetworkReadinessInput,
    ) -> BoxFuture<'static, Result<NetworkReadinessReport, NetworkReadinessError>> {
        let preflight = self.clone();
        Box::pin(async move { preflight.run_fixed(input).await })
    }
}

#[derive(Clone)]
pub struct NetworkReadinessRuntime {
    state_store: StateStore,
    observations: ObservationStore,
    preflight: Arc<dyn PreflightPort>,
    gate: Arc<Mutex<()>>,
}

impl NetworkReadinessRuntime {
    pub fn new(
        state_store: StateStore,
        observations: ObservationStore,
        preflight: Arc<dyn PreflightPort>,
    ) -> Self {
        Self {
            state_store,
            observations,
            preflight,
            gate: Arc::new(Mutex::new(())),
        }
    }

    pub async fn check(&self) -> Result<NetworkReadinessState, NetworkReadinessError> {
        let _gate = self.gate.lock().await;
        let input = self.configured_input(true)?;
        let input_hash = readiness_input_hash(&input);
        let report = self
            .preflight
            .check(input.clone())
            .await
            .and_then(|report| normalize_and_validate_report(report, input))?;
        let state = self
            .observations
            .publish_network_readiness(&report, &input_hash)
            .map_err(|error| {
                NetworkReadinessError::internal(format!(
                    "Network Readiness result could not be persisted: {error:#}"
                ))
            })?;
        let _ = self.observations.record_network_readiness_audit(&state);
        Ok(state)
    }

    pub fn latest(&self) -> Result<NetworkReadinessState, NetworkReadinessError> {
        let input = self.configured_input(false)?;
        let hash = readiness_input_hash(&input);
        self.state_store
            .latest_network_readiness(&hash)
            .map_err(|error| {
                NetworkReadinessError::internal(format!(
                    "Network Readiness result could not be read: {error:#}"
                ))
            })
    }

    fn configured_input(
        &self,
        require_address: bool,
    ) -> Result<NetworkReadinessInput, NetworkReadinessError> {
        let settings = self
            .state_store
            .global_settings()
            .map_err(|error| {
                NetworkReadinessError::internal(format!(
                    "global settings could not be read: {error:#}"
                ))
            })?
            .settings;
        let lan_address = match settings.lan_address {
            Some(address) => {
                let parsed = address.parse::<Ipv4Addr>().map_err(|_| {
                    NetworkReadinessError::invalid_address(
                        "The configured LAN address is not a valid IPv4 address.",
                    )
                })?;
                if !parsed.is_private() {
                    return Err(NetworkReadinessError::invalid_address(
                        "The configured LAN address is not RFC1918 private.",
                    ));
                }
                address
            }
            None if require_address => {
                return Err(NetworkReadinessError::invalid_address(
                    "Network Readiness requires an explicitly configured RFC1918 LAN address.",
                ));
            }
            None => String::new(),
        };
        let configuration = self
            .state_store
            .configuration(ServiceId::Gateway, false)
            .map_err(|error| {
                NetworkReadinessError::internal(format!(
                    "Gateway configuration could not be read: {error:#}"
                ))
            })?;
        let revision = configuration
            .active
            .or(configuration.applied)
            .ok_or_else(|| {
                NetworkReadinessError::internal("Gateway configuration is unavailable.")
            })?;
        let gateway_port = revision
            .gateway
            .ok_or_else(|| {
                NetworkReadinessError::internal("Gateway port configuration is unavailable.")
            })?
            .port;
        Ok(NetworkReadinessInput {
            lan_address,
            gateway_port,
        })
    }
}

pub fn readiness_input_hash(input: &NetworkReadinessInput) -> String {
    fn fnv1a(bytes: &[u8], seed: u64) -> u64 {
        let mut hash = seed;
        for byte in bytes {
            hash ^= u64::from(*byte);
            hash = hash.wrapping_mul(0x100000001b3);
        }
        hash
    }
    let material = format!(
        "schema={PREFLIGHT_SCHEMA_VERSION}\nlan={}\nport={}",
        input.lan_address, input.gateway_port
    );
    let first = fnv1a(material.as_bytes(), 0xcbf29ce484222325);
    let second = fnv1a(material.as_bytes(), 0x84222325cbf29ce4);
    format!("{first:016x}{second:016x}")
}

fn normalize_and_validate_report(
    mut report: NetworkReadinessReport,
    expected: NetworkReadinessInput,
) -> Result<NetworkReadinessReport, NetworkReadinessError> {
    if report.schema_version != PREFLIGHT_SCHEMA_VERSION {
        return Err(NetworkReadinessError::preflight(
            "Network Readiness preflight schema version is unsupported.",
        ));
    }
    if DateTime::parse_from_rfc3339(&report.checked_at).is_err() {
        return Err(NetworkReadinessError::preflight(
            "Network Readiness preflight timestamp is invalid.",
        ));
    }
    if report.input != expected {
        return Err(NetworkReadinessError::preflight(
            "Network Readiness preflight input does not match the configured address and Gateway port.",
        ));
    }
    if report.checks.is_empty() || report.checks.len() > 32 {
        return Err(NetworkReadinessError::preflight(
            "Network Readiness preflight returned an invalid number of checks.",
        ));
    }
    let mut ids = HashSet::new();
    for check in &mut report.checks {
        if check.id.is_empty()
            || check.id.len() > 64
            || !check
                .id
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
            || !ids.insert(check.id.clone())
        {
            return Err(NetworkReadinessError::preflight(
                "Network Readiness preflight returned an invalid or duplicate check ID.",
            ));
        }
        check.summary = redact_text(&check.summary);
        if check.summary.len() > 1024 {
            return Err(NetworkReadinessError::preflight(
                "Network Readiness preflight check summary exceeded the response limit.",
            ));
        }
        redact_json(&mut check.evidence);
        if serde_json::to_vec(&check.evidence).map_or(true, |value| value.len() > 8192) {
            return Err(NetworkReadinessError::preflight(
                "Network Readiness preflight evidence exceeded the bounded summary limit.",
            ));
        }
        if check.next_actions.len() > 8 {
            return Err(NetworkReadinessError::preflight(
                "Network Readiness preflight returned too many remediation actions.",
            ));
        }
        if check.status == NetworkReadinessCheckStatus::Pass {
            if check.failure_category.is_some() {
                return Err(NetworkReadinessError::preflight(
                    "Network Readiness preflight returned a failure category for a passing check.",
                ));
            }
        } else {
            if check.failure_category.is_none() {
                return Err(NetworkReadinessError::preflight(
                    "Network Readiness preflight returned a non-pass check without a failure category.",
                ));
            }
            if check.next_actions.is_empty() {
                return Err(NetworkReadinessError::preflight(
                    "Network Readiness preflight returned a non-pass check without a remediation action.",
                ));
            }
        }
        for action in &mut check.next_actions {
            action.action_id = redact_text(&action.action_id);
            action.text = redact_text(&action.text);
            action.command = action.command.as_deref().map(redact_text);
            if action.action_id.is_empty()
                || action.action_id.len() > 64
                || action.text.is_empty()
                || action.text.len() > 1024
                || action
                    .command
                    .as_ref()
                    .is_some_and(|command| command.len() > 1024)
            {
                return Err(NetworkReadinessError::preflight(
                    "Network Readiness preflight returned an invalid remediation action.",
                ));
            }
        }
    }
    let expected_overall = overall_from_checks(&report);
    if report.overall != expected_overall {
        return Err(NetworkReadinessError::preflight(
            "Network Readiness preflight overall state disagrees with its individual checks.",
        ));
    }
    Ok(report)
}

fn overall_from_checks(report: &NetworkReadinessReport) -> NetworkReadinessOverall {
    if report
        .checks
        .iter()
        .any(|check| check.status == NetworkReadinessCheckStatus::Fail)
    {
        NetworkReadinessOverall::Fail
    } else if report
        .checks
        .iter()
        .any(|check| check.status == NetworkReadinessCheckStatus::InsufficientPrivileges)
    {
        NetworkReadinessOverall::InsufficientPrivileges
    } else if report
        .checks
        .iter()
        .any(|check| check.status == NetworkReadinessCheckStatus::Partial)
    {
        NetworkReadinessOverall::Partial
    } else {
        NetworkReadinessOverall::Pass
    }
}
