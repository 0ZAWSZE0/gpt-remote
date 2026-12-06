import 'dart:io';

import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:gpt_remote_operations/app.dart';
import 'package:gpt_remote_operations/session/supervisor_connector.dart';
import 'package:gpt_remote_operations/session/supervisor_observation_client.dart';
import 'package:material_ui/material_ui.dart';
import 'package:operations_protocol/operations_protocol.dart';

import '../support/service_fixtures.dart';

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();

  setUpAll(() async {
    final fontLoader = FontLoader('NotoSansSC')
      ..addFont(rootBundle.load('assets/fonts/NotoSansSC-Regular.ttf'));
    await fontLoader.load();

    final flutterRoot =
        Platform.environment['FLUTTER_ROOT'] ?? r'D:\tools\flutter';
    final iconBytes = await File(
      '$flutterRoot/bin/cache/artifacts/material_fonts/materialicons-regular.otf',
    ).readAsBytes();
    final iconLoader = FontLoader('MaterialIcons')
      ..addFont(Future.value(ByteData.sublistView(iconBytes)));
    await iconLoader.load();

    final lucideLoader = FontLoader('packages/forui_lucide/ForuiLucideIcons')
      ..addFont(rootBundle.load('packages/forui_lucide/assets/lucide.ttf'));
    await lucideLoader.load();
  });

  testWidgets('connected desktop golden at 1440x900 light', (tester) async {
    final driver = _healthyDriver();
    addTearDown(driver.dispose);
    await _pumpGolden(
      tester,
      size: const Size(1440, 900),
      brightness: Brightness.light,
      connector: _FixedConnector(testConnectedSession()),
      observationFactory: driver.factory,
    );
    await expectLater(
      find.byKey(const Key('desktop-window-frame')),
      matchesGoldenFile('goldens/connected-light-1440x900.png'),
    );
  });

  testWidgets('connected desktop golden at 1440x900 dark', (tester) async {
    final driver = _healthyDriver();
    addTearDown(driver.dispose);
    await _pumpGolden(
      tester,
      size: const Size(1440, 900),
      brightness: Brightness.dark,
      connector: _FixedConnector(testConnectedSession()),
      observationFactory: driver.factory,
    );
    await expectLater(
      find.byKey(const Key('desktop-window-frame')),
      matchesGoldenFile('goldens/connected-dark-1440x900.png'),
    );
  });

  testWidgets('connected desktop golden at 1024x720 light', (tester) async {
    final driver = _healthyDriver();
    addTearDown(driver.dispose);
    await _pumpGolden(
      tester,
      size: const Size(1024, 720),
      brightness: Brightness.light,
      connector: _FixedConnector(testConnectedSession()),
      observationFactory: driver.factory,
    );
    await expectLater(
      find.byKey(const Key('desktop-window-frame')),
      matchesGoldenFile('goldens/connected-light-1024x720.png'),
    );
  });

  testWidgets('Host Agent disconnected and app-server failed at 1024x720', (
    tester,
  ) async {
    final driver = ObservationStreamDriver([
      testEnvelope(
        eventType: EventType.snapshot,
        payload: testSnapshot(<ServiceObservation>[
          testGatewayObservation(),
          testGatewayObservation(
            serviceId: ServiceId.hostAgent,
            gatewayConnectivity: GatewayConnectivity.disconnected,
          ),
          testGatewayObservation(
            serviceId: ServiceId.codexAppServer,
            parentServiceId: ServiceId.hostAgent,
            lifecycleState: LifecycleState.failed,
            healthState: HealthState.unhealthy,
            failureCategory: FailureCategory.appServerStartFailed,
            initializationState: AppServerInitializationState.failed,
          ),
        ]).toJson(),
      ),
    ]);
    addTearDown(driver.dispose);
    await _pumpGolden(
      tester,
      size: const Size(1024, 720),
      brightness: Brightness.light,
      connector: _FixedConnector(testConnectedSession()),
      observationFactory: driver.factory,
    );
    await expectLater(
      find.byKey(const Key('desktop-window-frame')),
      matchesGoldenFile(
        'goldens/host-agent-disconnected-app-server-failed-light-1024x720.png',
      ),
    );
  });

  testWidgets('app-server failed controls at 1440x900 light', (tester) async {
    final driver = ObservationStreamDriver([
      testEnvelope(
        eventType: EventType.snapshot,
        payload: testSnapshot(<ServiceObservation>[
          testGatewayObservation(),
          testGatewayObservation(
            serviceId: ServiceId.hostAgent,
            gatewayConnectivity: GatewayConnectivity.connected,
          ),
          testGatewayObservation(
            serviceId: ServiceId.codexAppServer,
            parentServiceId: ServiceId.hostAgent,
            lifecycleState: LifecycleState.failed,
            healthState: HealthState.unhealthy,
            failureCategory: FailureCategory.appServerStartFailed,
            initializationState: AppServerInitializationState.failed,
          ),
        ]).toJson(),
      ),
    ]);
    addTearDown(driver.dispose);
    await _pumpGolden(
      tester,
      size: const Size(1440, 900),
      brightness: Brightness.light,
      connector: _FixedConnector(testConnectedSession()),
      observationFactory: driver.factory,
    );

    await expectLater(
      find.byKey(const Key('desktop-window-frame')),
      matchesGoldenFile(
        'goldens/app-server-controls-failed-light-1440x900.png',
      ),
    );
  });

  testWidgets('failed configuration and explicit rollback at 1440x900', (
    tester,
  ) async {
    final driver = ObservationStreamDriver(<EventEnvelope>[
      testEnvelope(
        eventType: EventType.snapshot,
        payload: testSnapshot(<ServiceObservation>[
          testGatewayObservation(),
          testGatewayObservation(
            serviceId: ServiceId.hostAgent,
            gatewayConnectivity: GatewayConnectivity.connected,
          ),
        ]).toJson(),
      ),
    ]);
    addTearDown(driver.dispose);
    final applied = testConfigurationRevision(
      revisionId: 1,
      gateway: testGatewayConfiguration(port: 8787),
    );
    final candidate = testConfigurationRevision(
      revisionId: 2,
      gateway: testGatewayConfiguration(
        port: 9898,
        dataDirectory: r'D:\Services\GatewayData',
      ),
    );
    final configurations = ConfigurationClientDriver(
      gatewayConfiguration: testConfigurationState(
        pending: candidate,
        active: candidate,
        applied: applied,
        lastKnownGood: applied,
        rollbackAvailable: true,
        failedAttempt: ConfigurationAttempt(
          id: 'configuration-attempt-2',
          revisionId: 2,
          status: ConfigurationAttemptStatus.failed,
          failureCategory: FailureCategory.gatewayInvalidResponse,
          message: 'Health threshold was not reached.',
          startedAt: testStartedAt,
          finishedAt: testStartedAt,
        ),
      ),
    );
    await _pumpGolden(
      tester,
      size: const Size(1440, 900),
      brightness: Brightness.light,
      connector: _FixedConnector(testConnectedSession()),
      observationFactory: driver.factory,
      configurationDriver: configurations,
    );
    await tester.tap(find.byKey(const Key('workspace-nav-settings')));
    await tester.pumpAndSettle();
    await tester.scrollUntilVisible(
      find.byKey(const Key('configuration-failed-attempt-gateway')),
      320,
      scrollable: find.byType(Scrollable).first,
    );
    await tester.pumpAndSettle();
    await expectLater(
      find.byKey(const Key('desktop-window-frame')),
      matchesGoldenFile('goldens/configuration-failed-light-1440x900.png'),
    );
  });

  testWidgets('disconnected desktop golden at 1024x720', (tester) async {
    await _pumpGolden(
      tester,
      size: const Size(1024, 720),
      brightness: Brightness.light,
      connector: _FixedConnector(
        const DisconnectedSupervisorSession(
          failure: ConnectionFailure(
            kind: ConnectionFailureKind.unavailable,
            descriptorPath: testDescriptorPath,
          ),
        ),
      ),
    );
    await expectLater(
      find.byKey(const Key('desktop-window-frame')),
      matchesGoldenFile('goldens/disconnected-light-1024x720.png'),
    );
  });
  testWidgets('Stop all confirmation at 1440x900 light', (tester) async {
    final driver = _healthyDriver();
    addTearDown(driver.dispose);
    await _pumpGolden(
      tester,
      size: const Size(1440, 900),
      brightness: Brightness.light,
      connector: _FixedConnector(testConnectedSession()),
      observationFactory: driver.factory,
    );
    await tester.tap(find.byKey(const Key('stack-stop-all')));
    await tester.pumpAndSettle();
    await expectLater(
      find.byType(MaterialApp),
      matchesGoldenFile('goldens/stack-stop-confirmation-light-1440x900.png'),
    );
  });

  testWidgets('Stop all confirmation at 1024x720 light', (tester) async {
    final driver = _healthyDriver();
    addTearDown(driver.dispose);
    await _pumpGolden(
      tester,
      size: const Size(1024, 720),
      brightness: Brightness.light,
      connector: _FixedConnector(testConnectedSession()),
      observationFactory: driver.factory,
    );
    await tester.tap(find.byKey(const Key('stack-stop-all')));
    await tester.pumpAndSettle();
    await expectLater(
      find.byType(MaterialApp),
      matchesGoldenFile('goldens/stack-stop-confirmation-light-1024x720.png'),
    );
  });

  testWidgets('Stop all waiting choice at 1440x900 light', (tester) async {
    final driver = _waitingStackDriver();
    addTearDown(driver.dispose);
    await _pumpGolden(
      tester,
      size: const Size(1440, 900),
      brightness: Brightness.light,
      connector: _FixedConnector(testConnectedSession()),
      observationFactory: driver.factory,
    );
    await expectLater(
      find.byKey(const Key('desktop-window-frame')),
      matchesGoldenFile('goldens/stack-stop-waiting-light-1440x900.png'),
    );
  });

  testWidgets('Stop all waiting choice at 1440x900 dark', (tester) async {
    final driver = _waitingStackDriver();
    addTearDown(driver.dispose);
    await _pumpGolden(
      tester,
      size: const Size(1440, 900),
      brightness: Brightness.dark,
      connector: _FixedConnector(testConnectedSession()),
      observationFactory: driver.factory,
    );
    await expectLater(
      find.byKey(const Key('desktop-window-frame')),
      matchesGoldenFile('goldens/stack-stop-waiting-dark-1440x900.png'),
    );
  });

  testWidgets('Stop all waiting choice at 1024x720 light', (tester) async {
    final driver = _waitingStackDriver();
    addTearDown(driver.dispose);
    await _pumpGolden(
      tester,
      size: const Size(1024, 720),
      brightness: Brightness.light,
      connector: _FixedConnector(testConnectedSession()),
      observationFactory: driver.factory,
    );
    await expectLater(
      find.byKey(const Key('desktop-window-frame')),
      matchesGoldenFile('goldens/stack-stop-waiting-light-1024x720.png'),
    );
  });
}

ObservationStreamDriver _healthyDriver() {
  final snapshot = testSnapshot(<ServiceObservation>[
    testGatewayObservation(),
    testGatewayObservation(
      serviceId: ServiceId.hostAgent,
      gatewayConnectivity: GatewayConnectivity.connected,
    ),
    testGatewayObservation(
      serviceId: ServiceId.codexAppServer,
      parentServiceId: ServiceId.hostAgent,
      initializationState: AppServerInitializationState.initialized,
    ),
  ]);
  return ObservationStreamDriver([
    testEnvelope(eventType: EventType.snapshot, payload: snapshot.toJson()),
  ]);
}

Future<void> _pumpGolden(
  WidgetTester tester, {
  required Size size,
  required Brightness brightness,
  required SupervisorConnector connector,
  SupervisorObservationClientFactory? observationFactory,
  ConfigurationClientDriver? configurationDriver,
}) async {
  tester.view.physicalSize = size;
  tester.view.devicePixelRatio = 1;
  addTearDown(tester.view.resetPhysicalSize);
  addTearDown(tester.view.resetDevicePixelRatio);

  final resolvedConfigurationDriver =
      configurationDriver ?? ConfigurationClientDriver();
  await tester.pumpWidget(
    OperationsApp(
      connector: connector,
      observationClientFactory:
          observationFactory ?? createLoopbackObservationClient,
      configurationClientFactory: resolvedConfigurationDriver.factory,
      themeMode: brightness == Brightness.dark
          ? ThemeMode.dark
          : ThemeMode.light,
    ),
  );
  await tester.pump();
  await tester.pump(const Duration(milliseconds: 350));
}

final class _FixedConnector implements SupervisorConnector {
  const _FixedConnector(this.result);

  final SupervisorConnectionResult result;

  @override
  Future<SupervisorConnectionResult> connect() async => result;
}

ObservationStreamDriver _waitingStackDriver() {
  final snapshot = testSnapshot(<ServiceObservation>[
    testGatewayObservation(),
    testGatewayObservation(
      serviceId: ServiceId.hostAgent,
      gatewayConnectivity: GatewayConnectivity.connected,
    ),
    testGatewayObservation(
      serviceId: ServiceId.codexAppServer,
      parentServiceId: ServiceId.hostAgent,
      initializationState: AppServerInitializationState.initialized,
    ),
  ]);
  final operation = testStackOperation(
    status: OperationStatus.waitingForUserChoice,
    progress: 0.5,
    message: 'Host Agent did not stop gracefully.',
    currentStepId: 'host-agent-stop',
    choice: const StackChoicePrompt(
      reason: 'host-agent-stop-timeout',
      options: <StackChoice>[
        StackChoice.forceStop,
        StackChoice.continueWithoutGateway,
      ],
    ),
    steps: <StackStep>[
      testStackStep(
        stepId: 'host-agent-stop',
        serviceId: ServiceId.hostAgent,
        status: StackStepStatus.stopTimedOut,
        reasonCode: 'graceful_stop_timeout',
        message: 'Host Agent did not stop within 15 seconds.',
      ),
      testStackStep(
        stepId: 'codex-app-server-stop',
        serviceId: ServiceId.codexAppServer,
        status: StackStepStatus.stopTimedOut,
        reasonCode: 'host_agent_stop_timeout',
        message: 'The nested process remains owned by Host Agent.',
      ),
      testStackStep(stepId: 'gateway-stop', serviceId: ServiceId.gateway),
    ],
  );
  return ObservationStreamDriver(<EventEnvelope>[
    testEnvelope(
      eventType: EventType.snapshot,
      sequence: 0,
      payload: snapshot.toJson(),
    ),
    testEnvelope(
      eventType: EventType.operation,
      sequence: 1,
      payload: operation.toJson(),
    ),
  ]);
}
