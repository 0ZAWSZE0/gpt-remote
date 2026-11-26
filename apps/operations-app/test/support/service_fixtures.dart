import 'dart:async';

import 'package:gpt_remote_operations/session/supervisor_connector.dart';
import 'package:gpt_remote_operations/session/supervisor_observation_client.dart';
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
    currentOperationId: null,
  );
}

ServiceTreeSnapshot testSnapshot(List<ServiceObservation> services) {
  return ServiceTreeSnapshot(
    summary: switch (services) {
      _
          when services.every(
            (service) =>
                service.desiredState == DesiredState.stopped &&
                service.lifecycleState == LifecycleState.stopped,
          ) =>
        StackSummary.stopped,
      _
          when services.any(
            (service) =>
                service.lifecycleState == LifecycleState.failed ||
                service.healthState == HealthState.unhealthy,
          ) =>
        StackSummary.unhealthy,
      _
          when services.every(
            (service) =>
                service.lifecycleState == LifecycleState.running &&
                service.healthState == HealthState.healthy,
          ) =>
        StackSummary.healthy,
      _ => StackSummary.unknown,
    },
    services: services,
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

  SupervisorObservationClientFactory get factory =>
      (ConnectedSupervisorSession session) => _client;

  Future<void> dispose() => _client.dispose();
}

final class _ControlledObservationClient
    implements SupervisorObservationClient {
  _ControlledObservationClient(this._initialEvents);

  final List<EventEnvelope> _initialEvents;
  final List<StreamController<EventEnvelope>> _controllers =
      <StreamController<EventEnvelope>>[];

  @override
  Stream<EventEnvelope> events({int? after}) {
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
