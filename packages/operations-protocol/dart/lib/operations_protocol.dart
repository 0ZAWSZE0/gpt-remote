// Generated from openapi.json and websocket.schema.json.
// Run: pnpm --filter @gpt-remote/operations-protocol generate
// Do not edit by hand.

const String operationsProtocolVersion = "1.0.0";
const int operationsProtocolMajor = 1;
const String operationsProtocolMajorHeader = "X-Operations-Protocol-Major";
const String operationsSessionPath = '/v1/session';
const String operationsServicesPath = '/v1/services';
const String operationsServicePathPrefix = '/v1/services/';
const String operationsOperationPathPrefix = '/v1/operations/';
const String operationsEventsPath = '/v1/events';
const String operationsServiceConfigurationPathSuffix = '/configuration';
const String operationsGlobalSettingsPath = '/v1/settings';
const String operationsGatewayPasswordPath = '/v1/gateway/password';
const String operationsNetworkReadinessCheckPath = '/v1/network-readiness/check';
const String operationsNetworkReadinessLatestPath = '/v1/network-readiness/latest';
const String operationsServiceEventsPathSuffix = '/events';
const String operationsServiceAuditPathSuffix = '/audit';
const String operationsServiceLogsPathSuffix = '/logs';
const String hostAgentAppServerLogsPath = '/v1/app-server/logs';
const String hostAgentHealthPath = '/v1/health';
const String hostAgentAppServerPath = '/v1/app-server';
const String hostAgentServiceIdentity = 'gpt-remote-host-agent';
const List<String> operationsErrorCodes = <String>[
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

enum ServiceId {
  gateway("gateway"),
  hostAgent("host-agent"),
  codexAppServer("codex-app-server");

  const ServiceId(this.wireValue);

  final String wireValue;

  static ServiceId fromJson(Object? value) {
    return switch (value) {
      "gateway" => ServiceId.gateway,
      "host-agent" => ServiceId.hostAgent,
      "codex-app-server" => ServiceId.codexAppServer,
      _ => throw FormatException('Invalid ServiceId value.'),
    };
  }
}

enum LifecycleState {
  stopped("stopped"),
  starting("starting"),
  running("running"),
  stopping("stopping"),
  stopTimedOut("stop-timed-out"),
  failed("failed"),
  unknown("unknown");

  const LifecycleState(this.wireValue);

  final String wireValue;

  static LifecycleState fromJson(Object? value) {
    return switch (value) {
      "stopped" => LifecycleState.stopped,
      "starting" => LifecycleState.starting,
      "running" => LifecycleState.running,
      "stopping" => LifecycleState.stopping,
      "stop-timed-out" => LifecycleState.stopTimedOut,
      "failed" => LifecycleState.failed,
      "unknown" => LifecycleState.unknown,
      _ => throw FormatException('Invalid LifecycleState value.'),
    };
  }
}

enum HealthState {
  healthy("healthy"),
  unhealthy("unhealthy"),
  unknown("unknown");

  const HealthState(this.wireValue);

  final String wireValue;

  static HealthState fromJson(Object? value) {
    return switch (value) {
      "healthy" => HealthState.healthy,
      "unhealthy" => HealthState.unhealthy,
      "unknown" => HealthState.unknown,
      _ => throw FormatException('Invalid HealthState value.'),
    };
  }
}

enum DesiredState {
  running("running"),
  stopped("stopped");

  const DesiredState(this.wireValue);

  final String wireValue;

  static DesiredState fromJson(Object? value) {
    return switch (value) {
      "running" => DesiredState.running,
      "stopped" => DesiredState.stopped,
      _ => throw FormatException('Invalid DesiredState value.'),
    };
  }
}

enum GatewayConnectivity {
  connected("connected"),
  disconnected("disconnected"),
  unknown("unknown");

  const GatewayConnectivity(this.wireValue);

  final String wireValue;

  static GatewayConnectivity fromJson(Object? value) {
    return switch (value) {
      "connected" => GatewayConnectivity.connected,
      "disconnected" => GatewayConnectivity.disconnected,
      "unknown" => GatewayConnectivity.unknown,
      _ => throw FormatException('Invalid GatewayConnectivity value.'),
    };
  }
}

enum AppServerInitializationState {
  notStarted("not-started"),
  initializing("initializing"),
  initialized("initialized"),
  failed("failed");

  const AppServerInitializationState(this.wireValue);

  final String wireValue;

  static AppServerInitializationState fromJson(Object? value) {
    return switch (value) {
      "not-started" => AppServerInitializationState.notStarted,
      "initializing" => AppServerInitializationState.initializing,
      "initialized" => AppServerInitializationState.initialized,
      "failed" => AppServerInitializationState.failed,
      _ => throw FormatException('Invalid AppServerInitializationState value.'),
    };
  }
}

enum StackSummary {
  healthy("healthy"),
  degraded("degraded"),
  unhealthy("unhealthy"),
  stopped("stopped"),
  unknown("unknown");

  const StackSummary(this.wireValue);

  final String wireValue;

  static StackSummary fromJson(Object? value) {
    return switch (value) {
      "healthy" => StackSummary.healthy,
      "degraded" => StackSummary.degraded,
      "unhealthy" => StackSummary.unhealthy,
      "stopped" => StackSummary.stopped,
      "unknown" => StackSummary.unknown,
      _ => throw FormatException('Invalid StackSummary value.'),
    };
  }
}

enum FailureCategory {
  gatewayUnreachable("gateway_unreachable"),
  gatewayInvalidResponse("gateway_invalid_response"),
  hostAgentInvalidResponse("host_agent_invalid_response"),
  hostAgentUnreachable("host_agent_unreachable"),
  hostAgentGatewayDisconnected("host_agent_gateway_disconnected"),
  codexCliMissing("codex_cli_missing"),
  codexNotAuthenticated("codex_not_authenticated"),
  appServerStartFailed("app_server_start_failed"),
  appServerCrashed("app_server_crashed"),
  appServerIncompatible("app_server_incompatible"),
  configurationInvalid("configuration_invalid"),
  insufficientPrivileges("insufficient_privileges"),
  unknownFailure("unknown_failure");

  const FailureCategory(this.wireValue);

  final String wireValue;

  static FailureCategory fromJson(Object? value) {
    return switch (value) {
      "gateway_unreachable" => FailureCategory.gatewayUnreachable,
      "gateway_invalid_response" => FailureCategory.gatewayInvalidResponse,
      "host_agent_invalid_response" => FailureCategory.hostAgentInvalidResponse,
      "host_agent_unreachable" => FailureCategory.hostAgentUnreachable,
      "host_agent_gateway_disconnected" => FailureCategory.hostAgentGatewayDisconnected,
      "codex_cli_missing" => FailureCategory.codexCliMissing,
      "codex_not_authenticated" => FailureCategory.codexNotAuthenticated,
      "app_server_start_failed" => FailureCategory.appServerStartFailed,
      "app_server_crashed" => FailureCategory.appServerCrashed,
      "app_server_incompatible" => FailureCategory.appServerIncompatible,
      "configuration_invalid" => FailureCategory.configurationInvalid,
      "insufficient_privileges" => FailureCategory.insufficientPrivileges,
      "unknown_failure" => FailureCategory.unknownFailure,
      _ => throw FormatException('Invalid FailureCategory value.'),
    };
  }
}

enum InstanceKind {
  managed("managed"),
  unmanaged("unmanaged");

  const InstanceKind(this.wireValue);

  final String wireValue;

  static InstanceKind fromJson(Object? value) {
    return switch (value) {
      "managed" => InstanceKind.managed,
      "unmanaged" => InstanceKind.unmanaged,
      _ => throw FormatException('Invalid InstanceKind value.'),
    };
  }
}

enum OperationAction {
  inspect("inspect"),
  start("start"),
  stop("stop"),
  restart("restart"),
  forceStop("force-stop"),
  rollback("rollback"),
  startAll("start-all"),
  stopAll("stop-all");

  const OperationAction(this.wireValue);

  final String wireValue;

  static OperationAction fromJson(Object? value) {
    return switch (value) {
      "inspect" => OperationAction.inspect,
      "start" => OperationAction.start,
      "stop" => OperationAction.stop,
      "restart" => OperationAction.restart,
      "force-stop" => OperationAction.forceStop,
      "rollback" => OperationAction.rollback,
      "start-all" => OperationAction.startAll,
      "stop-all" => OperationAction.stopAll,
      _ => throw FormatException('Invalid OperationAction value.'),
    };
  }
}

enum OperationStatus {
  queued("queued"),
  running("running"),
  waitingForUserChoice("waiting-for-user-choice"),
  succeeded("succeeded"),
  failed("failed"),
  cancelled("cancelled"),
  stopTimedOut("stop-timed-out");

  const OperationStatus(this.wireValue);

  final String wireValue;

  static OperationStatus fromJson(Object? value) {
    return switch (value) {
      "queued" => OperationStatus.queued,
      "running" => OperationStatus.running,
      "waiting-for-user-choice" => OperationStatus.waitingForUserChoice,
      "succeeded" => OperationStatus.succeeded,
      "failed" => OperationStatus.failed,
      "cancelled" => OperationStatus.cancelled,
      "stop-timed-out" => OperationStatus.stopTimedOut,
      _ => throw FormatException('Invalid OperationStatus value.'),
    };
  }
}

enum StackStepStatus {
  pending("pending"),
  running("running"),
  succeeded("succeeded"),
  failed("failed"),
  skipped("skipped"),
  stopTimedOut("stop-timed-out"),
  cancelled("cancelled");

  const StackStepStatus(this.wireValue);

  final String wireValue;

  static StackStepStatus fromJson(Object? value) {
    return switch (value) {
      "pending" => StackStepStatus.pending,
      "running" => StackStepStatus.running,
      "succeeded" => StackStepStatus.succeeded,
      "failed" => StackStepStatus.failed,
      "skipped" => StackStepStatus.skipped,
      "stop-timed-out" => StackStepStatus.stopTimedOut,
      "cancelled" => StackStepStatus.cancelled,
      _ => throw FormatException('Invalid StackStepStatus value.'),
    };
  }
}

enum StackChoice {
  forceStop("force-stop"),
  continueWithoutGateway("continue-without-gateway");

  const StackChoice(this.wireValue);

  final String wireValue;

  static StackChoice fromJson(Object? value) {
    return switch (value) {
      "force-stop" => StackChoice.forceStop,
      "continue-without-gateway" => StackChoice.continueWithoutGateway,
      _ => throw FormatException('Invalid StackChoice value.'),
    };
  }
}

enum ConfigurationAttemptStatus {
  awaitingHealth("awaiting-health"),
  succeeded("succeeded"),
  failed("failed"),
  interrupted("interrupted");

  const ConfigurationAttemptStatus(this.wireValue);

  final String wireValue;

  static ConfigurationAttemptStatus fromJson(Object? value) {
    return switch (value) {
      "awaiting-health" => ConfigurationAttemptStatus.awaitingHealth,
      "succeeded" => ConfigurationAttemptStatus.succeeded,
      "failed" => ConfigurationAttemptStatus.failed,
      "interrupted" => ConfigurationAttemptStatus.interrupted,
      _ => throw FormatException('Invalid ConfigurationAttemptStatus value.'),
    };
  }
}

enum AuditSeverity {
  high("high");

  const AuditSeverity(this.wireValue);

  final String wireValue;

  static AuditSeverity fromJson(Object? value) {
    return switch (value) {
      "high" => AuditSeverity.high,
      _ => throw FormatException('Invalid AuditSeverity value.'),
    };
  }
}

enum AuditOutcome {
  succeeded("succeeded"),
  failed("failed");

  const AuditOutcome(this.wireValue);

  final String wireValue;

  static AuditOutcome fromJson(Object? value) {
    return switch (value) {
      "succeeded" => AuditOutcome.succeeded,
      "failed" => AuditOutcome.failed,
      _ => throw FormatException('Invalid AuditOutcome value.'),
    };
  }
}

enum EventType {
  snapshot("snapshot"),
  serviceObservation("service.observation"),
  operation("operation"),
  serviceEvent("service.event"),
  logExcerpt("log.excerpt"),
  notification("notification"),
  networkReadiness("network.readiness"),
  auditEntry("audit.entry");

  const EventType(this.wireValue);

  final String wireValue;

  static EventType fromJson(Object? value) {
    return switch (value) {
      "snapshot" => EventType.snapshot,
      "service.observation" => EventType.serviceObservation,
      "operation" => EventType.operation,
      "service.event" => EventType.serviceEvent,
      "log.excerpt" => EventType.logExcerpt,
      "notification" => EventType.notification,
      "network.readiness" => EventType.networkReadiness,
      "audit.entry" => EventType.auditEntry,
      _ => throw FormatException('Invalid EventType value.'),
    };
  }
}

enum ServiceEventKind {
  lifecycle("lifecycle"),
  health("health"),
  process("process");

  const ServiceEventKind(this.wireValue);

  final String wireValue;

  static ServiceEventKind fromJson(Object? value) {
    return switch (value) {
      "lifecycle" => ServiceEventKind.lifecycle,
      "health" => ServiceEventKind.health,
      "process" => ServiceEventKind.process,
      _ => throw FormatException('Invalid ServiceEventKind value.'),
    };
  }
}

enum LogStream {
  stdout("stdout"),
  stderr("stderr");

  const LogStream(this.wireValue);

  final String wireValue;

  static LogStream fromJson(Object? value) {
    return switch (value) {
      "stdout" => LogStream.stdout,
      "stderr" => LogStream.stderr,
      _ => throw FormatException('Invalid LogStream value.'),
    };
  }
}

enum LogGapReason {
  processRestart("process-restart"),
  relayOverflow("relay-overflow"),
  supervisorRestart("supervisor-restart"),
  retention("retention"),
  collectorLag("collector-lag");

  const LogGapReason(this.wireValue);

  final String wireValue;

  static LogGapReason fromJson(Object? value) {
    return switch (value) {
      "process-restart" => LogGapReason.processRestart,
      "relay-overflow" => LogGapReason.relayOverflow,
      "supervisor-restart" => LogGapReason.supervisorRestart,
      "retention" => LogGapReason.retention,
      "collector-lag" => LogGapReason.collectorLag,
      _ => throw FormatException('Invalid LogGapReason value.'),
    };
  }
}

enum EventSeverity {
  info("info"),
  warning("warning"),
  error("error");

  const EventSeverity(this.wireValue);

  final String wireValue;

  static EventSeverity fromJson(Object? value) {
    return switch (value) {
      "info" => EventSeverity.info,
      "warning" => EventSeverity.warning,
      "error" => EventSeverity.error,
      _ => throw FormatException('Invalid EventSeverity value.'),
    };
  }
}

enum HealthProbeResult {
  healthy("healthy"),
  unhealthy("unhealthy");

  const HealthProbeResult(this.wireValue);

  final String wireValue;

  static HealthProbeResult fromJson(Object? value) {
    return switch (value) {
      "healthy" => HealthProbeResult.healthy,
      "unhealthy" => HealthProbeResult.unhealthy,
      _ => throw FormatException('Invalid HealthProbeResult value.'),
    };
  }
}

enum SettingEffectStatus {
  applied("applied"),
  failed("failed"),
  unsupported("unsupported");

  const SettingEffectStatus(this.wireValue);

  final String wireValue;

  static SettingEffectStatus fromJson(Object? value) {
    return switch (value) {
      "applied" => SettingEffectStatus.applied,
      "failed" => SettingEffectStatus.failed,
      "unsupported" => SettingEffectStatus.unsupported,
      _ => throw FormatException('Invalid SettingEffectStatus value.'),
    };
  }
}

enum NetworkReadinessOverall {
  pass("pass"),
  partial("partial"),
  insufficientPrivileges("insufficient_privileges"),
  fail("fail");

  const NetworkReadinessOverall(this.wireValue);

  final String wireValue;

  static NetworkReadinessOverall fromJson(Object? value) {
    return switch (value) {
      "pass" => NetworkReadinessOverall.pass,
      "partial" => NetworkReadinessOverall.partial,
      "insufficient_privileges" => NetworkReadinessOverall.insufficientPrivileges,
      "fail" => NetworkReadinessOverall.fail,
      _ => throw FormatException('Invalid NetworkReadinessOverall value.'),
    };
  }
}

enum NetworkReadinessCheckStatus {
  pass("pass"),
  partial("partial"),
  insufficientPrivileges("insufficient_privileges"),
  fail("fail");

  const NetworkReadinessCheckStatus(this.wireValue);

  final String wireValue;

  static NetworkReadinessCheckStatus fromJson(Object? value) {
    return switch (value) {
      "pass" => NetworkReadinessCheckStatus.pass,
      "partial" => NetworkReadinessCheckStatus.partial,
      "insufficient_privileges" => NetworkReadinessCheckStatus.insufficientPrivileges,
      "fail" => NetworkReadinessCheckStatus.fail,
      _ => throw FormatException('Invalid NetworkReadinessCheckStatus value.'),
    };
  }
}

enum NetworkReadinessPrivilege {
  elevated("elevated"),
  standard("standard");

  const NetworkReadinessPrivilege(this.wireValue);

  final String wireValue;

  static NetworkReadinessPrivilege fromJson(Object? value) {
    return switch (value) {
      "elevated" => NetworkReadinessPrivilege.elevated,
      "standard" => NetworkReadinessPrivilege.standard,
      _ => throw FormatException('Invalid NetworkReadinessPrivilege value.'),
    };
  }
}

enum NetworkReadinessActionKind {
  instruction("instruction"),
  action("action");

  const NetworkReadinessActionKind(this.wireValue);

  final String wireValue;

  static NetworkReadinessActionKind fromJson(Object? value) {
    return switch (value) {
      "instruction" => NetworkReadinessActionKind.instruction,
      "action" => NetworkReadinessActionKind.action,
      _ => throw FormatException('Invalid NetworkReadinessActionKind value.'),
    };
  }
}

enum NetworkReadinessFailureCategory {
  targetInvalid("target_invalid"),
  networkUnavailable("network_unavailable"),
  listenerMissing("listener_missing"),
  healthUnreachable("health_unreachable"),
  firewallUnavailable("firewall_unavailable"),
  firewallMisconfigured("firewall_misconfigured"),
  publicExposure("public_exposure"),
  preflightIncomplete("preflight_incomplete"),
  insufficientPrivileges("insufficient_privileges");

  const NetworkReadinessFailureCategory(this.wireValue);

  final String wireValue;

  static NetworkReadinessFailureCategory fromJson(Object? value) {
    return switch (value) {
      "target_invalid" => NetworkReadinessFailureCategory.targetInvalid,
      "network_unavailable" => NetworkReadinessFailureCategory.networkUnavailable,
      "listener_missing" => NetworkReadinessFailureCategory.listenerMissing,
      "health_unreachable" => NetworkReadinessFailureCategory.healthUnreachable,
      "firewall_unavailable" => NetworkReadinessFailureCategory.firewallUnavailable,
      "firewall_misconfigured" => NetworkReadinessFailureCategory.firewallMisconfigured,
      "public_exposure" => NetworkReadinessFailureCategory.publicExposure,
      "preflight_incomplete" => NetworkReadinessFailureCategory.preflightIncomplete,
      "insufficient_privileges" => NetworkReadinessFailureCategory.insufficientPrivileges,
      _ => throw FormatException('Invalid NetworkReadinessFailureCategory value.'),
    };
  }
}

enum ErrorCode {
  confirmationRequired("confirmation_required"),
  forceStopRequired("force_stop_required"),
  invalidConfiguration("invalid_configuration"),
  invalidOperation("invalid_operation"),
  networkPreflightUnavailable("network_preflight_unavailable"),
  notAuthorized("not_authorized"),
  operationInProgress("operation_in_progress"),
  operationNotSupported("operation_not_supported"),
  protocolIncompatible("protocol_incompatible"),
  rollbackUnavailable("rollback_unavailable"),
  serviceNotFound("service_not_found"),
  staleOperation("stale_operation"),
  supervisorUnavailable("supervisor_unavailable"),
  unmanagedInstancePresent("unmanaged_instance_present"),
  operationNotFound("operation_not_found"),
  operationTerminal("operation_terminal"),
  operationTooLate("operation_too_late"),
  gatewayPasswordUnavailable("gateway_password_unavailable"),
  gatewayPasswordUpdateFailed("gateway_password_update_failed"),
  invalidCurrentPassword("invalid_current_password"),
  invalidPasswordPayload("invalid_password_payload"),
  passwordTooShort("password_too_short");

  const ErrorCode(this.wireValue);

  final String wireValue;

  static ErrorCode fromJson(Object? value) {
    return switch (value) {
      "confirmation_required" => ErrorCode.confirmationRequired,
      "force_stop_required" => ErrorCode.forceStopRequired,
      "invalid_configuration" => ErrorCode.invalidConfiguration,
      "invalid_operation" => ErrorCode.invalidOperation,
      "network_preflight_unavailable" => ErrorCode.networkPreflightUnavailable,
      "not_authorized" => ErrorCode.notAuthorized,
      "operation_in_progress" => ErrorCode.operationInProgress,
      "operation_not_supported" => ErrorCode.operationNotSupported,
      "protocol_incompatible" => ErrorCode.protocolIncompatible,
      "rollback_unavailable" => ErrorCode.rollbackUnavailable,
      "service_not_found" => ErrorCode.serviceNotFound,
      "stale_operation" => ErrorCode.staleOperation,
      "supervisor_unavailable" => ErrorCode.supervisorUnavailable,
      "unmanaged_instance_present" => ErrorCode.unmanagedInstancePresent,
      "operation_not_found" => ErrorCode.operationNotFound,
      "operation_terminal" => ErrorCode.operationTerminal,
      "operation_too_late" => ErrorCode.operationTooLate,
      "gateway_password_unavailable" => ErrorCode.gatewayPasswordUnavailable,
      "gateway_password_update_failed" => ErrorCode.gatewayPasswordUpdateFailed,
      "invalid_current_password" => ErrorCode.invalidCurrentPassword,
      "invalid_password_payload" => ErrorCode.invalidPasswordPayload,
      "password_too_short" => ErrorCode.passwordTooShort,
      _ => throw FormatException('Invalid ErrorCode value.'),
    };
  }
}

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
    this.activeTurnCount = 0,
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
      'activeTurnCount',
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
      activeTurnCount: _defaultedInt(json, 'activeTurnCount'),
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
  final int activeTurnCount;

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
    'activeTurnCount': activeTurnCount,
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
    this.activeTurnCount = 0,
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
      'activeTurnCount',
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
      activeTurnCount: _defaultedInt(json, 'activeTurnCount'),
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
  final int activeTurnCount;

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
    'activeTurnCount': activeTurnCount,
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

class OperationCancelRequest {
  const OperationCancelRequest();

  factory OperationCancelRequest.fromJson(Map<String, dynamic> json) {
    _rejectUnknownFields(json, const <String>{});
    return const OperationCancelRequest();
  }

  Map<String, dynamic> toJson() => <String, dynamic>{};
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

class SettingEffect {
  const SettingEffect({required this.status, required this.message});

  factory SettingEffect.fromJson(Map<String, dynamic> json) {
    _rejectUnknownFields(json, const <String>{'status', 'message'});
    return SettingEffect(
      status: SettingEffectStatus.fromJson(_requiredValue(json, 'status')),
      message: _requiredString(json, 'message'),
    );
  }

  final SettingEffectStatus status;
  final String message;

  Map<String, dynamic> toJson() => <String, dynamic>{
    'status': status.wireValue,
    'message': message,
  };
}

class StartupSettingEffect {
  const StartupSettingEffect({
    required this.requested,
    required this.observed,
    required this.status,
    required this.message,
  });

  factory StartupSettingEffect.fromJson(Map<String, dynamic> json) {
    _rejectUnknownFields(json, const <String>{
      'requested',
      'observed',
      'status',
      'message',
    });
    return StartupSettingEffect(
      requested: _requiredBool(json, 'requested'),
      observed: _nullableBool(json, 'observed'),
      status: SettingEffectStatus.fromJson(_requiredValue(json, 'status')),
      message: _requiredString(json, 'message'),
    );
  }

  final bool requested;
  final bool? observed;
  final SettingEffectStatus status;
  final String message;

  Map<String, dynamic> toJson() => <String, dynamic>{
    'requested': requested,
    'observed': observed,
    'status': status.wireValue,
    'message': message,
  };
}

class GlobalSettingsEffects {
  const GlobalSettingsEffects({
    required this.healthInterval,
    required this.logRetention,
    required this.supervisorLoginStart,
    required this.operationsAppLoginStart,
  });

  factory GlobalSettingsEffects.fromJson(Map<String, dynamic> json) {
    _rejectUnknownFields(json, const <String>{
      'healthInterval',
      'logRetention',
      'supervisorLoginStart',
      'operationsAppLoginStart',
    });
    return GlobalSettingsEffects(
      healthInterval: SettingEffect.fromJson(
        _requiredMap(json, 'healthInterval'),
      ),
      logRetention: SettingEffect.fromJson(
        _requiredMap(json, 'logRetention'),
      ),
      supervisorLoginStart: StartupSettingEffect.fromJson(
        _requiredMap(json, 'supervisorLoginStart'),
      ),
      operationsAppLoginStart: StartupSettingEffect.fromJson(
        _requiredMap(json, 'operationsAppLoginStart'),
      ),
    );
  }

  final SettingEffect healthInterval;
  final SettingEffect logRetention;
  final StartupSettingEffect supervisorLoginStart;
  final StartupSettingEffect operationsAppLoginStart;

  Map<String, dynamic> toJson() => <String, dynamic>{
    'healthInterval': healthInterval.toJson(),
    'logRetention': logRetention.toJson(),
    'supervisorLoginStart': supervisorLoginStart.toJson(),
    'operationsAppLoginStart': operationsAppLoginStart.toJson(),
  };
}

class GlobalSettings {
  const GlobalSettings({
    required this.healthIntervalSeconds,
    required this.logRetentionDays,
    required this.lanAddress,
    required this.supervisorLoginStart,
    required this.operationsAppLoginStart,
  });

  factory GlobalSettings.fromJson(Map<String, dynamic> json) {
    _rejectUnknownFields(json, const <String>{
      'healthIntervalSeconds',
      'logRetentionDays',
      'lanAddress',
      'supervisorLoginStart',
      'operationsAppLoginStart',
    });
    return GlobalSettings(
      healthIntervalSeconds: _requiredInt(json, 'healthIntervalSeconds'),
      logRetentionDays: _requiredInt(json, 'logRetentionDays'),
      lanAddress: _nullableString(json, 'lanAddress'),
      supervisorLoginStart: _requiredBool(json, 'supervisorLoginStart'),
      operationsAppLoginStart: _requiredBool(
        json,
        'operationsAppLoginStart',
      ),
    );
  }

  final int healthIntervalSeconds;
  final int logRetentionDays;
  final String? lanAddress;
  final bool supervisorLoginStart;
  final bool operationsAppLoginStart;

  Map<String, dynamic> toJson() => <String, dynamic>{
    'healthIntervalSeconds': healthIntervalSeconds,
    'logRetentionDays': logRetentionDays,
    'lanAddress': lanAddress,
    'supervisorLoginStart': supervisorLoginStart,
    'operationsAppLoginStart': operationsAppLoginStart,
  };
}

class GlobalSettingsState {
  const GlobalSettingsState({
    required this.revision,
    required this.updatedAt,
    required this.settings,
    required this.effects,
  });

  factory GlobalSettingsState.fromJson(Map<String, dynamic> json) {
    _rejectUnknownFields(json, const <String>{
      'revision',
      'updatedAt',
      'settings',
      'effects',
    });
    return GlobalSettingsState(
      revision: _requiredInt(json, 'revision'),
      updatedAt: _requiredString(json, 'updatedAt'),
      settings: GlobalSettings.fromJson(_requiredMap(json, 'settings')),
      effects: GlobalSettingsEffects.fromJson(_requiredMap(json, 'effects')),
    );
  }

  final int revision;
  final String updatedAt;
  final GlobalSettings settings;
  final GlobalSettingsEffects effects;

  Map<String, dynamic> toJson() => <String, dynamic>{
    'revision': revision,
    'updatedAt': updatedAt,
    'settings': settings.toJson(),
    'effects': effects.toJson(),
  };
}

class GatewayPasswordStatus {
  const GatewayPasswordStatus({
    required this.configured,
    required this.password,
  });

  factory GatewayPasswordStatus.fromJson(Map<String, dynamic> json) {
    _rejectUnknownFields(json, const <String>{'configured', 'password'});
    return GatewayPasswordStatus(
      configured: _requiredBool(json, 'configured'),
      password: _nullableString(json, 'password'),
    );
  }

  final bool configured;
  final String? password;

  Map<String, dynamic> toJson() => <String, dynamic>{
    'configured': configured,
    'password': password,
  };

  @override
  String toString() {
    return 'GatewayPasswordStatus(configured: $configured, password: <redacted>)';
  }
}

class GatewayPasswordUpdateRequest {
  const GatewayPasswordUpdateRequest({
    this.currentPassword,
    required this.newPassword,
  });

  factory GatewayPasswordUpdateRequest.fromJson(Map<String, dynamic> json) {
    _rejectUnknownFields(json, const <String>{
      'currentPassword',
      'newPassword',
    });
    return GatewayPasswordUpdateRequest(
      currentPassword: _nullableString(json, 'currentPassword'),
      newPassword: _requiredString(json, 'newPassword'),
    );
  }

  final String? currentPassword;
  final String newPassword;

  Map<String, dynamic> toJson() => <String, dynamic>{
    if (currentPassword != null) 'currentPassword': currentPassword,
    'newPassword': newPassword,
  };

  @override
  String toString() {
    return 'GatewayPasswordUpdateRequest(currentPassword: <redacted>, '
        'newPassword: <redacted>)';
  }
}

class NetworkReadinessInput {
  const NetworkReadinessInput({
    required this.lanAddress,
    required this.gatewayPort,
  });

  factory NetworkReadinessInput.fromJson(Map<String, dynamic> json) {
    _rejectUnknownFields(json, const <String>{'lanAddress', 'gatewayPort'});
    return NetworkReadinessInput(
      lanAddress: _requiredString(json, 'lanAddress'),
      gatewayPort: _requiredInt(json, 'gatewayPort'),
    );
  }

  final String lanAddress;
  final int gatewayPort;

  Map<String, dynamic> toJson() => <String, dynamic>{
    'lanAddress': lanAddress,
    'gatewayPort': gatewayPort,
  };
}

class NetworkReadinessAction {
  const NetworkReadinessAction({
    required this.actionId,
    required this.kind,
    required this.text,
    required this.command,
    required this.requiresElevation,
  });

  factory NetworkReadinessAction.fromJson(Map<String, dynamic> json) {
    _rejectUnknownFields(json, const <String>{
      'actionId',
      'kind',
      'text',
      'command',
      'requiresElevation',
    });
    return NetworkReadinessAction(
      actionId: _requiredString(json, 'actionId'),
      kind: NetworkReadinessActionKind.fromJson(_requiredValue(json, 'kind')),
      text: _requiredString(json, 'text'),
      command: _nullableString(json, 'command'),
      requiresElevation: _requiredBool(json, 'requiresElevation'),
    );
  }

  final String actionId;
  final NetworkReadinessActionKind kind;
  final String text;
  final String? command;
  final bool requiresElevation;

  Map<String, dynamic> toJson() => <String, dynamic>{
    'actionId': actionId,
    'kind': kind.wireValue,
    'text': text,
    'command': command,
    'requiresElevation': requiresElevation,
  };
}

class NetworkReadinessCheck {
  const NetworkReadinessCheck({
    required this.id,
    required this.status,
    required this.failureCategory,
    required this.summary,
    required this.evidence,
    required this.nextActions,
  });

  factory NetworkReadinessCheck.fromJson(Map<String, dynamic> json) {
    _rejectUnknownFields(json, const <String>{
      'id',
      'status',
      'failureCategory',
      'summary',
      'evidence',
      'nextActions',
    });
    return NetworkReadinessCheck(
      id: _requiredString(json, 'id'),
      status: NetworkReadinessCheckStatus.fromJson(
        _requiredValue(json, 'status'),
      ),
      failureCategory: _nullableValue(
        json,
        'failureCategory',
        NetworkReadinessFailureCategory.fromJson,
      ),
      summary: _requiredString(json, 'summary'),
      evidence: _requiredMap(json, 'evidence'),
      nextActions: _requiredObjectList(
        json,
        'nextActions',
        NetworkReadinessAction.fromJson,
      ),
    );
  }

  final String id;
  final NetworkReadinessCheckStatus status;
  final NetworkReadinessFailureCategory? failureCategory;
  final String summary;
  final Map<String, dynamic> evidence;
  final List<NetworkReadinessAction> nextActions;

  Map<String, dynamic> toJson() => <String, dynamic>{
    'id': id,
    'status': status.wireValue,
    'failureCategory': failureCategory?.wireValue,
    'summary': summary,
    'evidence': evidence,
    'nextActions': nextActions
        .map((NetworkReadinessAction action) => action.toJson())
        .toList(growable: false),
  };
}

class NetworkReadinessReport {
  const NetworkReadinessReport({
    required this.schemaVersion,
    required this.checkedAt,
    required this.input,
    required this.overall,
    required this.privilege,
    required this.checks,
  });

  factory NetworkReadinessReport.fromJson(Map<String, dynamic> json) {
    _rejectUnknownFields(json, const <String>{
      'schemaVersion',
      'checkedAt',
      'input',
      'overall',
      'privilege',
      'checks',
    });
    return NetworkReadinessReport(
      schemaVersion: _requiredInt(json, 'schemaVersion'),
      checkedAt: _requiredString(json, 'checkedAt'),
      input: NetworkReadinessInput.fromJson(_requiredMap(json, 'input')),
      overall: NetworkReadinessOverall.fromJson(_requiredValue(json, 'overall')),
      privilege: NetworkReadinessPrivilege.fromJson(
        _requiredValue(json, 'privilege'),
      ),
      checks: _requiredObjectList(
        json,
        'checks',
        NetworkReadinessCheck.fromJson,
      ),
    );
  }

  final int schemaVersion;
  final String checkedAt;
  final NetworkReadinessInput input;
  final NetworkReadinessOverall overall;
  final NetworkReadinessPrivilege privilege;
  final List<NetworkReadinessCheck> checks;

  Map<String, dynamic> toJson() => <String, dynamic>{
    'schemaVersion': schemaVersion,
    'checkedAt': checkedAt,
    'input': input.toJson(),
    'overall': overall.wireValue,
    'privilege': privilege.wireValue,
    'checks': checks
        .map((NetworkReadinessCheck check) => check.toJson())
        .toList(growable: false),
  };
}

class NetworkReadinessState {
  const NetworkReadinessState({
    required this.result,
    required this.sequence,
    required this.inputHash,
    required this.stale,
  });

  factory NetworkReadinessState.fromJson(Map<String, dynamic> json) {
    _rejectUnknownFields(json, const <String>{
      'result',
      'sequence',
      'inputHash',
      'stale',
    });
    return NetworkReadinessState(
      result: _nullableObject(
        json,
        'result',
        NetworkReadinessReport.fromJson,
      ),
      sequence: _nullableInt(json, 'sequence'),
      inputHash: _nullableString(json, 'inputHash'),
      stale: _requiredBool(json, 'stale'),
    );
  }

  final NetworkReadinessReport? result;
  final int? sequence;
  final String? inputHash;
  final bool stale;

  Map<String, dynamic> toJson() => <String, dynamic>{
    'result': result?.toJson(),
    'sequence': sequence,
    'inputHash': inputHash,
    'stale': stale,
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

int _defaultedInt(Map<String, dynamic> json, String key, {int defaultValue = 0}) {
  if (!json.containsKey(key) || json[key] == null) return defaultValue;
  final Object? value = json[key];
  if (value is int) return value;
  throw FormatException('Missing or invalid integer field: ' + key);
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

bool? _nullableBool(Map<String, dynamic> json, String key) {
  final Object? value = _requiredValue(json, key);
  if (value == null) return null;
  if (value is bool) return value;
  throw FormatException('Missing or invalid nullable boolean field: ' + key);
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
