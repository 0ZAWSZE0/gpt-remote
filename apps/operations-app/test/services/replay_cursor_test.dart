import 'package:flutter_test/flutter_test.dart';
import 'package:gpt_remote_operations/features/services/service_tree_controller.dart';
import 'package:operations_protocol/operations_protocol.dart';

import '../support/service_fixtures.dart';

void main() {
  test('snapshot control frames do not advance the replay cursor', () async {
    final driver = ObservationStreamDriver(<EventEnvelope>[
      testEnvelope(
        eventType: EventType.snapshot,
        sequence: 0,
        payload: testSnapshot(<ServiceObservation>[testGatewayObservation()])
            .toJson(),
      ),
    ]);
    addTearDown(driver.dispose);
    final controller = ServiceTreeController(
      session: testConnectedSession(),
      clientFactory: driver.factory,
      operationClientFactory: _operationDriver().factory,
      configurationClientFactory: ConfigurationClientDriver().factory,
    );
    addTearDown(controller.dispose);

    controller.start();
    await _drain();
    controller.retry();
    await _drain();

    expect(driver.requestedAfter, <int?>[null, null]);
  });

  test('duplicate sequence IDs are ignored and reconnect resumes after the last accepted event', () async {
    final driver = ObservationStreamDriver(<EventEnvelope>[
      testEnvelope(
        eventType: EventType.snapshot,
        sequence: 0,
        payload: testSnapshot(<ServiceObservation>[testGatewayObservation()])
            .toJson(),
      ),
    ]);
    addTearDown(driver.dispose);
    final controller = ServiceTreeController(
      session: testConnectedSession(),
      clientFactory: driver.factory,
      operationClientFactory: _operationDriver().factory,
      configurationClientFactory: ConfigurationClientDriver().factory,
    );
    addTearDown(controller.dispose);

    controller.start();
    await _drain();
    driver.emit(
      testEnvelope(
        eventType: EventType.serviceObservation,
        sequence: 5,
        payload: testGatewayObservation(
          healthState: HealthState.unhealthy,
          failureCategory: FailureCategory.gatewayUnreachable,
        ).toJson(),
      ),
    );
    await _drain();
    expect(
      controller.snapshot!.services.single.healthState,
      HealthState.unhealthy,
    );

    driver.emit(
      testEnvelope(
        eventType: EventType.serviceObservation,
        sequence: 5,
        payload: testGatewayObservation(healthState: HealthState.healthy)
            .toJson(),
      ),
    );
    await _drain();
    expect(
      controller.snapshot!.services.single.healthState,
      HealthState.unhealthy,
    );

    controller.retry();
    await _drain();
    expect(driver.requestedAfter, <int?>[null, 5]);
  });
}

OperationClientDriver _operationDriver() {
  return OperationClientDriver(
    onSubmit: ({
      required serviceId,
      required action,
      required clientOperationId,
      confirmation,
    }) async => testOperation(),
  );
}

Future<void> _drain() async {
  await Future<void>.delayed(Duration.zero);
  await Future<void>.delayed(Duration.zero);
}
