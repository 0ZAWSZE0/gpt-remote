// Generated from openapi.json and websocket.schema.json.
// Run: pnpm --filter @gpt-remote/operations-protocol generate
// Do not edit by hand.

pub const PROTOCOL_VERSION: &str = "1.0.0";
pub const PROTOCOL_MAJOR: u16 = 1;
pub const PROTOCOL_MAJOR_HEADER: &str = "x-operations-protocol-major";
pub const SESSION_PATH: &str = "/v1/session";
pub const SERVICES_PATH: &str = "/v1/services";
pub const SERVICE_PATH_PREFIX: &str = "/v1/services/";
pub const OPERATION_PATH_PREFIX: &str = "/v1/operations/";
pub const EVENTS_PATH: &str = "/v1/events";
pub const SERVICE_CONFIGURATION_PATH_SUFFIX: &str = "/configuration";
pub const GLOBAL_SETTINGS_PATH: &str = "/v1/settings";
pub const GATEWAY_PASSWORD_PATH: &str = "/v1/gateway/password";
pub const NETWORK_READINESS_CHECK_PATH: &str = "/v1/network-readiness/check";
pub const NETWORK_READINESS_LATEST_PATH: &str = "/v1/network-readiness/latest";
pub const SERVICE_EVENTS_PATH_SUFFIX: &str = "/events";
pub const SERVICE_AUDIT_PATH_SUFFIX: &str = "/audit";
pub const SERVICE_LOGS_PATH_SUFFIX: &str = "/logs";
pub const HOST_AGENT_APP_SERVER_LOGS_PATH: &str = "/v1/app-server/logs";
pub const HOST_AGENT_HEALTH_PATH: &str = "/v1/health";
pub const HOST_AGENT_APP_SERVER_PATH: &str = "/v1/app-server";
pub const HOST_AGENT_APP_SERVER_OPERATIONS_PATH: &str = "/v1/app-server/operations";
pub const HOST_AGENT_APP_SERVER_OPERATION_PATH_PREFIX: &str = "/v1/app-server/operations/";
pub const HOST_AGENT_SERVICE_IDENTITY: &str = "gpt-remote-host-agent";
pub const ERROR_CODES: &[&str] = &[
    "confirmation_required",
    "force_stop_required",
    "invalid_configuration",
    "invalid_operation",
    "network_preflight_unavailable",
    "not_authorized",
    "operation_in_progress",
    "operation_not_supported",
    "protocol_incompatible",
    "rollback_unavailable",
    "service_not_found",
    "stale_operation",
    "supervisor_unavailable",
    "unmanaged_instance_present",
    "operation_not_found",
    "operation_terminal",
    "operation_too_late",
    "gateway_password_unavailable",
    "gateway_password_update_failed",
    "invalid_current_password",
    "invalid_password_payload",
    "password_too_short",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum ServiceId {
    #[serde(rename = "gateway")]
    Gateway,
    #[serde(rename = "host-agent")]
    HostAgent,
    #[serde(rename = "codex-app-server")]
    CodexAppServer,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum LifecycleState {
    #[serde(rename = "stopped")]
    Stopped,
    #[serde(rename = "starting")]
    Starting,
    #[serde(rename = "running")]
    Running,
    #[serde(rename = "stopping")]
    Stopping,
    #[serde(rename = "stop-timed-out")]
    StopTimedOut,
    #[serde(rename = "failed")]
    Failed,
    #[serde(rename = "unknown")]
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum HealthState {
    #[serde(rename = "healthy")]
    Healthy,
    #[serde(rename = "unhealthy")]
    Unhealthy,
    #[serde(rename = "unknown")]
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum DesiredState {
    #[serde(rename = "running")]
    Running,
    #[serde(rename = "stopped")]
    Stopped,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum GatewayConnectivity {
    #[serde(rename = "connected")]
    Connected,
    #[serde(rename = "disconnected")]
    Disconnected,
    #[serde(rename = "unknown")]
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum AppServerInitializationState {
    #[serde(rename = "not-started")]
    NotStarted,
    #[serde(rename = "initializing")]
    Initializing,
    #[serde(rename = "initialized")]
    Initialized,
    #[serde(rename = "failed")]
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum StackSummary {
    #[serde(rename = "healthy")]
    Healthy,
    #[serde(rename = "degraded")]
    Degraded,
    #[serde(rename = "unhealthy")]
    Unhealthy,
    #[serde(rename = "stopped")]
    Stopped,
    #[serde(rename = "unknown")]
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum FailureCategory {
    #[serde(rename = "gateway_unreachable")]
    GatewayUnreachable,
    #[serde(rename = "gateway_invalid_response")]
    GatewayInvalidResponse,
    #[serde(rename = "host_agent_invalid_response")]
    HostAgentInvalidResponse,
    #[serde(rename = "host_agent_unreachable")]
    HostAgentUnreachable,
    #[serde(rename = "host_agent_gateway_disconnected")]
    HostAgentGatewayDisconnected,
    #[serde(rename = "codex_cli_missing")]
    CodexCliMissing,
    #[serde(rename = "codex_not_authenticated")]
    CodexNotAuthenticated,
    #[serde(rename = "app_server_start_failed")]
    AppServerStartFailed,
    #[serde(rename = "app_server_crashed")]
    AppServerCrashed,
    #[serde(rename = "app_server_incompatible")]
    AppServerIncompatible,
    #[serde(rename = "configuration_invalid")]
    ConfigurationInvalid,
    #[serde(rename = "insufficient_privileges")]
    InsufficientPrivileges,
    #[serde(rename = "unknown_failure")]
    UnknownFailure,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum InstanceKind {
    #[serde(rename = "managed")]
    Managed,
    #[serde(rename = "unmanaged")]
    Unmanaged,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum OperationAction {
    #[serde(rename = "inspect")]
    Inspect,
    #[serde(rename = "start")]
    Start,
    #[serde(rename = "stop")]
    Stop,
    #[serde(rename = "restart")]
    Restart,
    #[serde(rename = "force-stop")]
    ForceStop,
    #[serde(rename = "rollback")]
    Rollback,
    #[serde(rename = "start-all")]
    StartAll,
    #[serde(rename = "stop-all")]
    StopAll,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum OperationStatus {
    #[serde(rename = "queued")]
    Queued,
    #[serde(rename = "running")]
    Running,
    #[serde(rename = "waiting-for-user-choice")]
    WaitingForUserChoice,
    #[serde(rename = "succeeded")]
    Succeeded,
    #[serde(rename = "failed")]
    Failed,
    #[serde(rename = "cancelled")]
    Cancelled,
    #[serde(rename = "stop-timed-out")]
    StopTimedOut,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum StackStepStatus {
    #[serde(rename = "pending")]
    Pending,
    #[serde(rename = "running")]
    Running,
    #[serde(rename = "succeeded")]
    Succeeded,
    #[serde(rename = "failed")]
    Failed,
    #[serde(rename = "skipped")]
    Skipped,
    #[serde(rename = "stop-timed-out")]
    StopTimedOut,
    #[serde(rename = "cancelled")]
    Cancelled,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum StackChoice {
    #[serde(rename = "force-stop")]
    ForceStop,
    #[serde(rename = "continue-without-gateway")]
    ContinueWithoutGateway,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum ConfigurationAttemptStatus {
    #[serde(rename = "awaiting-health")]
    AwaitingHealth,
    #[serde(rename = "succeeded")]
    Succeeded,
    #[serde(rename = "failed")]
    Failed,
    #[serde(rename = "interrupted")]
    Interrupted,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum AuditSeverity {
    #[serde(rename = "high")]
    High,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum AuditOutcome {
    #[serde(rename = "succeeded")]
    Succeeded,
    #[serde(rename = "failed")]
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum EventType {
    #[serde(rename = "snapshot")]
    Snapshot,
    #[serde(rename = "service.observation")]
    ServiceObservation,
    #[serde(rename = "operation")]
    Operation,
    #[serde(rename = "service.event")]
    ServiceEvent,
    #[serde(rename = "log.excerpt")]
    LogExcerpt,
    #[serde(rename = "notification")]
    Notification,
    #[serde(rename = "network.readiness")]
    NetworkReadiness,
    #[serde(rename = "audit.entry")]
    AuditEntry,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum ServiceEventKind {
    #[serde(rename = "lifecycle")]
    Lifecycle,
    #[serde(rename = "health")]
    Health,
    #[serde(rename = "process")]
    Process,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum LogStream {
    #[serde(rename = "stdout")]
    Stdout,
    #[serde(rename = "stderr")]
    Stderr,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum LogGapReason {
    #[serde(rename = "process-restart")]
    ProcessRestart,
    #[serde(rename = "relay-overflow")]
    RelayOverflow,
    #[serde(rename = "supervisor-restart")]
    SupervisorRestart,
    #[serde(rename = "retention")]
    Retention,
    #[serde(rename = "collector-lag")]
    CollectorLag,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum EventSeverity {
    #[serde(rename = "info")]
    Info,
    #[serde(rename = "warning")]
    Warning,
    #[serde(rename = "error")]
    Error,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum HealthProbeResult {
    #[serde(rename = "healthy")]
    Healthy,
    #[serde(rename = "unhealthy")]
    Unhealthy,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum SettingEffectStatus {
    #[serde(rename = "applied")]
    Applied,
    #[serde(rename = "failed")]
    Failed,
    #[serde(rename = "unsupported")]
    Unsupported,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum NetworkReadinessOverall {
    #[serde(rename = "pass")]
    Pass,
    #[serde(rename = "partial")]
    Partial,
    #[serde(rename = "insufficient_privileges")]
    InsufficientPrivileges,
    #[serde(rename = "fail")]
    Fail,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum NetworkReadinessCheckStatus {
    #[serde(rename = "pass")]
    Pass,
    #[serde(rename = "partial")]
    Partial,
    #[serde(rename = "insufficient_privileges")]
    InsufficientPrivileges,
    #[serde(rename = "fail")]
    Fail,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum NetworkReadinessPrivilege {
    #[serde(rename = "elevated")]
    Elevated,
    #[serde(rename = "standard")]
    Standard,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum NetworkReadinessActionKind {
    #[serde(rename = "instruction")]
    Instruction,
    #[serde(rename = "action")]
    Action,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum NetworkReadinessFailureCategory {
    #[serde(rename = "target_invalid")]
    TargetInvalid,
    #[serde(rename = "network_unavailable")]
    NetworkUnavailable,
    #[serde(rename = "listener_missing")]
    ListenerMissing,
    #[serde(rename = "health_unreachable")]
    HealthUnreachable,
    #[serde(rename = "firewall_unavailable")]
    FirewallUnavailable,
    #[serde(rename = "firewall_misconfigured")]
    FirewallMisconfigured,
    #[serde(rename = "public_exposure")]
    PublicExposure,
    #[serde(rename = "preflight_incomplete")]
    PreflightIncomplete,
    #[serde(rename = "insufficient_privileges")]
    InsufficientPrivileges,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum ErrorCode {
    #[serde(rename = "confirmation_required")]
    ConfirmationRequired,
    #[serde(rename = "force_stop_required")]
    ForceStopRequired,
    #[serde(rename = "invalid_configuration")]
    InvalidConfiguration,
    #[serde(rename = "invalid_operation")]
    InvalidOperation,
    #[serde(rename = "network_preflight_unavailable")]
    NetworkPreflightUnavailable,
    #[serde(rename = "not_authorized")]
    NotAuthorized,
    #[serde(rename = "operation_in_progress")]
    OperationInProgress,
    #[serde(rename = "operation_not_supported")]
    OperationNotSupported,
    #[serde(rename = "protocol_incompatible")]
    ProtocolIncompatible,
    #[serde(rename = "rollback_unavailable")]
    RollbackUnavailable,
    #[serde(rename = "service_not_found")]
    ServiceNotFound,
    #[serde(rename = "stale_operation")]
    StaleOperation,
    #[serde(rename = "supervisor_unavailable")]
    SupervisorUnavailable,
    #[serde(rename = "unmanaged_instance_present")]
    UnmanagedInstancePresent,
    #[serde(rename = "operation_not_found")]
    OperationNotFound,
    #[serde(rename = "operation_terminal")]
    OperationTerminal,
    #[serde(rename = "operation_too_late")]
    OperationTooLate,
    #[serde(rename = "gateway_password_unavailable")]
    GatewayPasswordUnavailable,
    #[serde(rename = "gateway_password_update_failed")]
    GatewayPasswordUpdateFailed,
    #[serde(rename = "invalid_current_password")]
    InvalidCurrentPassword,
    #[serde(rename = "invalid_password_payload")]
    InvalidPasswordPayload,
    #[serde(rename = "password_too_short")]
    PasswordTooShort,
}

#[derive(Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SessionDescriptor {
    pub protocol_version: String,
    pub protocol_major: u16,
    pub instance_id: String,
    pub pid: u32,
    pub port: u16,
    pub token: String,
    pub started_at: String,
}

impl std::fmt::Debug for SessionDescriptor {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("SessionDescriptor")
            .field("protocol_version", &self.protocol_version)
            .field("protocol_major", &self.protocol_major)
            .field("instance_id", &self.instance_id)
            .field("pid", &self.pid)
            .field("port", &self.port)
            .field("token", &"<redacted>")
            .field("started_at", &self.started_at)
            .finish()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SessionHandshake {
    pub protocol_version: String,
    pub protocol_major: u16,
    pub instance_id: String,
    pub supervisor_version: String,
    pub pid: u32,
    pub started_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RestartPolicy {
    pub automatic: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct HealthEvidence {
    pub result: HealthProbeResult,
    pub checked_at: String,
    pub consecutive_successes: u32,
    pub consecutive_failures: u32,
    pub failure_category: Option<FailureCategory>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct HostAgentHealth {
    pub protocol_version: String,
    pub protocol_major: u16,
    pub service: String,
    pub instance_id: String,
    pub agent_version: String,
    pub gateway_connectivity: GatewayConnectivity,
    pub checked_at: String,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AppServerObservation {
    pub protocol_version: String,
    pub protocol_major: u16,
    pub initialization_state: AppServerInitializationState,
    pub lifecycle_state: LifecycleState,
    pub health_state: HealthState,
    pub failure_category: Option<FailureCategory>,
    pub instance_id: Option<String>,
    pub user_agent: Option<String>,
    pub server_capabilities: Option<serde_json::Value>,
    pub checked_at: String,
    #[serde(default)]
    pub active_turn_count: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ServiceObservation {
    pub service_id: ServiceId,
    pub parent_service_id: Option<ServiceId>,
    pub lifecycle_state: LifecycleState,
    pub health_state: HealthState,
    pub desired_state: DesiredState,
    pub gateway_connectivity: Option<GatewayConnectivity>,
    pub failure_category: Option<FailureCategory>,
    pub initialization_state: Option<AppServerInitializationState>,
    pub instance_kind: Option<InstanceKind>,
    pub instance_id: Option<String>,
    pub health_evidence: Option<HealthEvidence>,
    pub restart_policy: RestartPolicy,
    pub last_transition_at: String,
    pub current_operation_id: Option<String>,
    #[serde(default)]
    pub active_turn_count: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ServiceTreeSnapshot {
    pub summary: StackSummary,
    pub services: Vec<ServiceObservation>,
    pub as_of_sequence: u64,
    pub replay_floor_sequence: u64,
    pub replay_gap: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ServiceEvent {
    pub event_id: u64,
    pub service_id: ServiceId,
    pub kind: ServiceEventKind,
    pub severity: EventSeverity,
    pub occurred_at: String,
    pub lifecycle_state: LifecycleState,
    pub health_state: HealthState,
    pub desired_state: DesiredState,
    pub failure_category: Option<FailureCategory>,
    pub operation_id: Option<String>,
    pub client_operation_id: Option<String>,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LogExcerpt {
    pub sequence: u64,
    pub service_id: ServiceId,
    pub stream: LogStream,
    pub occurred_at: String,
    pub source_generation: String,
    pub source_sequence_start: u64,
    pub source_sequence_end: u64,
    pub text: String,
    pub truncated: bool,
    pub had_invalid_utf8: bool,
    pub redaction_version: u64,
    pub gap: bool,
    pub gap_reason: Option<LogGapReason>,
    pub dropped_bytes: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LogPage {
    pub items: Vec<LogExcerpt>,
    pub high_water_sequence: u64,
    pub oldest_retained_sequence: Option<u64>,
    pub pruned_through_sequence: u64,
    pub gap: bool,
    pub has_more: bool,
    pub retention_days: u8,
    pub retention_bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct HostAgentLogChunk {
    pub sequence: u64,
    pub generation: String,
    pub bytes_base64: String,
    pub occurred_at: String,
    pub truncated: bool,
    pub had_invalid_utf8: bool,
    pub gap: bool,
    pub gap_reason: Option<LogGapReason>,
    pub dropped_bytes: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct HostAgentLogPage {
    pub items: Vec<HostAgentLogChunk>,
    pub high_water_sequence: u64,
    pub oldest_retained_sequence: Option<u64>,
    pub gap: bool,
    pub dropped_bytes: u64,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ServiceOperation {
    pub id: String,
    pub client_operation_id: String,
    pub service_id: Option<ServiceId>,
    pub action: OperationAction,
    pub status: OperationStatus,
    pub progress: f64,
    pub message: Option<String>,
    pub created_at: String,
    pub updated_at: String,
    pub stack: Option<StackOperationView>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StackStep {
    pub step_id: String,
    pub service_id: ServiceId,
    pub status: StackStepStatus,
    pub forced: bool,
    pub reason_code: Option<String>,
    pub failure_category: Option<FailureCategory>,
    pub message: Option<String>,
    pub started_at: Option<String>,
    pub finished_at: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StackChoicePrompt {
    pub reason: String,
    pub options: Vec<StackChoice>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StackOperationView {
    pub steps: Vec<StackStep>,
    pub current_step_id: Option<String>,
    pub choice: Option<StackChoicePrompt>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ServiceOperationRequest {
    pub client_operation_id: String,
    pub action: OperationAction,
    pub confirmation: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StackChoiceRequest {
    pub choice: StackChoice,
    pub confirmation: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OperationCancelRequest {}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct GatewayConfiguration {
    pub port: u16,
    pub data_directory: String,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct HostAgentConfiguration {
    pub display_name: String,
    pub codex_cli_path: String,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ConfigurationRevision {
    pub revision_id: u64,
    pub service_id: ServiceId,
    pub saved_at: String,
    pub gateway: Option<GatewayConfiguration>,
    pub host_agent: Option<HostAgentConfiguration>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ConfigurationAttempt {
    pub id: String,
    pub revision_id: u64,
    pub status: ConfigurationAttemptStatus,
    pub failure_category: Option<FailureCategory>,
    pub message: String,
    pub started_at: String,
    pub finished_at: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ServiceConfigurationState {
    pub service_id: ServiceId,
    pub pending: Option<ConfigurationRevision>,
    pub active: Option<ConfigurationRevision>,
    pub applied: Option<ConfigurationRevision>,
    pub last_known_good: Option<ConfigurationRevision>,
    pub restart_required: bool,
    pub rollback_available: bool,
    pub failed_attempt: Option<ConfigurationAttempt>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SettingEffect {
    pub status: SettingEffectStatus,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StartupSettingEffect {
    pub requested: bool,
    pub observed: Option<bool>,
    pub status: SettingEffectStatus,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct GlobalSettingsEffects {
    pub health_interval: SettingEffect,
    pub log_retention: SettingEffect,
    pub supervisor_login_start: StartupSettingEffect,
    pub operations_app_login_start: StartupSettingEffect,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct GlobalSettings {
    pub health_interval_seconds: u16,
    pub log_retention_days: u8,
    pub lan_address: Option<String>,
    pub supervisor_login_start: bool,
    pub operations_app_login_start: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct GlobalSettingsState {
    pub revision: u64,
    pub updated_at: String,
    pub settings: GlobalSettings,
    pub effects: GlobalSettingsEffects,
}

#[derive(Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct GatewayPasswordStatus {
    pub configured: bool,
    pub password: Option<String>,
}

impl std::fmt::Debug for GatewayPasswordStatus {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("GatewayPasswordStatus")
            .field("configured", &self.configured)
            .field("password", &self.password.as_ref().map(|_| "<redacted>"))
            .finish()
    }
}

#[derive(Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct GatewayPasswordUpdateRequest {
    pub current_password: Option<String>,
    pub new_password: String,
}

impl std::fmt::Debug for GatewayPasswordUpdateRequest {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("GatewayPasswordUpdateRequest")
            .field(
                "current_password",
                &self.current_password.as_ref().map(|_| "<redacted>"),
            )
            .field("new_password", &"<redacted>")
            .finish()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NetworkReadinessInput {
    pub lan_address: String,
    pub gateway_port: u16,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NetworkReadinessAction {
    pub action_id: String,
    pub kind: NetworkReadinessActionKind,
    pub text: String,
    pub command: Option<String>,
    pub requires_elevation: bool,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NetworkReadinessCheck {
    pub id: String,
    pub status: NetworkReadinessCheckStatus,
    pub failure_category: Option<NetworkReadinessFailureCategory>,
    pub summary: String,
    pub evidence: serde_json::Value,
    pub next_actions: Vec<NetworkReadinessAction>,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NetworkReadinessReport {
    pub schema_version: u16,
    pub checked_at: String,
    pub input: NetworkReadinessInput,
    pub overall: NetworkReadinessOverall,
    pub privilege: NetworkReadinessPrivilege,
    pub checks: Vec<NetworkReadinessCheck>,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NetworkReadinessState {
    pub result: Option<NetworkReadinessReport>,
    pub sequence: Option<u64>,
    pub input_hash: Option<String>,
    pub stale: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AuditEntry {
    pub id: String,
    pub sequence: u64,
    pub service_id: ServiceId,
    pub operation_id: String,
    pub client_operation_id: String,
    pub action: OperationAction,
    pub severity: AuditSeverity,
    pub outcome: AuditOutcome,
    pub occurred_at: String,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ServiceEventPage {
    pub items: Vec<ServiceEvent>,
    pub next_cursor: Option<u64>,
    pub as_of_sequence: u64,
    pub replay_floor_sequence: u64,
    pub replay_gap: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AuditEntryPage {
    pub items: Vec<AuditEntry>,
    pub next_cursor: Option<u64>,
    pub as_of_sequence: u64,
    pub replay_floor_sequence: u64,
    pub replay_gap: bool,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EventEnvelope {
    pub protocol_version: String,
    pub protocol_major: u16,
    pub sequence: u64,
    #[serde(rename = "type")]
    pub event_type: EventType,
    pub payload: serde_json::Value,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ApiError {
    pub code: String,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub remediation: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ErrorEnvelope {
    pub error: ApiError,
}
