import 'dart:async';
import 'dart:math';

import 'package:flutter/foundation.dart';
import 'package:operations_protocol/operations_protocol.dart';

import '../../session/supervisor_configuration_client.dart';
import '../../session/supervisor_connector.dart';
import '../../session/supervisor_observation_client.dart';
import '../../session/supervisor_operation_client.dart';

enum ServiceTreePhase { loading, ready, failed }

final class ServiceTreeController extends ChangeNotifier {
  ServiceTreeController({
    required ConnectedSupervisorSession session,
    required SupervisorObservationClientFactory clientFactory,
    required SupervisorOperationClientFactory operationClientFactory,
    SupervisorConfigurationClientFactory configurationClientFactory =
        createLoopbackConfigurationClient,
  }) : _client = clientFactory(session),
       _operationClient = operationClientFactory(session),
       _configurationClient = configurationClientFactory(session);

  final SupervisorObservationClient _client;
  final SupervisorOperationClient _operationClient;
  final SupervisorConfigurationClient _configurationClient;
  StreamSubscription<EventEnvelope>? _subscription;
  ServiceTreeSnapshot? _snapshot;
  ServiceTreePhase _phase = ServiceTreePhase.loading;
  String? _error;
  int? _lastSequence;
  bool _replayGap = false;
  bool _disposed = false;
  bool _submitting = false;
  bool _choosing = false;
  final Set<String> _cancellingOperations = <String>{};
  final Map<String, ServiceOperation> _activeOperations =
      <String, ServiceOperation>{};
  ServiceOperation? _lastOperation;
  String? _controlError;
  String? _configurationError;
  bool _savingConfiguration = false;
  final StreamController<LogExcerpt> _logs =
      StreamController<LogExcerpt>.broadcast();
  final Map<ServiceId, ServiceConfigurationState> _configurations =
      <ServiceId, ServiceConfigurationState>{};
  GlobalSettingsState? _globalSettings;
  NetworkReadinessState? _networkReadiness;
  bool _checkingNetwork = false;
  String? _networkError;
  GatewayPasswordStatus? _gatewayPassword;
  bool _savingPassword = false;
  String? _passwordError;
  String? _passwordSuccess;
  _PendingSubmission? _pendingSubmission;

  ServiceTreeSnapshot? get snapshot => _snapshot;
  int get activeTurnCount =>
      _snapshot?.services.fold<int>(
        0,
        (sum, service) => sum + service.activeTurnCount,
      ) ??
      0;
  ServiceTreePhase get phase => _phase;
  String? get error => _error;
  bool get submitting => _submitting;
  bool get choosing => _choosing;
  bool isCancellingOperation(String operationId) =>
      _cancellingOperations.contains(operationId);
  List<ServiceOperation> get activeOperations =>
      _activeOperations.values.toList(growable: false);
  ServiceOperation? get activeOperation {
    for (final operation in _activeOperations.values) {
      if (operation.action == OperationAction.startAll ||
          operation.action == OperationAction.stopAll) {
        return operation;
      }
    }
    return _activeOperations.isEmpty ? null : _activeOperations.values.first;
  }

  ServiceOperation? get lastOperation => _lastOperation;
  String? get controlError => _controlError;
  String? get configurationError => _configurationError;
  bool get savingConfiguration => _savingConfiguration;
  bool get replayGap => _replayGap;
  bool get canRetrySubmission => _pendingSubmission != null;
  ServiceConfigurationState? configuration(ServiceId serviceId) =>
      _configurations[serviceId];
  GlobalSettingsState? get globalSettings => _globalSettings;
  NetworkReadinessState? get networkReadiness => _networkReadiness;
  bool get checkingNetwork => _checkingNetwork;
  String? get networkError => _networkError;
  GatewayPasswordStatus? get gatewayPassword => _gatewayPassword;
  bool get savingPassword => _savingPassword;
  String? get passwordError => _passwordError;
  String? get passwordSuccess => _passwordSuccess;
  Stream<LogExcerpt> get logEvents => _logs.stream;

  Future<LogPage> logs({
    required ServiceId serviceId,
    required int after,
    required int limit,
    required int maxBytes,
  }) => _client.logs(
    serviceId: serviceId,
    after: after,
    limit: limit,
    maxBytes: maxBytes,
  );

  void start() {
    _listen();
    unawaited(_refreshConfigurationWorkspace());
    unawaited(_refreshGatewayPassword());
  }

  void retry() {
    unawaited(_subscription?.cancel());
    _error = null;
    _phase = _snapshot == null
        ? ServiceTreePhase.loading
        : ServiceTreePhase.ready;
    _notify();
    _listen();
    unawaited(_refreshConfigurationWorkspace());
    unawaited(_refreshGatewayPassword());
  }

  Future<void> retryGatewayPassword() => _refreshGatewayPassword();

  void _listen() {
    _subscription = _client
        .events(after: _lastSequence)
        .listen(
          _onEvent,
          onError: _onError,
          onDone: _onDone,
          cancelOnError: false,
        );
  }

  void _onEvent(EventEnvelope envelope) {
    if (_disposed) return;
    if (envelope.protocolMajor != operationsProtocolMajor ||
        int.tryParse(envelope.protocolVersion.split('.').first) !=
            operationsProtocolMajor) {
      _onError(
        const FormatException('Supervisor event stream protocol mismatch.'),
      );
      return;
    }
    final isSnapshot = envelope.eventType == EventType.snapshot;
    final lastSequence = _lastSequence;
    if (!isSnapshot &&
        lastSequence != null &&
        envelope.sequence <= lastSequence) {
      return;
    }

    try {
      switch (envelope.eventType) {
        case EventType.snapshot:
          final snapshot = ServiceTreeSnapshot.fromJson(envelope.payload);
          _snapshot = snapshot;
          _replayGap = snapshot.replayGap;
          unawaited(_hydrateCurrentOperations());
        case EventType.serviceObservation:
          final observation = ServiceObservation.fromJson(envelope.payload);
          _replaceObservation(observation);
        case EventType.operation:
          _applyOperation(ServiceOperation.fromJson(envelope.payload));
        case EventType.serviceEvent:
          break;
        case EventType.logExcerpt:
          _logs.add(LogExcerpt.fromJson(envelope.payload));
        case EventType.notification:
        case EventType.auditEntry:
          break;
        case EventType.networkReadiness:
          final report = NetworkReadinessReport.fromJson(envelope.payload);
          _networkReadiness = NetworkReadinessState(
            result: report,
            sequence: envelope.sequence,
            inputHash: _networkReadiness?.inputHash,
            stale: false,
          );
      }
      if (!isSnapshot) {
        _lastSequence = envelope.sequence;
      }
      _phase = _snapshot == null
          ? ServiceTreePhase.loading
          : ServiceTreePhase.ready;
      _error = null;
    } on FormatException catch (error) {
      _onError(error);
      return;
    }
    _notify();
  }

  void _replaceObservation(ServiceObservation observation) {
    final snapshot = _snapshot;
    if (snapshot == null) {
      throw const FormatException(
        'Service observation arrived before the snapshot.',
      );
    }
    final services = List<ServiceObservation>.of(snapshot.services);
    final index = services.indexWhere(
      (candidate) => candidate.serviceId == observation.serviceId,
    );
    if (index == -1) {
      services.add(observation);
    } else {
      services[index] = observation;
    }
    _snapshot = ServiceTreeSnapshot(
      summary: _deriveSummary(services),
      services: services,
      asOfSequence: snapshot.asOfSequence,
      replayFloorSequence: snapshot.replayFloorSequence,
      replayGap: snapshot.replayGap,
    );
  }

  Future<void> _hydrateCurrentOperations() async {
    final snapshot = _snapshot;
    if (snapshot == null) return;
    final operationIds = <String>{};
    for (final service in snapshot.services) {
      final operationId = service.currentOperationId;
      if (operationId != null) operationIds.add(operationId);
    }
    for (final operationId in operationIds) {
      if (_activeOperations.containsKey(operationId) ||
          _lastOperation?.id == operationId) {
        continue;
      }
      try {
        final operation = await _operationClient.getOperation(operationId);
        if (_disposed) return;
        _applyOperation(operation);
        _notify();
      } on SupervisorOperationException catch (error) {
        if (error.code == 'stale_operation') continue;
        if (_disposed) return;
        _controlError = error.remediation == null
            ? '${error.code}：${error.message}'
            : '${error.code}：${error.message} ${error.remediation}';
        _notify();
      }
    }
  }

  void _applyOperation(ServiceOperation operation) {
    final knownOperation =
        _activeOperations[operation.id] ??
        (_lastOperation?.id == operation.id ? _lastOperation : null);
    if (knownOperation != null &&
        _isTerminal(knownOperation.status) &&
        !_isTerminal(operation.status)) {
      return;
    }
    final normalized =
        knownOperation != null &&
            !_isTerminal(operation.status) &&
            operation.progress < knownOperation.progress
        ? ServiceOperation(
            id: operation.id,
            clientOperationId: operation.clientOperationId,
            serviceId: operation.serviceId,
            action: operation.action,
            status: operation.status,
            progress: knownOperation.progress,
            message: operation.message,
            createdAt: operation.createdAt,
            updatedAt: operation.updatedAt,
            stack: operation.stack,
          )
        : operation;
    if (_isTerminal(normalized.status)) {
      _activeOperations.remove(normalized.id);
      _lastOperation = normalized;
      final serviceId = normalized.serviceId;
      if (serviceId != null && serviceId != ServiceId.codexAppServer) {
        unawaited(_refreshServiceConfiguration(serviceId));
      }
      return;
    }
    _activeOperations[normalized.id] = normalized;
    _lastOperation = null;
  }

  Future<void> saveGatewayConfiguration(
    GatewayConfiguration configuration,
  ) async {
    await _saveConfiguration(
      () => _configurationClient.saveGatewayConfiguration(configuration),
    );
  }

  Future<void> saveHostAgentConfiguration(
    HostAgentConfiguration configuration,
  ) async {
    await _saveConfiguration(
      () => _configurationClient.saveHostAgentConfiguration(configuration),
    );
  }

  Future<void> saveGlobalSettings(GlobalSettings settings) async {
    if (_savingConfiguration) return;
    _savingConfiguration = true;
    _configurationError = null;
    _notify();
    try {
      _globalSettings = await _configurationClient.saveGlobalSettings(settings);
      _networkReadiness = await _configurationClient
          .getLatestNetworkReadiness();
    } on SupervisorConfigurationException catch (error) {
      _configurationError = error.remediation == null
          ? '${error.code}：${error.message}'
          : '${error.code}：${error.message} ${error.remediation}';
    } on Object catch (error) {
      _configurationError = 'configuration_failed：$error';
    } finally {
      _savingConfiguration = false;
      _notify();
    }
  }

  void dismissPasswordNotification() {
    if (_passwordError == null && _passwordSuccess == null) return;
    _passwordError = null;
    _passwordSuccess = null;
    _notify();
  }

  Future<void> saveGatewayPassword({required String newPassword}) async {
    if (_savingPassword) return;
    _savingPassword = true;
    _passwordError = null;
    _passwordSuccess = null;
    _notify();
    try {
      _gatewayPassword = await _configurationClient.saveGatewayPassword(
        newPassword: newPassword,
      );
      _passwordSuccess = '网页登录密码已保存，所有已有网页登录会话均已退出。';
    } on SupervisorConfigurationException catch (error) {
      _passwordError = error.remediation == null
          ? '${error.code}：${error.message}'
          : '${error.code}：${error.message} ${error.remediation}';
    } on Object catch (error) {
      _passwordError = 'gateway_password_update_failed：$error';
    } finally {
      _savingPassword = false;
      _notify();
    }
  }

  Future<void> runNetworkReadinessCheck() async {
    if (_checkingNetwork) return;
    _checkingNetwork = true;
    _networkError = null;
    _notify();
    try {
      _networkReadiness = await _configurationClient.checkNetworkReadiness();
    } on SupervisorConfigurationException catch (error) {
      _networkError = error.remediation == null
          ? '${error.code}：${error.message}'
          : '${error.code}：${error.message} ${error.remediation}';
    } on Object catch (error) {
      _networkError = 'network_preflight_unavailable：$error';
    } finally {
      _checkingNetwork = false;
      _notify();
    }
  }

  Future<void> _saveConfiguration(
    Future<ServiceConfigurationState> Function() save,
  ) async {
    if (_savingConfiguration) return;
    _savingConfiguration = true;
    _configurationError = null;
    _notify();
    try {
      final configuration = await save();
      _configurations[configuration.serviceId] = configuration;
    } on SupervisorConfigurationException catch (error) {
      _configurationError = error.remediation == null
          ? '${error.code}：${error.message}'
          : '${error.code}：${error.message} ${error.remediation}';
    } on Object catch (error) {
      _configurationError = 'configuration_failed：$error';
    } finally {
      _savingConfiguration = false;
      _notify();
    }
  }

  Future<void> _refreshGatewayPassword() async {
    const maximumAttempts = 2;
    for (var attempt = 1; attempt <= maximumAttempts; attempt += 1) {
      try {
        _gatewayPassword = await _configurationClient
            .getGatewayPasswordStatus();
        _passwordError = null;
        _notify();
        return;
      } on SupervisorConfigurationException catch (error) {
        if (attempt < maximumAttempts &&
            _isTransientConfigurationFailure(error)) {
          await Future<void>.delayed(const Duration(milliseconds: 250));
          continue;
        }
        _passwordError = error.remediation == null
            ? '${error.code}：${error.message}'
            : '${error.code}：${error.message} ${error.remediation}';
      } on Object catch (error) {
        _passwordError = 'gateway_password_unavailable：$error';
      }
      _notify();
      return;
    }
  }

  Future<void> _refreshConfigurationWorkspace() async {
    try {
      final results = await Future.wait<Object>(<Future<Object>>[
        _configurationClient.getServiceConfiguration(ServiceId.gateway),
        _configurationClient.getServiceConfiguration(ServiceId.hostAgent),
        _configurationClient.getGlobalSettings(),
        _configurationClient.getLatestNetworkReadiness(),
      ]);
      _configurations[ServiceId.gateway] =
          results[0] as ServiceConfigurationState;
      _configurations[ServiceId.hostAgent] =
          results[1] as ServiceConfigurationState;
      _globalSettings = results[2] as GlobalSettingsState;
      _networkReadiness = results[3] as NetworkReadinessState;
      _configurationError = null;
    } on SupervisorConfigurationException catch (error) {
      _configurationError = error.remediation == null
          ? '${error.code}：${error.message}'
          : '${error.code}：${error.message} ${error.remediation}';
    } on Object catch (error) {
      _configurationError = 'configuration_failed：$error';
    }
    _notify();
  }

  Future<void> _refreshServiceConfiguration(ServiceId serviceId) async {
    if (serviceId == ServiceId.codexAppServer) return;
    try {
      final configuration = await _configurationClient.getServiceConfiguration(
        serviceId,
      );
      _configurations[serviceId] = configuration;
      _configurationError = null;
      _notify();
    } on SupervisorConfigurationException catch (error) {
      _configurationError = error.remediation == null
          ? '${error.code}：${error.message}'
          : '${error.code}：${error.message} ${error.remediation}';
      _notify();
    }
  }

  Future<ServiceEventPage> serviceEvents({
    required ServiceId serviceId,
    int after = 0,
    int limit = 50,
    EventSeverity? severity,
    FailureCategory? failureCategory,
    ServiceEventKind? kind,
    String? operationId,
  }) {
    return _operationClient.serviceEvents(
      serviceId: serviceId,
      after: after,
      limit: limit,
      severity: severity,
      failureCategory: failureCategory,
      kind: kind,
      operationId: operationId,
    );
  }

  Future<AuditEntryPage> auditEntries({
    required ServiceId serviceId,
    int after = 0,
    int limit = 50,
    AuditSeverity? severity,
    AuditOutcome? outcome,
    OperationAction? action,
    String? operationId,
  }) {
    return _operationClient.auditEntries(
      serviceId: serviceId,
      after: after,
      limit: limit,
      severity: severity,
      outcome: outcome,
      action: action,
      operationId: operationId,
    );
  }

  Future<void> submitOperation(
    ServiceId serviceId,
    OperationAction action, {
    String? confirmation,
  }) async {
    if (_submitting) return;
    final clientOperationId = _newClientOperationId(serviceId, action);
    await _submit(
      _PendingSubmission(
        serviceId: serviceId,
        action: action,
        confirmation: confirmation,
        clientOperationId: clientOperationId,
      ),
    );
  }

  Future<void> submitStackOperation(OperationAction action) async {
    if (_submitting ||
        (action != OperationAction.startAll &&
            action != OperationAction.stopAll)) {
      return;
    }
    final clientOperationId = _newStackClientOperationId(action);
    await _submit(
      _PendingSubmission(
        serviceId: null,
        action: action,
        confirmation: action.wireValue,
        clientOperationId: clientOperationId,
      ),
    );
  }

  Future<void> chooseStack(StackChoice choice) async {
    if (_choosing) return;
    final operation = activeOperation;
    if (operation == null ||
        operation.status != OperationStatus.waitingForUserChoice) {
      return;
    }
    final confirmation = switch (choice) {
      StackChoice.forceStop => 'force-stop:host-agent',
      StackChoice.continueWithoutGateway => 'continue-without-gateway',
    };
    _choosing = true;
    _controlError = null;
    _notify();
    try {
      final updated = await _operationClient.choose(
        operationId: operation.id,
        choice: choice,
        confirmation: confirmation,
      );
      _applyOperation(updated);
    } on SupervisorOperationException catch (error) {
      _controlError = error.remediation == null
          ? '${error.code}：${error.message}'
          : '${error.code}：${error.message} ${error.remediation}';
    } on Object catch (error) {
      _controlError = 'choice_failed：$error';
    } finally {
      _choosing = false;
      _notify();
    }
  }

  Future<void> retryLastSubmission() async {
    final pending = _pendingSubmission;
    if (pending == null || _submitting) return;
    await _submit(pending);
  }

  Future<void> cancelOperation(String operationId) async {
    if (_cancellingOperations.contains(operationId)) return;
    _cancellingOperations.add(operationId);
    _controlError = null;
    _notify();
    try {
      final operation = await _operationClient.cancel(operationId);
      _applyOperation(operation);
    } on SupervisorOperationException catch (error) {
      _controlError = error.remediation == null
          ? '${error.code}：${error.message}'
          : '${error.code}：${error.message} ${error.remediation}';
    } on Object catch (error) {
      _controlError = 'operation_cancel_failed：$error';
    } finally {
      _cancellingOperations.remove(operationId);
      _notify();
    }
  }

  Future<void> _submit(_PendingSubmission pending) async {
    _submitting = true;
    _controlError = null;
    _lastOperation = null;
    _pendingSubmission = pending;
    _notify();
    try {
      final serviceId = pending.serviceId;
      final operation = serviceId == null
          ? await _operationClient.submitStack(
              action: pending.action,
              clientOperationId: pending.clientOperationId,
              confirmation: pending.confirmation,
            )
          : await _operationClient.submit(
              serviceId: serviceId,
              action: pending.action,
              clientOperationId: pending.clientOperationId,
              confirmation: pending.confirmation,
            );
      _applyOperation(operation);
      _pendingSubmission = null;
    } on SupervisorOperationException catch (error) {
      _controlError = error.remediation == null
          ? '${error.code}：${error.message}'
          : '${error.code}：${error.message} ${error.remediation}';
    } on Object catch (error) {
      _controlError = 'operation_failed：$error';
    } finally {
      _submitting = false;
      _notify();
    }
  }

  void _onError(Object error) {
    if (_disposed) return;
    _phase = ServiceTreePhase.failed;
    _error = error.toString();
    _notify();
  }

  void _onDone() {
    if (_disposed || _phase == ServiceTreePhase.failed) return;
    _onError(const FormatException('Supervisor event stream closed.'));
  }

  void _notify() {
    if (!_disposed) notifyListeners();
  }

  @override
  void dispose() {
    _disposed = true;
    unawaited(_subscription?.cancel());
    unawaited(_logs.close());
    super.dispose();
  }
}

bool _isTransientConfigurationFailure(SupervisorConfigurationException error) {
  return error.code == 'supervisor_unavailable' ||
      (error.statusCode ?? 0) >= 500;
}

bool _isTerminal(OperationStatus status) => switch (status) {
  OperationStatus.succeeded ||
  OperationStatus.failed ||
  OperationStatus.cancelled ||
  OperationStatus.stopTimedOut => true,
  OperationStatus.queued ||
  OperationStatus.running ||
  OperationStatus.waitingForUserChoice => false,
};

String _newClientOperationId(ServiceId serviceId, OperationAction action) {
  final random = Random.secure().nextInt(1 << 32).toRadixString(16);
  final micros = DateTime.now().microsecondsSinceEpoch;
  return 'flutter-${serviceId.wireValue}-${action.wireValue}-$micros-$random';
}

String _newStackClientOperationId(OperationAction action) {
  final random = Random.secure().nextInt(1 << 32).toRadixString(16);
  final micros = DateTime.now().microsecondsSinceEpoch;
  return 'flutter-stack-${action.wireValue}-$micros-$random';
}

final class _PendingSubmission {
  const _PendingSubmission({
    required this.serviceId,
    required this.action,
    required this.confirmation,
    required this.clientOperationId,
  });

  final ServiceId? serviceId;
  final OperationAction action;
  final String? confirmation;
  final String clientOperationId;
}

StackSummary _deriveSummary(List<ServiceObservation> services) {
  if (services.isEmpty) return StackSummary.unknown;
  final roots = services
      .where((service) => service.parentServiceId == null)
      .toList(growable: false);
  if (roots.isEmpty) return StackSummary.unknown;
  if (roots.every(
    (service) =>
        service.desiredState == DesiredState.stopped &&
        service.lifecycleState == LifecycleState.stopped,
  )) {
    return StackSummary.stopped;
  }
  if (roots.any(
    (service) =>
        service.lifecycleState == LifecycleState.failed ||
        service.healthState == HealthState.unhealthy,
  )) {
    return StackSummary.unhealthy;
  }
  if (!roots.every(
    (service) =>
        service.lifecycleState == LifecycleState.running &&
        service.healthState == HealthState.healthy,
  )) {
    return StackSummary.unknown;
  }
  final allServicesHealthy = services.every(
    (service) =>
        service.lifecycleState == LifecycleState.running &&
        service.healthState == HealthState.healthy,
  );
  final connectivityHealthy = roots.every(
    (service) =>
        service.gatewayConnectivity == null ||
        service.gatewayConnectivity == GatewayConnectivity.connected,
  );
  final allInstancesManaged = services.every(
    (service) => service.instanceKind != InstanceKind.unmanaged,
  );
  return allServicesHealthy && connectivityHealthy && allInstancesManaged
      ? StackSummary.healthy
      : StackSummary.degraded;
}
