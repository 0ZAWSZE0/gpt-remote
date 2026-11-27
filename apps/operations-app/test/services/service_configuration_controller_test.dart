import 'package:flutter_test/flutter_test.dart';
import 'package:gpt_remote_operations/features/services/service_tree_controller.dart';
import 'package:operations_protocol/operations_protocol.dart';

import '../support/service_fixtures.dart';

void main() {
  test('loads, saves, and exposes pending configuration state', () async {
    final observations = ObservationStreamDriver(<EventEnvelope>[
      testEnvelope(
        eventType: EventType.snapshot,
        payload: testSnapshot(<ServiceObservation>[testGatewayObservation()])
            .toJson(),
      ),
    ]);
    final configurations = ConfigurationClientDriver();
    final operations = OperationClientDriver(
      onSubmit:
          ({
            required serviceId,
            required action,
            required clientOperationId,
            confirmation,
          }) async => testOperation(
            serviceId: serviceId,
            action: action,
            status: OperationStatus.succeeded,
          ),
    );
    final controller = ServiceTreeController(
      session: testConnectedSession(),
      clientFactory: observations.factory,
      operationClientFactory: operations.factory,
      configurationClientFactory: configurations.factory,
    );
    addTearDown(() async {
      controller.dispose();
      await observations.dispose();
    });

    controller.start();
    await Future<void>.delayed(Duration.zero);
    await Future<void>.delayed(Duration.zero);

    expect(
      controller.configuration(ServiceId.gateway)?.active?.gateway?.port,
      8787,
    );
    expect(
      controller
          .configuration(ServiceId.hostAgent)
          ?.active
          ?.hostAgent
          ?.displayName,
      'Owner desktop',
    );
    expect(controller.globalSettings?.revision, 1);

    await controller.saveGatewayConfiguration(
      testGatewayConfiguration(port: 9898),
    );
    expect(configurations.lastGatewaySave?.port, 9898);
    expect(
      controller.configuration(ServiceId.gateway)?.pending?.gateway?.port,
      9898,
    );
    expect(
      controller.configuration(ServiceId.gateway)?.restartRequired,
      isTrue,
    );

    await controller.saveGlobalSettings(
      testGlobalSettings(
        healthIntervalSeconds: 30,
        logRetentionDays: 3,
        lanAddress: '192.168.1.20',
        supervisorLoginStart: false,
      ),
    );
    expect(controller.globalSettings?.revision, 2);
    expect(configurations.lastGlobalSettingsSave?.healthIntervalSeconds, 30);
  });
}
