import 'dart:async';

import 'package:flutter/foundation.dart';
import 'package:operations_protocol/operations_protocol.dart';

import '../../session/supervisor_connector.dart';
import '../../session/supervisor_observation_client.dart';

enum ServiceTreePhase { loading, ready, failed }

final class ServiceTreeController extends ChangeNotifier {
  ServiceTreeController({
    required ConnectedSupervisorSession session,
    required SupervisorObservationClientFactory clientFactory,
  }) : _client = clientFactory(session);

  final SupervisorObservationClient _client;
  StreamSubscription<EventEnvelope>? _subscription;
  ServiceTreeSnapshot? _snapshot;
  ServiceTreePhase _phase = ServiceTreePhase.loading;
  String? _error;
  int? _lastSequence;
  bool _disposed = false;

  ServiceTreeSnapshot? get snapshot => _snapshot;
  ServiceTreePhase get phase => _phase;
  String? get error => _error;

  void start() {
    _listen();
  }

  void retry() {
    unawaited(_subscription?.cancel());
    _error = null;
    _phase = _snapshot == null
        ? ServiceTreePhase.loading
        : ServiceTreePhase.ready;
    _notify();
    _listen();
  }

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
    final lastSequence = _lastSequence;
    if (lastSequence != null && envelope.sequence <= lastSequence) return;
    _lastSequence = envelope.sequence;

    try {
      switch (envelope.eventType) {
        case EventType.snapshot:
          _snapshot = ServiceTreeSnapshot.fromJson(envelope.payload);
        case EventType.serviceObservation:
          final observation = ServiceObservation.fromJson(envelope.payload);
          _replaceObservation(observation);
        case EventType.operation:
        case EventType.serviceEvent:
        case EventType.logExcerpt:
        case EventType.notification:
        case EventType.networkReadiness:
          break;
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
    );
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
    super.dispose();
  }
}

StackSummary _deriveSummary(List<ServiceObservation> services) {
  if (services.isEmpty) return StackSummary.unknown;
  if (services.every(
    (service) =>
        service.desiredState == DesiredState.stopped &&
        service.lifecycleState == LifecycleState.stopped,
  )) {
    return StackSummary.stopped;
  }
  if (services.any(
    (service) =>
        service.lifecycleState == LifecycleState.failed ||
        service.healthState == HealthState.unhealthy,
  )) {
    return StackSummary.unhealthy;
  }
  if (services.every(
    (service) =>
        service.lifecycleState == LifecycleState.running &&
        service.healthState == HealthState.healthy,
  )) {
    return StackSummary.healthy;
  }
  return StackSummary.unknown;
}
