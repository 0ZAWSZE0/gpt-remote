#!/usr/bin/env node

import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import path from "node:path";
import process from "node:process";

const root = path.resolve(import.meta.dirname, "..");
const openapi = JSON.parse(
  readFileSync(path.join(root, "openapi.json"), "utf8")
);
const websocket = JSON.parse(
  readFileSync(path.join(root, "websocket.schema.json"), "utf8")
);
const schemas = openapi.components.schemas;
const version = openapi.info.version;
const protocolMajor = schemas.SessionHandshake.properties.protocolMajor.const;
const header = openapi.paths["/v1/session"].get.parameters.find(
  (parameter) => parameter.name === "X-Operations-Protocol-Major"
);
const errorCodes = schemas.ErrorCode.enum;
const enumNames = [
  "ServiceId",
  "LifecycleState",
  "HealthState",
  "DesiredState",
  "GatewayConnectivity",
  "AppServerInitializationState",
  "StackSummary",
  "FailureCategory",
  "InstanceKind",
  "OperationAction",
  "OperationStatus",
  "StackStepStatus",
  "StackChoice",
  "ConfigurationAttemptStatus",
  "AuditSeverity",
  "AuditOutcome",
  "EventType",
  "ServiceEventKind",
  "LogStream",
  "LogGapReason",
  "EventSeverity",
  "HealthProbeResult",
  "ErrorCode",
];
const check = process.argv.includes("--check");

function pascalCase(value) {
  return value
    .split(/[-_.]/)
    .filter(Boolean)
    .map((part) => part[0].toUpperCase() + part.slice(1))
    .join("");
}

function camelCase(value) {
  const pascal = pascalCase(value);
  return pascal[0].toLowerCase() + pascal.slice(1);
}

function rustEnum(name, values) {
  return `#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum ${name} {
${values.map((value) => `    #[serde(rename = ${JSON.stringify(value)})]\n    ${pascalCase(value)},`).join("\n")}
}`;
}

function dartEnum(name, values) {
  return `enum ${name} {
${values.map((value, index) => `  ${camelCase(value)}(${JSON.stringify(value)})${index === values.length - 1 ? ";" : ","}`).join("\n")}

  const ${name}(this.wireValue);

  final String wireValue;

  static ${name} fromJson(Object? value) {
    return switch (value) {
${values.map((value) => `      ${JSON.stringify(value)} => ${name}.${camelCase(value)},`).join("\n")}
      _ => throw FormatException('Invalid ${name} value.'),
    };
  }
}`;
}

const rustEnums = enumNames
  .map((name) => rustEnum(name, schemas[name].enum))
  .join("\n\n");
const dartEnums = enumNames
  .map((name) => dartEnum(name, schemas[name].enum))
  .join("\n\n");

const rustSource = `// Generated from openapi.json and websocket.schema.json.
// Run: pnpm --filter @gpt-remote/operations-protocol generate
// Do not edit by hand.

pub const PROTOCOL_VERSION: &str = ${JSON.stringify(version)};
pub const PROTOCOL_MAJOR: u16 = ${protocolMajor};
pub const PROTOCOL_MAJOR_HEADER: &str = ${JSON.stringify(header.name.toLowerCase())};
pub const SESSION_PATH: &str = "/v1/session";
pub const SERVICES_PATH: &str = "/v1/services";
pub const SERVICE_PATH_PREFIX: &str = "/v1/services/";
pub const OPERATION_PATH_PREFIX: &str = "/v1/operations/";
pub const EVENTS_PATH: &str = "/v1/events";
pub const SERVICE_CONFIGURATION_PATH_SUFFIX: &str = "/configuration";
pub const GLOBAL_SETTINGS_PATH: &str = "/v1/settings";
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
${errorCodes.map((code) => `    ${JSON.stringify(code)},`).join("\n")}
];

${rustEnums}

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
pub struct GlobalSettings {
    pub health_interval_seconds: u16,
    pub log_retention_days: u8,
    pub lan_address: Option<String>,
    pub supervisor_login_start: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct GlobalSettingsState {
    pub revision: u64,
    pub updated_at: String,
    pub settings: GlobalSettings,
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
`;

const dartSource = `// Generated from openapi.json and websocket.schema.json.
// Run: pnpm --filter @gpt-remote/operations-protocol generate
// Do not edit by hand.

const String operationsProtocolVersion = ${JSON.stringify(version)};
const int operationsProtocolMajor = ${protocolMajor};
const String operationsProtocolMajorHeader = ${JSON.stringify(header.name)};
const String operationsSessionPath = '/v1/session';
const String operationsServicesPath = '/v1/services';
const String operationsServicePathPrefix = '/v1/services/';
const String operationsOperationPathPrefix = '/v1/operations/';
const String operationsEventsPath = '/v1/events';
const String operationsServiceConfigurationPathSuffix = '/configuration';
const String operationsGlobalSettingsPath = '/v1/settings';
const String operationsServiceEventsPathSuffix = '/events';
const String operationsServiceAuditPathSuffix = '/audit';
const String operationsServiceLogsPathSuffix = '/logs';
const String hostAgentAppServerLogsPath = '/v1/app-server/logs';
const String hostAgentHealthPath = '/v1/health';
const String hostAgentAppServerPath = '/v1/app-server';
const String hostAgentServiceIdentity = 'gpt-remote-host-agent';
const List<String> operationsErrorCodes = <String>[
${errorCodes.map((code) => `  ${JSON.stringify(code)},`).join("\n")}
];

${dartEnums}

class SessionDescriptor {
  const SessionDescriptor({
    required this.protocolVersion,
    required this.protocolMajor,
    required this.instanceId,
    required this.pid,
    required this.port,
    required this.token,
    required this.startedAt,
  });

  factory SessionDescriptor.fromJson(Map<String, dynamic> json) {
    _rejectUnknownFields(json, const <String>{
      'protocolVersion',
      'protocolMajor',
      'instanceId',
      'pid',
      'port',
      'token',
      'startedAt',
    });
    return SessionDescriptor(
      protocolVersion: _requiredString(json, 'protocolVersion'),
      protocolMajor: _requiredInt(json, 'protocolMajor'),
      instanceId: _requiredString(json, 'instanceId'),
      pid: _requiredInt(json, 'pid'),
      port: _requiredInt(json, 'port'),
      token: _requiredString(json, 'token'),
      startedAt: _requiredString(json, 'startedAt'),
    );
  }

  final String protocolVersion;
  final int protocolMajor;
  final String instanceId;
  final int pid;
  final int port;
  final String token;
  final String startedAt;

  Map<String, dynamic> toJson() => <String, dynamic>{
    'protocolVersion': protocolVersion,
    'protocolMajor': protocolMajor,
    'instanceId': instanceId,
    'pid': pid,
    'port': port,
    'token': token,
    'startedAt': startedAt,
  };

  @override
  String toString() {
    return 'SessionDescriptor(protocolVersion: $protocolVersion, '
        'protocolMajor: $protocolMajor, instanceId: $instanceId, pid: $pid, '
        'port: $port, token: <redacted>, startedAt: $startedAt)';
  }
}

class SessionHandshake {
  const SessionHandshake({
    required this.protocolVersion,
    required this.protocolMajor,
    required this.instanceId,
    required this.supervisorVersion,
    required this.pid,
    required this.startedAt,
  });

  factory SessionHandshake.fromJson(Map<String, dynamic> json) {
    _rejectUnknownFields(json, const <String>{
      'protocolVersion',
      'protocolMajor',
      'instanceId',
      'supervisorVersion',
      'pid',
      'startedAt',
    });
    return SessionHandshake(
      protocolVersion: _requiredString(json, 'protocolVersion'),
      protocolMajor: _requiredInt(json, 'protocolMajor'),
      instanceId: _requiredString(json, 'instanceId'),
      supervisorVersion: _requiredString(json, 'supervisorVersion'),
      pid: _requiredInt(json, 'pid'),
      startedAt: _requiredString(json, 'startedAt'),
    );
  }

  final String protocolVersion;
  final int protocolMajor;
  final String instanceId;
  final String supervisorVersion;
  final int pid;
  final String startedAt;

  Map<String, dynamic> toJson() => <String, dynamic>{
    'protocolVersion': protocolVersion,
    'protocolMajor': protocolMajor,
    'instanceId': instanceId,
    'supervisorVersion': supervisorVersion,
    'pid': pid,
    'startedAt': startedAt,
  };
}

class RestartPolicy {
  const RestartPolicy({required this.automatic});

  factory RestartPolicy.fromJson(Map<String, dynamic> json) {
    _rejectUnknownFields(json, const <String>{'automatic'});
    return RestartPolicy(automatic: _requiredBool(json, 'automatic'));
  }

  final bool automatic;

  Map<String, dynamic> toJson() => <String, dynamic>{'automatic': automatic};
}

class HealthEvidence {
  const HealthEvidence({
    required this.result,
    required this.checkedAt,
    required this.consecutiveSuccesses,
    required this.consecutiveFailures,
    required this.failureCategory,
  });

  factory HealthEvidence.fromJson(Map<String, dynamic> json) {
    _rejectUnknownFields(json, const <String>{
      'result',
      'checkedAt',
      'consecutiveSuccesses',
      'consecutiveFailures',
      'failureCategory',
    });
    return HealthEvidence(
      result: HealthProbeResult.fromJson(_requiredValue(json, 'result')),
      checkedAt: _requiredString(json, 'checkedAt'),
      consecutiveSuccesses: _requiredInt(json, 'consecutiveSuccesses'),
      consecutiveFailures: _requiredInt(json, 'consecutiveFailures'),
      failureCategory: _nullableValue(
        json,
        'failureCategory',
        FailureCategory.fromJson,
      ),
    );
  }

  final HealthProbeResult result;
  final String checkedAt;
  final int consecutiveSuccesses;
  final int consecutiveFailures;
  final FailureCategory? failureCategory;

  Map<String, dynamic> toJson() => <String, dynamic>{
    'result': result.wireValue,
    'checkedAt': checkedAt,
    'consecutiveSuccesses': consecutiveSuccesses,
    'consecutiveFailures': consecutiveFailures,
    'failureCategory': failureCategory?.wireValue,
  };
}

class HostAgentHealth {
  const HostAgentHealth({
    required this.protocolVersion,
    required this.protocolMajor,
    required this.service,
    required this.instanceId,
    required this.agentVersion,
    required this.gatewayConnectivity,
    required this.checkedAt,
  });

  factory HostAgentHealth.fromJson(Map<String, dynamic> json) {
    _rejectUnknownFields(json, const <String>{
      'protocolVersion',
      'protocolMajor',
      'service',
      'instanceId',
      'agentVersion',
      'gatewayConnectivity',
      'checkedAt',
    });
    return HostAgentHealth(
      protocolVersion: _requiredString(json, 'protocolVersion'),
      protocolMajor: _requiredInt(json, 'protocolMajor'),
      service: _requiredString(json, 'service'),
      instanceId: _requiredString(json, 'instanceId'),
      agentVersion: _requiredString(json, 'agentVersion'),
      gatewayConnectivity: GatewayConnectivity.fromJson(
        _requiredValue(json, 'gatewayConnectivity'),
      ),
      checkedAt: _requiredString(json, 'checkedAt'),
    );
  }

  final String protocolVersion;
  final int protocolMajor;
  final String service;
  final String instanceId;
  final String agentVersion;
  final GatewayConnectivity gatewayConnectivity;
  final String checkedAt;

  Map<String, dynamic> toJson() => <String, dynamic>{
    'protocolVersion': protocolVersion,
    'protocolMajor': protocolMajor,
    'service': service,
    'instanceId': instanceId,
    'agentVersion': agentVersion,
    'gatewayConnectivity': gatewayConnectivity.wireValue,
    'checkedAt': checkedAt,
  };
}

class AppServerObservation {
  const AppServerObservation({
    required this.protocolVersion,
    required this.protocolMajor,
    required this.initializationState,
    required this.lifecycleState,
    required this.healthState,
    required this.failureCategory,
    required this.instanceId,
    required this.userAgent,
    required this.serverCapabilities,
    required this.checkedAt,
  });

  factory AppServerObservation.fromJson(Map<String, dynamic> json) {
    _rejectUnknownFields(json, const <String>{
      'protocolVersion',
      'protocolMajor',
      'initializationState',
      'lifecycleState',
      'healthState',
      'failureCategory',
      'instanceId',
      'userAgent',
      'serverCapabilities',
      'checkedAt',
    });
    return AppServerObservation(
      protocolVersion: _requiredString(json, 'protocolVersion'),
      protocolMajor: _requiredInt(json, 'protocolMajor'),
      initializationState: AppServerInitializationState.fromJson(
        _requiredValue(json, 'initializationState'),
      ),
      lifecycleState: LifecycleState.fromJson(
        _requiredValue(json, 'lifecycleState'),
      ),
      healthState: HealthState.fromJson(_requiredValue(json, 'healthState')),
      failureCategory: _nullableValue(
        json,
        'failureCategory',
        FailureCategory.fromJson,
      ),
      instanceId: _nullableString(json, 'instanceId'),
      userAgent: _nullableString(json, 'userAgent'),
      serverCapabilities: _nullableMap(json, 'serverCapabilities'),
      checkedAt: _requiredString(json, 'checkedAt'),
    );
  }

  final String protocolVersion;
  final int protocolMajor;
  final AppServerInitializationState initializationState;
  final LifecycleState lifecycleState;
  final HealthState healthState;
  final FailureCategory? failureCategory;
  final String? instanceId;
  final String? userAgent;
  final Map<String, dynamic>? serverCapabilities;
  final String checkedAt;

  Map<String, dynamic> toJson() => <String, dynamic>{
    'protocolVersion': protocolVersion,
    'protocolMajor': protocolMajor,
    'initializationState': initializationState.wireValue,
    'lifecycleState': lifecycleState.wireValue,
    'healthState': healthState.wireValue,
    'failureCategory': failureCategory?.wireValue,
    'instanceId': instanceId,
    'userAgent': userAgent,
    'serverCapabilities': serverCapabilities,
    'checkedAt': checkedAt,
  };
}

class ServiceObservation {
  const ServiceObservation({
    required this.serviceId,
    required this.parentServiceId,
    required this.lifecycleState,
    required this.healthState,
    required this.desiredState,
    required this.gatewayConnectivity,
    required this.failureCategory,
    required this.initializationState,
    required this.instanceKind,
    required this.instanceId,
    required this.healthEvidence,
    required this.restartPolicy,
    required this.lastTransitionAt,
    required this.currentOperationId,
  });

  factory ServiceObservation.fromJson(Map<String, dynamic> json) {
    _rejectUnknownFields(json, const <String>{
      'serviceId',
      'parentServiceId',
      'lifecycleState',
      'healthState',
      'desiredState',
      'gatewayConnectivity',
      'failureCategory',
      'initializationState',
      'instanceKind',
      'instanceId',
      'healthEvidence',
      'restartPolicy',
      'lastTransitionAt',
      'currentOperationId',
    });
    return ServiceObservation(
      serviceId: ServiceId.fromJson(_requiredValue(json, 'serviceId')),
      parentServiceId: _nullableValue(
        json,
        'parentServiceId',
        ServiceId.fromJson,
      ),
      lifecycleState: LifecycleState.fromJson(
        _requiredValue(json, 'lifecycleState'),
      ),
      healthState: HealthState.fromJson(_requiredValue(json, 'healthState')),
      desiredState: DesiredState.fromJson(_requiredValue(json, 'desiredState')),
      gatewayConnectivity: _nullableValue(
        json,
        'gatewayConnectivity',
        GatewayConnectivity.fromJson,
      ),
      failureCategory: _nullableValue(
        json,
        'failureCategory',
        FailureCategory.fromJson,
      ),
      initializationState: _nullableValue(
        json,
        'initializationState',
        AppServerInitializationState.fromJson,
      ),
      instanceKind: _nullableValue(
        json,
        'instanceKind',
        InstanceKind.fromJson,
      ),
      instanceId: _nullableString(json, 'instanceId'),
      healthEvidence: _nullableValue(
        json,
        'healthEvidence',
        (Object? value) =>
            HealthEvidence.fromJson(value as Map<String, dynamic>),
      ),
      restartPolicy: RestartPolicy.fromJson(
        _requiredMap(json, 'restartPolicy'),
      ),
      lastTransitionAt: _requiredString(json, 'lastTransitionAt'),
      currentOperationId: _nullableString(json, 'currentOperationId'),
    );
  }

  final ServiceId serviceId;
  final ServiceId? parentServiceId;
  final LifecycleState lifecycleState;
  final HealthState healthState;
  final DesiredState desiredState;
  final GatewayConnectivity? gatewayConnectivity;
  final FailureCategory? failureCategory;
  final AppServerInitializationState? initializationState;
  final InstanceKind? instanceKind;
  final String? instanceId;
  final HealthEvidence? healthEvidence;
  final RestartPolicy restartPolicy;
  final String lastTransitionAt;
  final String? currentOperationId;

  Map<String, dynamic> toJson() => <String, dynamic>{
    'serviceId': serviceId.wireValue,
    'parentServiceId': parentServiceId?.wireValue,
    'lifecycleState': lifecycleState.wireValue,
    'healthState': healthState.wireValue,
    'desiredState': desiredState.wireValue,
    'gatewayConnectivity': gatewayConnectivity?.wireValue,
    'failureCategory': failureCategory?.wireValue,
    'initializationState': initializationState?.wireValue,
    'instanceKind': instanceKind?.wireValue,
    'instanceId': instanceId,
    'healthEvidence': healthEvidence?.toJson(),
    'restartPolicy': restartPolicy.toJson(),
    'lastTransitionAt': lastTransitionAt,
    'currentOperationId': currentOperationId,
  };
}

class ServiceTreeSnapshot {
  const ServiceTreeSnapshot({
    required this.summary,
    required this.services,
    required this.asOfSequence,
    required this.replayFloorSequence,
    required this.replayGap,
  });

  factory ServiceTreeSnapshot.fromJson(Map<String, dynamic> json) {
    _rejectUnknownFields(json, const <String>{
      'summary',
      'services',
      'asOfSequence',
      'replayFloorSequence',
      'replayGap',
    });
    return ServiceTreeSnapshot(
      summary: StackSummary.fromJson(_requiredValue(json, 'summary')),
      services: _requiredList(json, 'services')
          .map(
            (Object? value) =>
                ServiceObservation.fromJson(value as Map<String, dynamic>),
          )
          .toList(growable: false),
      asOfSequence: _requiredInt(json, 'asOfSequence'),
      replayFloorSequence: _requiredInt(json, 'replayFloorSequence'),
      replayGap: _requiredBool(json, 'replayGap'),
    );
  }

  final StackSummary summary;
  final List<ServiceObservation> services;
  final int asOfSequence;
  final int replayFloorSequence;
  final bool replayGap;

  Map<String, dynamic> toJson() => <String, dynamic>{
    'summary': summary.wireValue,
    'services': services
        .map((ServiceObservation service) => service.toJson())
        .toList(growable: false),
    'asOfSequence': asOfSequence,
    'replayFloorSequence': replayFloorSequence,
    'replayGap': replayGap,
  };
}

class ServiceEvent {
  const ServiceEvent({
    required this.eventId,
    required this.serviceId,
    required this.kind,
    required this.severity,
    required this.occurredAt,
    required this.lifecycleState,
    required this.healthState,
    required this.desiredState,
    required this.failureCategory,
    required this.operationId,
    required this.clientOperationId,
    required this.message,
  });

  factory ServiceEvent.fromJson(Map<String, dynamic> json) {
    _rejectUnknownFields(json, const <String>{
      'eventId',
      'serviceId',
      'kind',
      'severity',
      'occurredAt',
      'lifecycleState',
      'healthState',
      'desiredState',
      'failureCategory',
      'operationId',
      'clientOperationId',
      'message',
    });
    return ServiceEvent(
      eventId: _requiredInt(json, 'eventId'),
      serviceId: ServiceId.fromJson(_requiredValue(json, 'serviceId')),
      kind: ServiceEventKind.fromJson(_requiredValue(json, 'kind')),
      severity: EventSeverity.fromJson(_requiredValue(json, 'severity')),
      occurredAt: _requiredString(json, 'occurredAt'),
      lifecycleState: LifecycleState.fromJson(
        _requiredValue(json, 'lifecycleState'),
      ),
      healthState: HealthState.fromJson(_requiredValue(json, 'healthState')),
      desiredState: DesiredState.fromJson(_requiredValue(json, 'desiredState')),
      failureCategory: _nullableValue(
        json,
        'failureCategory',
        FailureCategory.fromJson,
      ),
      operationId: _nullableString(json, 'operationId'),
      clientOperationId: _nullableString(json, 'clientOperationId'),
      message: _requiredString(json, 'message'),
    );
  }

  final int eventId;
  final ServiceId serviceId;
  final ServiceEventKind kind;
  final EventSeverity severity;
  final String occurredAt;
  final LifecycleState lifecycleState;
  final HealthState healthState;
  final DesiredState desiredState;
  final FailureCategory? failureCategory;
  final String? operationId;
  final String? clientOperationId;
  final String message;

  Map<String, dynamic> toJson() => <String, dynamic>{
    'eventId': eventId,
    'serviceId': serviceId.wireValue,
    'kind': kind.wireValue,
    'severity': severity.wireValue,
    'occurredAt': occurredAt,
    'lifecycleState': lifecycleState.wireValue,
    'healthState': healthState.wireValue,
    'desiredState': desiredState.wireValue,
    'failureCategory': failureCategory?.wireValue,
    'operationId': operationId,
    'clientOperationId': clientOperationId,
    'message': message,
  };
}

class LogExcerpt {
  const LogExcerpt({
    required this.sequence,
    required this.serviceId,
    required this.stream,
    required this.occurredAt,
    required this.sourceGeneration,
    required this.sourceSequenceStart,
    required this.sourceSequenceEnd,
    required this.text,
    required this.truncated,
    required this.hadInvalidUtf8,
    required this.redactionVersion,
    required this.gap,
    required this.gapReason,
    required this.droppedBytes,
  });

  factory LogExcerpt.fromJson(Map<String, dynamic> json) {
    _rejectUnknownFields(json, const <String>{
      'sequence', 'serviceId', 'stream', 'occurredAt', 'sourceGeneration',
      'sourceSequenceStart', 'sourceSequenceEnd', 'text', 'truncated',
      'hadInvalidUtf8', 'redactionVersion', 'gap', 'gapReason', 'droppedBytes',
    });
    return LogExcerpt(
      sequence: _requiredInt(json, 'sequence'),
      serviceId: ServiceId.fromJson(_requiredValue(json, 'serviceId')),
      stream: LogStream.fromJson(_requiredValue(json, 'stream')),
      occurredAt: _requiredString(json, 'occurredAt'),
      sourceGeneration: _requiredString(json, 'sourceGeneration'),
      sourceSequenceStart: _requiredInt(json, 'sourceSequenceStart'),
      sourceSequenceEnd: _requiredInt(json, 'sourceSequenceEnd'),
      text: _requiredString(json, 'text'),
      truncated: _requiredBool(json, 'truncated'),
      hadInvalidUtf8: _requiredBool(json, 'hadInvalidUtf8'),
      redactionVersion: _requiredInt(json, 'redactionVersion'),
      gap: _requiredBool(json, 'gap'),
      gapReason: _nullableValue(json, 'gapReason', LogGapReason.fromJson),
      droppedBytes: _nullableInt(json, 'droppedBytes'),
    );
  }

  final int sequence;
  final ServiceId serviceId;
  final LogStream stream;
  final String occurredAt;
  final String sourceGeneration;
  final int sourceSequenceStart;
  final int sourceSequenceEnd;
  final String text;
  final bool truncated;
  final bool hadInvalidUtf8;
  final int redactionVersion;
  final bool gap;
  final LogGapReason? gapReason;
  final int? droppedBytes;

  Map<String, dynamic> toJson() => <String, dynamic>{
    'sequence': sequence,
    'serviceId': serviceId.wireValue,
    'stream': stream.wireValue,
    'occurredAt': occurredAt,
    'sourceGeneration': sourceGeneration,
    'sourceSequenceStart': sourceSequenceStart,
    'sourceSequenceEnd': sourceSequenceEnd,
    'text': text,
    'truncated': truncated,
    'hadInvalidUtf8': hadInvalidUtf8,
    'redactionVersion': redactionVersion,
    'gap': gap,
    'gapReason': gapReason?.wireValue,
    'droppedBytes': droppedBytes,
  };
}

class LogPage {
  const LogPage({
    required this.items,
    required this.highWaterSequence,
    required this.oldestRetainedSequence,
    required this.prunedThroughSequence,
    required this.gap,
    required this.hasMore,
    required this.retentionDays,
    required this.retentionBytes,
  });

  factory LogPage.fromJson(Map<String, dynamic> json) {
    _rejectUnknownFields(json, const <String>{
      'items', 'highWaterSequence', 'oldestRetainedSequence',
      'prunedThroughSequence', 'gap', 'hasMore', 'retentionDays', 'retentionBytes',
    });
    return LogPage(
      items: _requiredObjectList(json, 'items', LogExcerpt.fromJson),
      highWaterSequence: _requiredInt(json, 'highWaterSequence'),
      oldestRetainedSequence: _nullableInt(json, 'oldestRetainedSequence'),
      prunedThroughSequence: _requiredInt(json, 'prunedThroughSequence'),
      gap: _requiredBool(json, 'gap'),
      hasMore: _requiredBool(json, 'hasMore'),
      retentionDays: _requiredInt(json, 'retentionDays'),
      retentionBytes: _requiredInt(json, 'retentionBytes'),
    );
  }

  final List<LogExcerpt> items;
  final int highWaterSequence;
  final int? oldestRetainedSequence;
  final int prunedThroughSequence;
  final bool gap;
  final bool hasMore;
  final int retentionDays;
  final int retentionBytes;

  Map<String, dynamic> toJson() => <String, dynamic>{
    'items': items.map((LogExcerpt item) => item.toJson()).toList(growable: false),
    'highWaterSequence': highWaterSequence,
    'oldestRetainedSequence': oldestRetainedSequence,
    'prunedThroughSequence': prunedThroughSequence,
    'gap': gap,
    'hasMore': hasMore,
    'retentionDays': retentionDays,
    'retentionBytes': retentionBytes,
  };
}

class HostAgentLogChunk {
  const HostAgentLogChunk({
    required this.sequence,
    required this.generation,
    required this.bytesBase64,
    required this.occurredAt,
    required this.truncated,
    required this.hadInvalidUtf8,
    required this.gap,
    required this.gapReason,
    required this.droppedBytes,
  });

  factory HostAgentLogChunk.fromJson(Map<String, dynamic> json) {
    _rejectUnknownFields(json, const <String>{
      'sequence', 'generation', 'bytesBase64', 'occurredAt', 'truncated',
      'hadInvalidUtf8', 'gap', 'gapReason', 'droppedBytes',
    });
    return HostAgentLogChunk(
      sequence: _requiredInt(json, 'sequence'),
      generation: _requiredString(json, 'generation'),
      bytesBase64: _requiredString(json, 'bytesBase64'),
      occurredAt: _requiredString(json, 'occurredAt'),
      truncated: _requiredBool(json, 'truncated'),
      hadInvalidUtf8: _requiredBool(json, 'hadInvalidUtf8'),
      gap: _requiredBool(json, 'gap'),
      gapReason: _nullableValue(json, 'gapReason', LogGapReason.fromJson),
      droppedBytes: _nullableInt(json, 'droppedBytes'),
    );
  }

  final int sequence;
  final String generation;
  final String bytesBase64;
  final String occurredAt;
  final bool truncated;
  final bool hadInvalidUtf8;
  final bool gap;
  final LogGapReason? gapReason;
  final int? droppedBytes;

  Map<String, dynamic> toJson() => <String, dynamic>{
    'sequence': sequence,
    'generation': generation,
    'bytesBase64': bytesBase64,
    'occurredAt': occurredAt,
    'truncated': truncated,
    'hadInvalidUtf8': hadInvalidUtf8,
    'gap': gap,
    'gapReason': gapReason?.wireValue,
    'droppedBytes': droppedBytes,
  };
}

class HostAgentLogPage {
  const HostAgentLogPage({
    required this.items,
    required this.highWaterSequence,
    required this.oldestRetainedSequence,
    required this.gap,
    required this.droppedBytes,
  });

  factory HostAgentLogPage.fromJson(Map<String, dynamic> json) {
    _rejectUnknownFields(json, const <String>{
      'items', 'highWaterSequence', 'oldestRetainedSequence', 'gap', 'droppedBytes',
    });
    return HostAgentLogPage(
      items: _requiredObjectList(json, 'items', HostAgentLogChunk.fromJson),
      highWaterSequence: _requiredInt(json, 'highWaterSequence'),
      oldestRetainedSequence: _nullableInt(json, 'oldestRetainedSequence'),
      gap: _requiredBool(json, 'gap'),
      droppedBytes: _requiredInt(json, 'droppedBytes'),
    );
  }

  final List<HostAgentLogChunk> items;
  final int highWaterSequence;
  final int? oldestRetainedSequence;
  final bool gap;
  final int droppedBytes;

  Map<String, dynamic> toJson() => <String, dynamic>{
    'items': items.map((HostAgentLogChunk item) => item.toJson()).toList(growable: false),
    'highWaterSequence': highWaterSequence,
    'oldestRetainedSequence': oldestRetainedSequence,
    'gap': gap,
    'droppedBytes': droppedBytes,
  };
}

class ServiceOperation {
  const ServiceOperation({
    required this.id,
    required this.clientOperationId,
    required this.serviceId,
    required this.action,
    required this.status,
    required this.progress,
    required this.message,
    required this.createdAt,
    required this.updatedAt,
    required this.stack,
  });

  factory ServiceOperation.fromJson(Map<String, dynamic> json) {
    _rejectUnknownFields(json, const <String>{
      'id',
      'clientOperationId',
      'serviceId',
      'action',
      'status',
      'progress',
      'message',
      'createdAt',
      'updatedAt',
      'stack',
    });
    return ServiceOperation(
      id: _requiredString(json, 'id'),
      clientOperationId: _requiredString(json, 'clientOperationId'),
      serviceId: _nullableValue(json, 'serviceId', ServiceId.fromJson),
      action: OperationAction.fromJson(_requiredValue(json, 'action')),
      status: OperationStatus.fromJson(_requiredValue(json, 'status')),
      progress: _requiredDouble(json, 'progress'),
      message: _nullableString(json, 'message'),
      createdAt: _requiredString(json, 'createdAt'),
      updatedAt: _requiredString(json, 'updatedAt'),
      stack: _nullableObjectValue(json, 'stack', StackOperationView.fromJson),
    );
  }

  final String id;
  final String clientOperationId;
  final ServiceId? serviceId;
  final OperationAction action;
  final OperationStatus status;
  final double progress;
  final String? message;
  final String createdAt;
  final String updatedAt;
  final StackOperationView? stack;

  Map<String, dynamic> toJson() => <String, dynamic>{
    'id': id,
    'clientOperationId': clientOperationId,
    'serviceId': serviceId?.wireValue,
    'action': action.wireValue,
    'status': status.wireValue,
    'progress': progress,
    'message': message,
    'createdAt': createdAt,
    'updatedAt': updatedAt,
    'stack': stack?.toJson(),
  };
}

class StackStep {
  const StackStep({
    required this.stepId,
    required this.serviceId,
    required this.status,
    required this.forced,
    required this.reasonCode,
    required this.failureCategory,
    required this.message,
    required this.startedAt,
    required this.finishedAt,
  });

  factory StackStep.fromJson(Map<String, dynamic> json) {
    _rejectUnknownFields(json, const <String>{
      'stepId',
      'serviceId',
      'status',
      'forced',
      'reasonCode',
      'failureCategory',
      'message',
      'startedAt',
      'finishedAt',
    });
    return StackStep(
      stepId: _requiredString(json, 'stepId'),
      serviceId: ServiceId.fromJson(_requiredValue(json, 'serviceId')),
      status: StackStepStatus.fromJson(_requiredValue(json, 'status')),
      forced: _requiredBool(json, 'forced'),
      reasonCode: _nullableString(json, 'reasonCode'),
      failureCategory: _nullableValue(json, 'failureCategory', FailureCategory.fromJson),
      message: _nullableString(json, 'message'),
      startedAt: _nullableString(json, 'startedAt'),
      finishedAt: _nullableString(json, 'finishedAt'),
    );
  }

  final String stepId;
  final ServiceId serviceId;
  final StackStepStatus status;
  final bool forced;
  final String? reasonCode;
  final FailureCategory? failureCategory;
  final String? message;
  final String? startedAt;
  final String? finishedAt;

  Map<String, dynamic> toJson() => <String, dynamic>{
    'stepId': stepId,
    'serviceId': serviceId.wireValue,
    'status': status.wireValue,
    'forced': forced,
    'reasonCode': reasonCode,
    'failureCategory': failureCategory?.wireValue,
    'message': message,
    'startedAt': startedAt,
    'finishedAt': finishedAt,
  };
}

class StackChoicePrompt {
  const StackChoicePrompt({required this.reason, required this.options});

  factory StackChoicePrompt.fromJson(Map<String, dynamic> json) {
    _rejectUnknownFields(json, const <String>{'reason', 'options'});
    return StackChoicePrompt(
      reason: _requiredString(json, 'reason'),
      options: _requiredDecodedList(json, 'options', StackChoice.fromJson),
    );
  }

  final String reason;
  final List<StackChoice> options;

  Map<String, dynamic> toJson() => <String, dynamic>{
    'reason': reason,
    'options': options.map((value) => value.wireValue).toList(growable: false),
  };
}

class StackOperationView {
  const StackOperationView({
    required this.steps,
    required this.currentStepId,
    required this.choice,
  });

  factory StackOperationView.fromJson(Map<String, dynamic> json) {
    _rejectUnknownFields(json, const <String>{
      'steps',
      'currentStepId',
      'choice',
    });
    return StackOperationView(
      steps: _requiredObjectList(json, 'steps', StackStep.fromJson),
      currentStepId: _nullableString(json, 'currentStepId'),
      choice: _nullableObjectValue(json, 'choice', StackChoicePrompt.fromJson),
    );
  }

  final List<StackStep> steps;
  final String? currentStepId;
  final StackChoicePrompt? choice;

  Map<String, dynamic> toJson() => <String, dynamic>{
    'steps': steps.map((value) => value.toJson()).toList(growable: false),
    'currentStepId': currentStepId,
    'choice': choice?.toJson(),
  };
}

class ServiceOperationRequest {
  const ServiceOperationRequest({
    required this.clientOperationId,
    required this.action,
    required this.confirmation,
  });

  factory ServiceOperationRequest.fromJson(Map<String, dynamic> json) {
    _rejectUnknownFields(json, const <String>{
      'clientOperationId',
      'action',
      'confirmation',
    });
    return ServiceOperationRequest(
      clientOperationId: _requiredString(json, 'clientOperationId'),
      action: OperationAction.fromJson(_requiredValue(json, 'action')),
      confirmation: _nullableString(json, 'confirmation'),
    );
  }

  final String clientOperationId;
  final OperationAction action;
  final String? confirmation;

  Map<String, dynamic> toJson() => <String, dynamic>{
    'clientOperationId': clientOperationId,
    'action': action.wireValue,
    'confirmation': confirmation,
  };
}

class StackChoiceRequest {
  const StackChoiceRequest({
    required this.choice,
    required this.confirmation,
  });

  factory StackChoiceRequest.fromJson(Map<String, dynamic> json) {
    _rejectUnknownFields(json, const <String>{'choice', 'confirmation'});
    return StackChoiceRequest(
      choice: StackChoice.fromJson(_requiredValue(json, 'choice')),
      confirmation: _requiredString(json, 'confirmation'),
    );
  }

  final StackChoice choice;
  final String confirmation;

  Map<String, dynamic> toJson() => <String, dynamic>{
    'choice': choice.wireValue,
    'confirmation': confirmation,
  };
}

class GatewayConfiguration {
  const GatewayConfiguration({required this.port, required this.dataDirectory});

  factory GatewayConfiguration.fromJson(Map<String, dynamic> json) {
    _rejectUnknownFields(json, const <String>{'port', 'dataDirectory'});
    return GatewayConfiguration(
      port: _requiredInt(json, 'port'),
      dataDirectory: _requiredString(json, 'dataDirectory'),
    );
  }

  final int port;
  final String dataDirectory;

  Map<String, dynamic> toJson() => <String, dynamic>{
    'port': port,
    'dataDirectory': dataDirectory,
  };
}

class HostAgentConfiguration {
  const HostAgentConfiguration({
    required this.displayName,
    required this.codexCliPath,
  });

  factory HostAgentConfiguration.fromJson(Map<String, dynamic> json) {
    _rejectUnknownFields(json, const <String>{
      'displayName',
      'codexCliPath',
    });
    return HostAgentConfiguration(
      displayName: _requiredString(json, 'displayName'),
      codexCliPath: _requiredString(json, 'codexCliPath'),
    );
  }

  final String displayName;
  final String codexCliPath;

  Map<String, dynamic> toJson() => <String, dynamic>{
    'displayName': displayName,
    'codexCliPath': codexCliPath,
  };
}

class ConfigurationRevision {
  const ConfigurationRevision({
    required this.revisionId,
    required this.serviceId,
    required this.savedAt,
    required this.gateway,
    required this.hostAgent,
  });

  factory ConfigurationRevision.fromJson(Map<String, dynamic> json) {
    _rejectUnknownFields(json, const <String>{
      'revisionId',
      'serviceId',
      'savedAt',
      'gateway',
      'hostAgent',
    });
    return ConfigurationRevision(
      revisionId: _requiredInt(json, 'revisionId'),
      serviceId: ServiceId.fromJson(_requiredValue(json, 'serviceId')),
      savedAt: _requiredString(json, 'savedAt'),
      gateway: _nullableObject(json, 'gateway', GatewayConfiguration.fromJson),
      hostAgent: _nullableObject(
        json,
        'hostAgent',
        HostAgentConfiguration.fromJson,
      ),
    );
  }

  final int revisionId;
  final ServiceId serviceId;
  final String savedAt;
  final GatewayConfiguration? gateway;
  final HostAgentConfiguration? hostAgent;

  Map<String, dynamic> toJson() => <String, dynamic>{
    'revisionId': revisionId,
    'serviceId': serviceId.wireValue,
    'savedAt': savedAt,
    'gateway': gateway?.toJson(),
    'hostAgent': hostAgent?.toJson(),
  };
}

class ConfigurationAttempt {
  const ConfigurationAttempt({
    required this.id,
    required this.revisionId,
    required this.status,
    required this.failureCategory,
    required this.message,
    required this.startedAt,
    required this.finishedAt,
  });

  factory ConfigurationAttempt.fromJson(Map<String, dynamic> json) {
    _rejectUnknownFields(json, const <String>{
      'id',
      'revisionId',
      'status',
      'failureCategory',
      'message',
      'startedAt',
      'finishedAt',
    });
    return ConfigurationAttempt(
      id: _requiredString(json, 'id'),
      revisionId: _requiredInt(json, 'revisionId'),
      status: ConfigurationAttemptStatus.fromJson(_requiredValue(json, 'status')),
      failureCategory: _nullableValue(
        json,
        'failureCategory',
        FailureCategory.fromJson,
      ),
      message: _requiredString(json, 'message'),
      startedAt: _requiredString(json, 'startedAt'),
      finishedAt: _nullableString(json, 'finishedAt'),
    );
  }

  final String id;
  final int revisionId;
  final ConfigurationAttemptStatus status;
  final FailureCategory? failureCategory;
  final String message;
  final String startedAt;
  final String? finishedAt;

  Map<String, dynamic> toJson() => <String, dynamic>{
    'id': id,
    'revisionId': revisionId,
    'status': status.wireValue,
    'failureCategory': failureCategory?.wireValue,
    'message': message,
    'startedAt': startedAt,
    'finishedAt': finishedAt,
  };
}

class ServiceConfigurationState {
  const ServiceConfigurationState({
    required this.serviceId,
    required this.pending,
    required this.active,
    required this.applied,
    required this.lastKnownGood,
    required this.restartRequired,
    required this.rollbackAvailable,
    required this.failedAttempt,
  });

  factory ServiceConfigurationState.fromJson(Map<String, dynamic> json) {
    _rejectUnknownFields(json, const <String>{
      'serviceId',
      'pending',
      'active',
      'applied',
      'lastKnownGood',
      'restartRequired',
      'rollbackAvailable',
      'failedAttempt',
    });
    return ServiceConfigurationState(
      serviceId: ServiceId.fromJson(_requiredValue(json, 'serviceId')),
      pending: _nullableObject(
        json,
        'pending',
        ConfigurationRevision.fromJson,
      ),
      active: _nullableObject(json, 'active', ConfigurationRevision.fromJson),
      applied: _nullableObject(json, 'applied', ConfigurationRevision.fromJson),
      lastKnownGood: _nullableObject(
        json,
        'lastKnownGood',
        ConfigurationRevision.fromJson,
      ),
      restartRequired: _requiredBool(json, 'restartRequired'),
      rollbackAvailable: _requiredBool(json, 'rollbackAvailable'),
      failedAttempt: _nullableObject(
        json,
        'failedAttempt',
        ConfigurationAttempt.fromJson,
      ),
    );
  }

  final ServiceId serviceId;
  final ConfigurationRevision? pending;
  final ConfigurationRevision? active;
  final ConfigurationRevision? applied;
  final ConfigurationRevision? lastKnownGood;
  final bool restartRequired;
  final bool rollbackAvailable;
  final ConfigurationAttempt? failedAttempt;

  Map<String, dynamic> toJson() => <String, dynamic>{
    'serviceId': serviceId.wireValue,
    'pending': pending?.toJson(),
    'active': active?.toJson(),
    'applied': applied?.toJson(),
    'lastKnownGood': lastKnownGood?.toJson(),
    'restartRequired': restartRequired,
    'rollbackAvailable': rollbackAvailable,
    'failedAttempt': failedAttempt?.toJson(),
  };
}

class GlobalSettings {
  const GlobalSettings({
    required this.healthIntervalSeconds,
    required this.logRetentionDays,
    required this.lanAddress,
    required this.supervisorLoginStart,
  });

  factory GlobalSettings.fromJson(Map<String, dynamic> json) {
    _rejectUnknownFields(json, const <String>{
      'healthIntervalSeconds',
      'logRetentionDays',
      'lanAddress',
      'supervisorLoginStart',
    });
    return GlobalSettings(
      healthIntervalSeconds: _requiredInt(json, 'healthIntervalSeconds'),
      logRetentionDays: _requiredInt(json, 'logRetentionDays'),
      lanAddress: _nullableString(json, 'lanAddress'),
      supervisorLoginStart: _requiredBool(json, 'supervisorLoginStart'),
    );
  }

  final int healthIntervalSeconds;
  final int logRetentionDays;
  final String? lanAddress;
  final bool supervisorLoginStart;

  Map<String, dynamic> toJson() => <String, dynamic>{
    'healthIntervalSeconds': healthIntervalSeconds,
    'logRetentionDays': logRetentionDays,
    'lanAddress': lanAddress,
    'supervisorLoginStart': supervisorLoginStart,
  };
}

class GlobalSettingsState {
  const GlobalSettingsState({
    required this.revision,
    required this.updatedAt,
    required this.settings,
  });

  factory GlobalSettingsState.fromJson(Map<String, dynamic> json) {
    _rejectUnknownFields(json, const <String>{
      'revision',
      'updatedAt',
      'settings',
    });
    return GlobalSettingsState(
      revision: _requiredInt(json, 'revision'),
      updatedAt: _requiredString(json, 'updatedAt'),
      settings: GlobalSettings.fromJson(_requiredMap(json, 'settings')),
    );
  }

  final int revision;
  final String updatedAt;
  final GlobalSettings settings;

  Map<String, dynamic> toJson() => <String, dynamic>{
    'revision': revision,
    'updatedAt': updatedAt,
    'settings': settings.toJson(),
  };
}

class AuditEntry {
  const AuditEntry({
    required this.id,
    required this.sequence,
    required this.serviceId,
    required this.operationId,
    required this.clientOperationId,
    required this.action,
    required this.severity,
    required this.outcome,
    required this.occurredAt,
    required this.message,
  });

  factory AuditEntry.fromJson(Map<String, dynamic> json) {
    _rejectUnknownFields(json, const <String>{
      'id',
      'sequence',
      'serviceId',
      'operationId',
      'clientOperationId',
      'action',
      'severity',
      'outcome',
      'occurredAt',
      'message',
    });
    return AuditEntry(
      id: _requiredString(json, 'id'),
      sequence: _requiredInt(json, 'sequence'),
      serviceId: ServiceId.fromJson(_requiredValue(json, 'serviceId')),
      operationId: _requiredString(json, 'operationId'),
      clientOperationId: _requiredString(json, 'clientOperationId'),
      action: OperationAction.fromJson(_requiredValue(json, 'action')),
      severity: AuditSeverity.fromJson(_requiredValue(json, 'severity')),
      outcome: AuditOutcome.fromJson(_requiredValue(json, 'outcome')),
      occurredAt: _requiredString(json, 'occurredAt'),
      message: _requiredString(json, 'message'),
    );
  }

  final String id;
  final int sequence;
  final ServiceId serviceId;
  final String operationId;
  final String clientOperationId;
  final OperationAction action;
  final AuditSeverity severity;
  final AuditOutcome outcome;
  final String occurredAt;
  final String message;

  Map<String, dynamic> toJson() => <String, dynamic>{
    'id': id,
    'sequence': sequence,
    'serviceId': serviceId.wireValue,
    'operationId': operationId,
    'clientOperationId': clientOperationId,
    'action': action.wireValue,
    'severity': severity.wireValue,
    'outcome': outcome.wireValue,
    'occurredAt': occurredAt,
    'message': message,
  };
}

class ServiceEventPage {
  const ServiceEventPage({
    required this.items,
    required this.nextCursor,
    required this.asOfSequence,
    required this.replayFloorSequence,
    required this.replayGap,
  });

  factory ServiceEventPage.fromJson(Map<String, dynamic> json) {
    _rejectUnknownFields(json, const <String>{
      'items',
      'nextCursor',
      'asOfSequence',
      'replayFloorSequence',
      'replayGap',
    });
    return ServiceEventPage(
      items: _requiredList(json, 'items')
          .map(
            (Object? value) =>
                ServiceEvent.fromJson(value as Map<String, dynamic>),
          )
          .toList(growable: false),
      nextCursor: _nullableInt(json, 'nextCursor'),
      asOfSequence: _requiredInt(json, 'asOfSequence'),
      replayFloorSequence: _requiredInt(json, 'replayFloorSequence'),
      replayGap: _requiredBool(json, 'replayGap'),
    );
  }

  final List<ServiceEvent> items;
  final int? nextCursor;
  final int asOfSequence;
  final int replayFloorSequence;
  final bool replayGap;

  Map<String, dynamic> toJson() => <String, dynamic>{
    'items': items.map((ServiceEvent item) => item.toJson()).toList(growable: false),
    'nextCursor': nextCursor,
    'asOfSequence': asOfSequence,
    'replayFloorSequence': replayFloorSequence,
    'replayGap': replayGap,
  };
}

class AuditEntryPage {
  const AuditEntryPage({
    required this.items,
    required this.nextCursor,
    required this.asOfSequence,
    required this.replayFloorSequence,
    required this.replayGap,
  });

  factory AuditEntryPage.fromJson(Map<String, dynamic> json) {
    _rejectUnknownFields(json, const <String>{
      'items',
      'nextCursor',
      'asOfSequence',
      'replayFloorSequence',
      'replayGap',
    });
    return AuditEntryPage(
      items: _requiredList(json, 'items')
          .map(
            (Object? value) =>
                AuditEntry.fromJson(value as Map<String, dynamic>),
          )
          .toList(growable: false),
      nextCursor: _nullableInt(json, 'nextCursor'),
      asOfSequence: _requiredInt(json, 'asOfSequence'),
      replayFloorSequence: _requiredInt(json, 'replayFloorSequence'),
      replayGap: _requiredBool(json, 'replayGap'),
    );
  }

  final List<AuditEntry> items;
  final int? nextCursor;
  final int asOfSequence;
  final int replayFloorSequence;
  final bool replayGap;

  Map<String, dynamic> toJson() => <String, dynamic>{
    'items': items.map((AuditEntry item) => item.toJson()).toList(growable: false),
    'nextCursor': nextCursor,
    'asOfSequence': asOfSequence,
    'replayFloorSequence': replayFloorSequence,
    'replayGap': replayGap,
  };
}

class EventEnvelope {
  const EventEnvelope({
    required this.protocolVersion,
    required this.protocolMajor,
    required this.sequence,
    required this.eventType,
    required this.payload,
  });

  factory EventEnvelope.fromJson(Map<String, dynamic> json) {
    _rejectUnknownFields(json, const <String>{
      'protocolVersion',
      'protocolMajor',
      'sequence',
      'type',
      'payload',
    });
    return EventEnvelope(
      protocolVersion: _requiredString(json, 'protocolVersion'),
      protocolMajor: _requiredInt(json, 'protocolMajor'),
      sequence: _requiredInt(json, 'sequence'),
      eventType: EventType.fromJson(_requiredValue(json, 'type')),
      payload: _requiredMap(json, 'payload'),
    );
  }

  final String protocolVersion;
  final int protocolMajor;
  final int sequence;
  final EventType eventType;
  final Map<String, dynamic> payload;

  Map<String, dynamic> toJson() => <String, dynamic>{
    'protocolVersion': protocolVersion,
    'protocolMajor': protocolMajor,
    'sequence': sequence,
    'type': eventType.wireValue,
    'payload': payload,
  };
}

class ApiError {
  const ApiError({
    required this.code,
    required this.message,
    this.remediation,
  });

  factory ApiError.fromJson(Map<String, dynamic> json) {
    _rejectUnknownFields(json, const <String>{
      'code',
      'message',
      'remediation',
    });
    return ApiError(
      code: _requiredString(json, 'code'),
      message: _requiredString(json, 'message'),
      remediation: _nullableString(json, 'remediation'),
    );
  }

  final String code;
  final String message;
  final String? remediation;

  Map<String, dynamic> toJson() => <String, dynamic>{
    'code': code,
    'message': message,
    if (remediation != null) 'remediation': remediation,
  };
}

class ApiErrorEnvelope {
  const ApiErrorEnvelope({required this.error});

  factory ApiErrorEnvelope.fromJson(Map<String, dynamic> json) {
    _rejectUnknownFields(json, const <String>{'error'});
    return ApiErrorEnvelope(error: ApiError.fromJson(_requiredMap(json, 'error')));
  }

  final ApiError error;

  Map<String, dynamic> toJson() => <String, dynamic>{'error': error.toJson()};
}

void _rejectUnknownFields(Map<String, dynamic> json, Set<String> allowed) {
  final unknown = json.keys.where((key) => !allowed.contains(key)).toList()
    ..sort();
  if (unknown.isNotEmpty) {
    throw FormatException('Unexpected fields: ' + unknown.join(', '));
  }
}

Object? _requiredValue(Map<String, dynamic> json, String key) {
  if (!json.containsKey(key)) {
    throw FormatException('Missing field: ' + key);
  }
  return json[key];
}

List<T> _requiredDecodedList<T>(
  Map<String, dynamic> json,
  String key,
  T Function(Object? value) decode,
) {
  final value = json[key];
  if (value is! List) {
    throw FormatException('Missing or invalid list field: ' + key);
  }
  return value.map(decode).toList(growable: false);
}

String _requiredString(Map<String, dynamic> json, String key) {
  final Object? value = _requiredValue(json, key);
  if (value is! String || value.isEmpty) {
    throw FormatException('Missing or invalid string field: ' + key);
  }
  return value;
}

String? _nullableString(Map<String, dynamic> json, String key) {
  final Object? value = _requiredValue(json, key);
  if (value == null) return null;
  if (value is String) return value;
  throw FormatException('Missing or invalid nullable string field: ' + key);
}

int _requiredInt(Map<String, dynamic> json, String key) {
  final Object? value = _requiredValue(json, key);
  if (value is! int) {
    throw FormatException('Missing or invalid integer field: ' + key);
  }
  return value;
}

int? _nullableInt(Map<String, dynamic> json, String key) {
  final Object? value = _requiredValue(json, key);
  if (value == null) return null;
  if (value is int) return value;
  throw FormatException('Missing or invalid nullable integer field: ' + key);
}

double _requiredDouble(Map<String, dynamic> json, String key) {
  final Object? value = _requiredValue(json, key);
  if (value is! num) {
    throw FormatException('Missing or invalid number field: ' + key);
  }
  return value.toDouble();
}

List<T> _requiredObjectList<T>(
  Map<String, dynamic> json,
  String key,
  T Function(Map<String, dynamic>) decode,
) {
  final values = _requiredList(json, key);
  return values.map((value) {
    if (value is! Map<String, dynamic>) {
      throw FormatException('Missing or invalid object list field: ' + key);
    }
    return decode(value);
  }).toList(growable: false);
}

bool _requiredBool(Map<String, dynamic> json, String key) {
  final Object? value = _requiredValue(json, key);
  if (value is! bool) {
    throw FormatException('Missing or invalid boolean field: ' + key);
  }
  return value;
}

List<dynamic> _requiredList(Map<String, dynamic> json, String key) {
  final Object? value = _requiredValue(json, key);
  if (value is! List<dynamic>) {
    throw FormatException('Missing or invalid list field: ' + key);
  }
  return value;
}

T? _nullableObjectValue<T>(
  Map<String, dynamic> json,
  String key,
  T Function(Map<String, dynamic>) parse,
) {
  final value = _requiredValue(json, key);
  if (value == null) return null;
  if (value is Map<String, dynamic>) return parse(value);
  throw FormatException('Missing or invalid nullable object field: ' + key);
}

Map<String, dynamic>? _nullableMap(Map<String, dynamic> json, String key) {
  final Object? value = _requiredValue(json, key);
  if (value == null) return null;
  if (value is Map<String, dynamic>) return value;
  throw FormatException('Missing or invalid nullable object field: ' + key);
}

Map<String, dynamic> _requiredMap(Map<String, dynamic> json, String key) {
  final Object? value = _requiredValue(json, key);
  if (value is! Map<String, dynamic>) {
    throw FormatException('Missing or invalid object field: ' + key);
  }
  return value;
}

T? _nullableObject<T>(
  Map<String, dynamic> json,
  String key,
  T Function(Map<String, dynamic>) parse,
) {
  final Object? value = _requiredValue(json, key);
  return value == null ? null : parse(_requiredMap(json, key));
}

T? _nullableValue<T>(
  Map<String, dynamic> json,
  String key,
  T Function(Object?) parse,
) {
  final Object? value = _requiredValue(json, key);
  return value == null ? null : parse(value);
}
`;

const artifacts = {
  [path.join(root, "generated/rust/operations_contract.rs")]: rustSource,
  [path.join(root, "dart/lib/operations_protocol.dart")]: dartSource,
};

function normalizeLineEndings(value) {
  return value.replace(/\r\n/g, "\n");
}

let stale = false;
for (const [file, expected] of Object.entries(artifacts)) {
  const actual = existsSync(file) ? readFileSync(file, "utf8") : "";
  if (normalizeLineEndings(actual) === normalizeLineEndings(expected)) continue;

  stale = true;
  if (!check) {
    mkdirSync(path.dirname(file), { recursive: true });
    writeFileSync(file, expected, "utf8");
  }
}

if (check && stale) {
  console.error(
    "Operations protocol generated artifacts are stale; run pnpm --filter @gpt-remote/operations-protocol generate."
  );
  process.exit(1);
}

if (!check) {
  console.log("Generated Rust and Dart operations protocol artifacts.");
}
