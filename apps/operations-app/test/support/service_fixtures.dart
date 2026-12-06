import 'dart:async';

import 'package:gpt_remote_operations/session/supervisor_connector.dart';
import 'package:gpt_remote_operations/session/supervisor_configuration_client.dart';
import 'package:gpt_remote_operations/session/supervisor_observation_client.dart';
import 'package:gpt_remote_operations/session/supervisor_operation_client.dart';
import 'package:operations_protocol/operations_protocol.dart';

const String testProtocolVersion = '1.0.0';
const String testInstanceId = '11111111-2222-4333-8444-555555555555';
const String testSupervisorToken =
    'test-session-token-abcdefghijklmnopqrstuvwxyz0123456789';
const String testStartedAt = '2026-11-27T10:20:30.000Z';
const String testDescriptorPath =
    r'C:\\Users\\Owner\\AppData\\Local\\GPT Remote Operations\\run\\supervisor-session.json';

SessionDescriptor testSessionDescriptor({int port = 53124}) {
  return SessionDescriptor(
    protocolVersion: testProtocolVersion,
    protocolMajor: operationsProtocolMajor,
    instanceId: testInstanceId,
    pid: 4242,
    port: port,
    token: testSupervisorToken,
    startedAt: testStartedAt,
  );
}

ConnectedSupervisorSession testConnectedSession({int port = 53124}) {
  return ConnectedSupervisorSession(
    handshake: const SessionHandshake(
      protocolVersion: testProtocolVersion,
      protocolMajor: operationsProtocolMajor,
      instanceId: testInstanceId,
      supervisorVersion: '0.1.0',
      pid: 4242,
      startedAt: testStartedAt,
    ),
    descriptor: testSessionDescriptor(port: port),
    descriptorPath: testDescriptorPath,
  );
}

ServiceObservation testGatewayObservation({
  ServiceId serviceId = ServiceId.gateway,
  ServiceId? parentServiceId,
  LifecycleState lifecycleState = LifecycleState.running,
  HealthState healthState = HealthState.healthy,
  DesiredState desiredState = DesiredState.running,
  FailureCategory? failureCategory,
  AppServerInitializationState? initializationState,
  GatewayConnectivity? gatewayConnectivity,
  InstanceKind? instanceKind = InstanceKind.managed,
  HealthEvidence? healthEvidence,
  String? currentOperationId,
  int activeTurnCount = 0,
}) {
  return ServiceObservation(
    serviceId: serviceId,
    parentServiceId: parentServiceId,
    lifecycleState: lifecycleState,
    healthState: healthState,
    desiredState: desiredState,
    gatewayConnectivity: gatewayConnectivity,
    failureCategory: failureCategory,
    initializationState: initializationState,
    instanceKind: instanceKind,
    instanceId: instanceKind == null ? null : 'instance-1234567890',
    healthEvidence:
        healthEvidence ??
        HealthEvidence(
          result: healthState == HealthState.unhealthy
              ? HealthProbeResult.unhealthy
              : HealthProbeResult.healthy,
          checkedAt: testStartedAt,
          consecutiveSuccesses: healthState == HealthState.healthy ? 3 : 0,
          consecutiveFailures: healthState == HealthState.unhealthy ? 3 : 0,
          failureCategory: failureCategory,
        ),
    restartPolicy: const RestartPolicy(automatic: true),
    lastTransitionAt: testStartedAt,
    currentOperationId: currentOperationId,
    activeTurnCount: activeTurnCount,
  );
}

ServiceTreeSnapshot testSnapshot(List<ServiceObservation> services) {
  final roots = services
      .where((service) => service.parentServiceId == null)
      .toList(growable: false);
  final summary = switch (services) {
    _ when roots.isEmpty => StackSummary.unknown,
    _
        when roots.every(
          (service) =>
              service.desiredState == DesiredState.stopped &&
              service.lifecycleState == LifecycleState.stopped,
        ) =>
      StackSummary.stopped,
    _
        when roots.any(
          (service) =>
              service.lifecycleState == LifecycleState.failed ||
              service.healthState == HealthState.unhealthy,
        ) =>
      StackSummary.unhealthy,
    _
        when !roots.every(
          (service) =>
              service.lifecycleState == LifecycleState.running &&
              service.healthState == HealthState.healthy,
        ) =>
      StackSummary.unknown,
    _
        when services.every(
              (service) =>
                  service.lifecycleState == LifecycleState.running &&
                  service.healthState == HealthState.healthy,
            ) &&
            roots.every(
              (service) =>
                  service.gatewayConnectivity == null ||
                  service.gatewayConnectivity == GatewayConnectivity.connected,
            ) =>
      StackSummary.healthy,
    _ => StackSummary.degraded,
  };
  return ServiceTreeSnapshot(
    summary: summary,
    services: services,
    asOfSequence: 0,
    replayFloorSequence: 0,
    replayGap: false,
  );
}

EventEnvelope testEnvelope({
  required EventType eventType,
  required Map<String, dynamic> payload,
  int sequence = 0,
}) {
  return EventEnvelope(
    protocolVersion: testProtocolVersion,
    protocolMajor: operationsProtocolMajor,
    sequence: sequence,
    eventType: eventType,
    payload: payload,
  );
}

final class ObservationStreamDriver {
  ObservationStreamDriver(this.initialEvents) {
    _client = _ControlledObservationClient(initialEvents);
  }

  final List<EventEnvelope> initialEvents;
  late final _ControlledObservationClient _client;

  List<int?> get requestedAfter => _client.requestedAfter;

  SupervisorObservationClientFactory get factory =>
      (ConnectedSupervisorSession session) => _client;

  void emit(EventEnvelope event) => _client.emit(event);

  Future<void> dispose() => _client.dispose();
}

final class _ControlledObservationClient
    implements SupervisorObservationClient {
  _ControlledObservationClient(this._initialEvents);

  final List<EventEnvelope> _initialEvents;
  final List<int?> requestedAfter = <int?>[];
  final List<StreamController<EventEnvelope>> _controllers =
      <StreamController<EventEnvelope>>[];

  void emit(EventEnvelope event) {
    for (final controller in _controllers) {
      if (!controller.isClosed) controller.add(event);
    }
  }

  @override
  Future<LogPage> logs({
    required ServiceId serviceId,
    required int after,
    required int limit,
    required int maxBytes,
  }) async => LogPage(
    items: const <LogExcerpt>[],
    highWaterSequence: 0,
    oldestRetainedSequence: null,
    prunedThroughSequence: 0,
    gap: false,
    hasMore: false,
    retentionDays: 7,
    retentionBytes: 2 * 1024 * 1024,
  );

  @override
  Stream<EventEnvelope> events({int? after}) {
    requestedAfter.add(after);
    final controller = StreamController<EventEnvelope>();
    _controllers.add(controller);
    controller.onListen = () {
      for (final event in _initialEvents) {
        if (after == null || event.sequence > after) {
          controller.add(event);
        }
      }
    };
    return controller.stream;
  }

  Future<void> dispose() async {
    for (final controller in _controllers) {
      await controller.close();
    }
  }
}

ServiceOperation testOperation({
  String id = 'operation-1234',
  String clientOperationId = 'client-operation-1234',
  ServiceId? serviceId = ServiceId.gateway,
  OperationAction action = OperationAction.stop,
  OperationStatus status = OperationStatus.running,
  double progress = 0.25,
  String? message = 'Stopping Gateway.',
  StackOperationView? stack,
}) {
  return ServiceOperation(
    id: id,
    clientOperationId: clientOperationId,
    serviceId: serviceId,
    action: action,
    status: status,
    progress: progress,
    message: message,
    createdAt: testStartedAt,
    updatedAt: testStartedAt,
    stack: stack,
  );
}

StackStep testStackStep({
  required String stepId,
  required ServiceId serviceId,
  StackStepStatus status = StackStepStatus.pending,
  bool forced = false,
  String? reasonCode,
  FailureCategory? failureCategory,
  String? message,
}) {
  return StackStep(
    stepId: stepId,
    serviceId: serviceId,
    status: status,
    forced: forced,
    reasonCode: reasonCode,
    failureCategory: failureCategory,
    message: message,
    startedAt: status == StackStepStatus.pending ? null : testStartedAt,
    finishedAt:
        status == StackStepStatus.pending || status == StackStepStatus.running
        ? null
        : testStartedAt,
  );
}

ServiceOperation testStackOperation({
  String id = 'stack-operation-1234',
  String clientOperationId = 'client-stack-operation-1234',
  OperationAction action = OperationAction.stopAll,
  OperationStatus status = OperationStatus.running,
  double progress = 0.5,
  String? message = 'Stopping the complete service stack.',
  List<StackStep>? steps,
  String? currentStepId,
  StackChoicePrompt? choice,
}) {
  return testOperation(
    id: id,
    clientOperationId: clientOperationId,
    serviceId: null,
    action: action,
    status: status,
    progress: progress,
    message: message,
    stack: StackOperationView(
      steps:
          steps ??
          <StackStep>[
            testStackStep(
              stepId: 'host-agent-stop',
              serviceId: ServiceId.hostAgent,
            ),
            testStackStep(
              stepId: 'codex-app-server-stop',
              serviceId: ServiceId.codexAppServer,
            ),
            testStackStep(stepId: 'gateway-stop', serviceId: ServiceId.gateway),
          ],
      currentStepId: currentStepId,
      choice: choice,
    ),
  );
}

final class OperationClientDriver implements SupervisorOperationClient {
  OperationClientDriver({
    required this.onSubmit,
    this.onSubmitStack,
    this.onChoose,
    this.onGetOperation,
    this.onCancel,
    this.onServiceEvents,
    this.onAuditEntries,
  });

  final Future<ServiceOperation> Function({
    required ServiceId serviceId,
    required OperationAction action,
    required String clientOperationId,
    String? confirmation,
  })
  onSubmit;
  final Future<ServiceOperation> Function({
    required OperationAction action,
    required String clientOperationId,
    String? confirmation,
  })?
  onSubmitStack;
  final Future<ServiceOperation> Function({
    required String operationId,
    required StackChoice choice,
    required String confirmation,
  })?
  onChoose;
  final Future<ServiceOperation> Function(String operationId)? onGetOperation;
  final Future<ServiceOperation> Function(String operationId)? onCancel;
  final Future<ServiceEventPage> Function({
    required ServiceId serviceId,
    required int after,
    required int limit,
    EventSeverity? severity,
    FailureCategory? failureCategory,
    ServiceEventKind? kind,
    String? operationId,
  })?
  onServiceEvents;
  final Future<AuditEntryPage> Function({
    required ServiceId serviceId,
    required int after,
    required int limit,
    AuditSeverity? severity,
    AuditOutcome? outcome,
    OperationAction? action,
    String? operationId,
  })?
  onAuditEntries;

  final List<String> submittedClientOperationIds = <String>[];
  final List<OperationAction> submittedActions = <OperationAction>[];
  final List<OperationAction> submittedStackActions = <OperationAction>[];
  final List<StackChoice> chosenStackChoices = <StackChoice>[];

  SupervisorOperationClientFactory get factory =>
      (ConnectedSupervisorSession session) => this;

  @override
  Future<ServiceOperation> submit({
    required ServiceId serviceId,
    required OperationAction action,
    required String clientOperationId,
    String? confirmation,
  }) {
    submittedClientOperationIds.add(clientOperationId);
    submittedActions.add(action);
    return onSubmit(
      serviceId: serviceId,
      action: action,
      clientOperationId: clientOperationId,
      confirmation: confirmation,
    );
  }

  @override
  Future<ServiceOperation> submitStack({
    required OperationAction action,
    required String clientOperationId,
    String? confirmation,
  }) {
    submittedClientOperationIds.add(clientOperationId);
    submittedStackActions.add(action);
    final submitter = onSubmitStack;
    if (submitter == null) {
      throw StateError('Stack Operation submission was not configured.');
    }
    return submitter(
      action: action,
      clientOperationId: clientOperationId,
      confirmation: confirmation,
    );
  }

  @override
  Future<ServiceOperation> choose({
    required String operationId,
    required StackChoice choice,
    required String confirmation,
  }) {
    chosenStackChoices.add(choice);
    final chooser = onChoose;
    if (chooser == null) {
      throw StateError('Stack Operation choice was not configured.');
    }
    return chooser(
      operationId: operationId,
      choice: choice,
      confirmation: confirmation,
    );
  }

  @override
  Future<ServiceOperation> getOperation(String operationId) {
    final getter = onGetOperation;
    if (getter == null) {
      throw StateError('Operation lookup was not configured.');
    }
    return getter(operationId);
  }

  @override
  Future<ServiceOperation> cancel(String operationId) {
    final canceller = onCancel;
    if (canceller == null) {
      throw StateError('Operation cancellation was not configured.');
    }
    return canceller(operationId);
  }

  @override
  Future<ServiceEventPage> serviceEvents({
    required ServiceId serviceId,
    int after = 0,
    int limit = 50,
    EventSeverity? severity,
    FailureCategory? failureCategory,
    ServiceEventKind? kind,
    String? operationId,
  }) {
    final loader = onServiceEvents;
    if (loader == null) {
      return Future<ServiceEventPage>.value(
        ServiceEventPage(
          items: const <ServiceEvent>[],
          nextCursor: null,
          asOfSequence: 0,
          replayFloorSequence: 0,
          replayGap: false,
        ),
      );
    }
    return loader(
      serviceId: serviceId,
      after: after,
      limit: limit,
      severity: severity,
      failureCategory: failureCategory,
      kind: kind,
      operationId: operationId,
    );
  }

  @override
  Future<AuditEntryPage> auditEntries({
    required ServiceId serviceId,
    int after = 0,
    int limit = 50,
    AuditSeverity? severity,
    AuditOutcome? outcome,
    OperationAction? action,
    String? operationId,
  }) {
    final loader = onAuditEntries;
    if (loader == null) {
      return Future<AuditEntryPage>.value(
        AuditEntryPage(
          items: const <AuditEntry>[],
          nextCursor: null,
          asOfSequence: 0,
          replayFloorSequence: 0,
          replayGap: false,
        ),
      );
    }
    return loader(
      serviceId: serviceId,
      after: after,
      limit: limit,
      severity: severity,
      outcome: outcome,
      action: action,
      operationId: operationId,
    );
  }
}

GatewayConfiguration testGatewayConfiguration({
  int port = 8787,
  String dataDirectory = r'C:\ProgramData\GPT Remote\gateway-data',
}) {
  return GatewayConfiguration(port: port, dataDirectory: dataDirectory);
}

HostAgentConfiguration testHostAgentConfiguration({
  String displayName = 'Owner desktop',
  String codexCliPath = r'C:\Tools\codex.exe',
}) {
  return HostAgentConfiguration(
    displayName: displayName,
    codexCliPath: codexCliPath,
  );
}

ConfigurationRevision testConfigurationRevision({
  int revisionId = 1,
  ServiceId serviceId = ServiceId.gateway,
  GatewayConfiguration? gateway,
  HostAgentConfiguration? hostAgent,
}) {
  return ConfigurationRevision(
    revisionId: revisionId,
    serviceId: serviceId,
    savedAt: testStartedAt,
    gateway: gateway,
    hostAgent: hostAgent,
  );
}

ServiceConfigurationState testConfigurationState({
  ServiceId serviceId = ServiceId.gateway,
  ConfigurationRevision? pending,
  ConfigurationRevision? active,
  ConfigurationRevision? applied,
  ConfigurationRevision? lastKnownGood,
  bool restartRequired = false,
  bool rollbackAvailable = false,
  ConfigurationAttempt? failedAttempt,
}) {
  final defaultRevision = serviceId == ServiceId.gateway
      ? testConfigurationRevision(gateway: testGatewayConfiguration())
      : testConfigurationRevision(
          serviceId: ServiceId.hostAgent,
          hostAgent: testHostAgentConfiguration(),
        );
  final resolvedActive = active ?? defaultRevision;
  final resolvedApplied = applied ?? resolvedActive;
  return ServiceConfigurationState(
    serviceId: serviceId,
    pending: pending,
    active: resolvedActive,
    applied: resolvedApplied,
    lastKnownGood: lastKnownGood ?? resolvedApplied,
    restartRequired: restartRequired,
    rollbackAvailable: rollbackAvailable,
    failedAttempt: failedAttempt,
  );
}

GlobalSettings testGlobalSettings({
  int healthIntervalSeconds = 5,
  int logRetentionDays = 7,
  String? lanAddress,
  bool supervisorLoginStart = true,
  bool operationsAppLoginStart = false,
}) {
  return GlobalSettings(
    healthIntervalSeconds: healthIntervalSeconds,
    logRetentionDays: logRetentionDays,
    lanAddress: lanAddress,
    supervisorLoginStart: supervisorLoginStart,
    operationsAppLoginStart: operationsAppLoginStart,
  );
}

GlobalSettingsEffects testGlobalSettingsEffects({
  SettingEffectStatus healthIntervalStatus = SettingEffectStatus.applied,
  SettingEffectStatus logRetentionStatus = SettingEffectStatus.applied,
  SettingEffectStatus supervisorLoginStatus = SettingEffectStatus.applied,
  SettingEffectStatus operationsAppLoginStatus = SettingEffectStatus.applied,
}) {
  return GlobalSettingsEffects(
    healthInterval: SettingEffect(
      status: healthIntervalStatus,
      message: 'Health interval applied.',
    ),
    logRetention: SettingEffect(
      status: logRetentionStatus,
      message: 'Redacted logs are retained for 7 days and pruned hourly.',
    ),
    supervisorLoginStart: StartupSettingEffect(
      requested: true,
      observed: true,
      status: supervisorLoginStatus,
      message: 'Supervisor login trigger is enabled.',
    ),
    operationsAppLoginStart: StartupSettingEffect(
      requested: false,
      observed: false,
      status: operationsAppLoginStatus,
      message: 'Operations App login trigger is disabled.',
    ),
  );
}

GlobalSettingsState testGlobalSettingsState({
  int revision = 1,
  GlobalSettings? settings,
  GlobalSettingsEffects? effects,
}) {
  return GlobalSettingsState(
    revision: revision,
    updatedAt: testStartedAt,
    settings: settings ?? testGlobalSettings(),
    effects: effects ?? testGlobalSettingsEffects(),
  );
}

NetworkReadinessAction testNetworkReadinessAction({
  String actionId = 'inspect-firewall-elevated',
  NetworkReadinessActionKind kind = NetworkReadinessActionKind.instruction,
  String text =
      'Inspect firewall evidence from a separate elevated PowerShell.',
  String? command,
  bool requiresElevation = true,
}) {
  return NetworkReadinessAction(
    actionId: actionId,
    kind: kind,
    text: text,
    command: command,
    requiresElevation: requiresElevation,
  );
}

NetworkReadinessCheck testNetworkReadinessCheck({
  String id = 'lan-address',
  NetworkReadinessCheckStatus status = NetworkReadinessCheckStatus.pass,
  NetworkReadinessFailureCategory? failureCategory,
  String summary = 'LAN readiness evidence is available.',
  Map<String, dynamic> evidence = const <String, dynamic>{},
  List<NetworkReadinessAction> nextActions = const <NetworkReadinessAction>[],
}) {
  return NetworkReadinessCheck(
    id: id,
    status: status,
    failureCategory: failureCategory,
    summary: summary,
    evidence: evidence,
    nextActions: nextActions,
  );
}

NetworkReadinessReport testNetworkReadinessReport({
  int schemaVersion = 1,
  String checkedAt = testStartedAt,
  String lanAddress = '192.168.1.20',
  int gatewayPort = 8787,
  NetworkReadinessOverall overall = NetworkReadinessOverall.pass,
  NetworkReadinessPrivilege privilege = NetworkReadinessPrivilege.standard,
  List<NetworkReadinessCheck>? checks,
}) {
  return NetworkReadinessReport(
    schemaVersion: schemaVersion,
    checkedAt: checkedAt,
    input: NetworkReadinessInput(
      lanAddress: lanAddress,
      gatewayPort: gatewayPort,
    ),
    overall: overall,
    privilege: privilege,
    checks: checks ?? <NetworkReadinessCheck>[testNetworkReadinessCheck()],
  );
}

NetworkReadinessState testNetworkReadinessState({
  NetworkReadinessReport? result,
  int? sequence,
  String? inputHash,
  bool stale = false,
}) {
  final hasResult = result != null;
  return NetworkReadinessState(
    result: result,
    sequence: hasResult ? (sequence ?? 42) : sequence,
    inputHash: hasResult
        ? (inputHash ?? 'test-readiness-input-hash')
        : inputHash,
    stale: stale,
  );
}

final class ConfigurationClientDriver implements SupervisorConfigurationClient {
  ConfigurationClientDriver({
    ServiceConfigurationState? gatewayConfiguration,
    ServiceConfigurationState? hostAgentConfiguration,
    GlobalSettingsState? globalSettings,
    NetworkReadinessState? networkReadiness,
    GatewayPasswordStatus? gatewayPassword,
  }) : gatewayConfiguration = gatewayConfiguration ?? testConfigurationState(),
       hostAgentConfiguration =
           hostAgentConfiguration ??
           testConfigurationState(serviceId: ServiceId.hostAgent),
       globalSettings = globalSettings ?? testGlobalSettingsState(),
       networkReadiness = networkReadiness ?? testNetworkReadinessState(),
       gatewayPassword =
           gatewayPassword ??
           const GatewayPasswordStatus(
             configured: true,
             password: 'Current-password-123!',
           );

  ServiceConfigurationState gatewayConfiguration;
  ServiceConfigurationState hostAgentConfiguration;
  GlobalSettingsState globalSettings;
  NetworkReadinessState networkReadiness;
  GatewayPasswordStatus gatewayPassword;
  int configurationReads = 0;
  int networkReadinessChecks = 0;
  int passwordReads = 0;
  int passwordReadFailures = 0;
  int passwordSaves = 0;
  String? lastNewPassword;
  GatewayConfiguration? lastGatewaySave;
  HostAgentConfiguration? lastHostAgentSave;
  GlobalSettings? lastGlobalSettingsSave;

  SupervisorConfigurationClientFactory get factory =>
      (ConnectedSupervisorSession session) => this;

  @override
  Future<ServiceConfigurationState> getServiceConfiguration(
    ServiceId serviceId,
  ) async {
    configurationReads += 1;
    return serviceId == ServiceId.gateway
        ? gatewayConfiguration
        : hostAgentConfiguration;
  }

  @override
  Future<ServiceConfigurationState> saveGatewayConfiguration(
    GatewayConfiguration configuration,
  ) async {
    lastGatewaySave = configuration;
    gatewayConfiguration = testConfigurationState(
      pending: testConfigurationRevision(revisionId: 2, gateway: configuration),
      restartRequired: true,
    );
    return gatewayConfiguration;
  }

  @override
  Future<ServiceConfigurationState> saveHostAgentConfiguration(
    HostAgentConfiguration configuration,
  ) async {
    lastHostAgentSave = configuration;
    hostAgentConfiguration = testConfigurationState(
      serviceId: ServiceId.hostAgent,
      pending: testConfigurationRevision(
        revisionId: 2,
        serviceId: ServiceId.hostAgent,
        hostAgent: configuration,
      ),
      restartRequired: true,
    );
    return hostAgentConfiguration;
  }

  @override
  Future<GlobalSettingsState> getGlobalSettings() async => globalSettings;

  @override
  Future<GlobalSettingsState> saveGlobalSettings(
    GlobalSettings settings,
  ) async {
    lastGlobalSettingsSave = settings;
    globalSettings = testGlobalSettingsState(
      revision: 2,
      settings: settings,
      effects: globalSettings.effects,
    );
    return globalSettings;
  }

  @override
  Future<GatewayPasswordStatus> getGatewayPasswordStatus() async {
    passwordReads += 1;
    if (passwordReadFailures > 0) {
      passwordReadFailures -= 1;
      throw const SupervisorConfigurationException(
        code: 'supervisor_unavailable',
        message: 'The local Supervisor configuration request timed out.',
      );
    }
    return gatewayPassword;
  }

  @override
  Future<GatewayPasswordStatus> saveGatewayPassword({
    required String newPassword,
  }) async {
    passwordSaves += 1;
    lastNewPassword = newPassword;
    gatewayPassword = GatewayPasswordStatus(
      configured: true,
      password: newPassword,
    );
    return gatewayPassword;
  }

  @override
  Future<NetworkReadinessState> getLatestNetworkReadiness() async {
    return networkReadiness;
  }

  @override
  Future<NetworkReadinessState> checkNetworkReadiness() async {
    networkReadinessChecks += 1;
    networkReadiness = testNetworkReadinessState(
      result: testNetworkReadinessReport(),
      sequence: 43,
    );
    return networkReadiness;
  }
}
