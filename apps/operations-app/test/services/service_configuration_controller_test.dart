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

  test('applies Network Readiness events and runs a bounded check', () async {
    final readiness = testNetworkReadinessReport(
      overall: NetworkReadinessOverall.fail,
      checks: <NetworkReadinessCheck>[
        testNetworkReadinessCheck(
          id: 'firewall',
          status: NetworkReadinessCheckStatus.fail,
          failureCategory:
              NetworkReadinessFailureCategory.firewallMisconfigured,
          summary: 'Private inbound access is missing.',
          nextActions: <NetworkReadinessAction>[testNetworkReadinessAction()],
        ),
      ],
    );
    final observations = ObservationStreamDriver(<EventEnvelope>[
      testEnvelope(
        eventType: EventType.snapshot,
        payload: testSnapshot(<ServiceObservation>[testGatewayObservation()])
            .toJson(),
      ),
      testEnvelope(
        eventType: EventType.networkReadiness,
        sequence: 7,
        payload: readiness.toJson(),
      ),
    ]);
    final configurations = ConfigurationClientDriver();
    final operations = OperationClientDriver(
      onSubmit: ({
        required serviceId,
        required action,
        required clientOperationId,
        confirmation,
      }) async => testOperation(),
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
      controller.networkReadiness?.result?.overall,
      NetworkReadinessOverall.fail,
    );
    expect(controller.networkReadiness?.sequence, 7);

    await controller.runNetworkReadinessCheck();
    expect(configurations.networkReadinessChecks, 1);
    expect(
      controller.networkReadiness?.result?.overall,
      NetworkReadinessOverall.pass,
    );
  });
  test(
    'loads and updates the WebUI password without exposing credentials',
    () async {
      final observations = ObservationStreamDriver(<EventEnvelope>[
        testEnvelope(
          eventType: EventType.snapshot,
          payload: testSnapshot(<ServiceObservation>[testGatewayObservation()])
              .toJson(),
        ),
      ]);
      final configurations = ConfigurationClientDriver(
        gatewayPassword: const GatewayPasswordStatus(
          configured: true,
          password: 'current-password',
        ),
      );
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

      expect(controller.gatewayPassword?.configured, isTrue);
      expect(configurations.passwordReads, 1);

      await controller.saveGatewayPassword(newPassword: 'new-password');

      expect(configurations.passwordSaves, 1);
      expect(configurations.lastNewPassword, 'new-password');
      expect(controller.gatewayPassword?.configured, isTrue);
      expect(controller.gatewayPassword?.password, 'new-password');
      expect(controller.passwordSuccess, contains('所有已有网页登录会话均已退出'));
      expect(controller.passwordError, isNull);
    },
  );
  test('retries a transient WebUI password load failure', () async {
    final observations = ObservationStreamDriver(<EventEnvelope>[
      testEnvelope(
        eventType: EventType.snapshot,
        payload: testSnapshot(<ServiceObservation>[testGatewayObservation()])
            .toJson(),
      ),
    ]);
    final configurations = ConfigurationClientDriver(
      gatewayPassword: const GatewayPasswordStatus(
        configured: true,
        password: 'current-password',
      ),
    )..passwordReadFailures = 1;
    final operations = OperationClientDriver(
      onSubmit: ({
        required serviceId,
        required action,
        required clientOperationId,
        confirmation,
      }) async => testOperation(),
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
    await Future<void>.delayed(const Duration(milliseconds: 400));

    expect(configurations.passwordReads, 2);
    expect(controller.gatewayPassword?.configured, isTrue);
    expect(controller.passwordError, isNull);
  });
}
