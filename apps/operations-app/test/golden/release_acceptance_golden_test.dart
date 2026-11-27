import 'dart:io';

import 'package:flutter/rendering.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:gpt_remote_operations/app.dart';
import 'package:gpt_remote_operations/session/supervisor_connector.dart';
import 'package:gpt_remote_operations/session/supervisor_observation_client.dart';
import 'package:gpt_remote_operations/session/supervisor_operation_client.dart';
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
  });

  testWidgets('release acceptance 1024x720 dark tree', (tester) async {
    final observation = _healthyDriver();
    addTearDown(observation.dispose);
    await _pump(
      tester,
      size: const Size(1024, 720),
      brightness: Brightness.dark,
      observationFactory: observation.factory,
    );
    await expectLater(
      find.byType(Scaffold),
      matchesGoldenFile('goldens/connected-dark-1024x720.png'),
    );
  });

  for (final ratio in <double>[1.5, 2.0]) {
    testWidgets(
      'release acceptance ${ratio}x DPI preserves 1024x720 logical layout',
      (tester) async {
        final observation = _healthyDriver();
        addTearDown(observation.dispose);
        await _pump(
          tester,
          size: const Size(1024, 720),
          devicePixelRatio: ratio,
          brightness: Brightness.light,
          observationFactory: observation.factory,
        );
        final boundary = tester.renderObject<RenderRepaintBoundary>(
          find.byKey(const Key('release-acceptance-root')),
        );
        final image = await boundary.toImage(pixelRatio: ratio);
        try {
          await expectLater(
            image,
            matchesGoldenFile(
              'goldens/connected-light-1024x720-dpr${ratio.toStringAsFixed(1)}.png',
            ),
          );
        } finally {
          image.dispose();
        }
        expect(
          tester.view.physicalSize / tester.view.devicePixelRatio,
          const Size(1024, 720),
        );
        expect(
          await _imageSize(boundary, ratio),
          Size(1024 * ratio, 720 * ratio),
        );
      },
    );
  }

  testWidgets('release acceptance keyboard focus ring', (tester) async {
    final observation = _healthyDriver();
    addTearDown(observation.dispose);
    await _pump(
      tester,
      size: const Size(1440, 900),
      brightness: Brightness.light,
      observationFactory: observation.factory,
    );
    await tester.sendKeyEvent(LogicalKeyboardKey.tab);
    await tester.pumpAndSettle();
    expect(FocusManager.instance.primaryFocus, isNotNull);
    await expectLater(
      find.byType(Scaffold),
      matchesGoldenFile('goldens/keyboard-focus-light-1440x900.png'),
    );
  });

  testWidgets('release acceptance Start has no confirmation dialog', (
    tester,
  ) async {
    final observation = ObservationStreamDriver(<EventEnvelope>[
      testEnvelope(
        eventType: EventType.snapshot,
        payload: testSnapshot(<ServiceObservation>[
          testGatewayObservation(
            lifecycleState: LifecycleState.stopped,
            healthState: HealthState.unknown,
            desiredState: DesiredState.stopped,
          ),
        ]).toJson(),
      ),
    ]);
    addTearDown(observation.dispose);
    final operations = _operationsDriver();
    await _pump(
      tester,
      size: const Size(1440, 900),
      brightness: Brightness.light,
      observationFactory: observation.factory,
      operationFactory: operations.factory,
    );
    await tester.tap(find.byKey(const Key('operation-start-gateway')));
    await tester.pump();
    expect(find.byType(AlertDialog), findsNothing);
    expect(operations.submittedActions, <OperationAction>[
      OperationAction.start,
    ]);
  });

  testWidgets('release acceptance Stop confirmation', (tester) async {
    final observation = _healthyDriver();
    addTearDown(observation.dispose);
    await _pump(
      tester,
      size: const Size(1440, 900),
      brightness: Brightness.light,
      observationFactory: observation.factory,
      operationFactory: _operationsDriver().factory,
    );
    await tester.tap(find.byKey(const Key('operation-stop-gateway')));
    await tester.pumpAndSettle();
    await expectLater(
      find.byType(MaterialApp),
      matchesGoldenFile('goldens/confirm-stop-light-1440x900.png'),
    );
  });

  testWidgets('release acceptance Restart confirmation', (tester) async {
    final observation = _healthyDriver();
    addTearDown(observation.dispose);
    await _pump(
      tester,
      size: const Size(1440, 900),
      brightness: Brightness.light,
      observationFactory: observation.factory,
      operationFactory: _operationsDriver().factory,
    );
    await tester.tap(find.byKey(const Key('operation-restart-gateway')));
    await tester.pumpAndSettle();
    await expectLater(
      find.byType(MaterialApp),
      matchesGoldenFile('goldens/confirm-restart-light-1440x900.png'),
    );
  });

  testWidgets('release acceptance strong Force stop confirmation', (
    tester,
  ) async {
    final observation = _healthyDriver();
    addTearDown(observation.dispose);
    await _pump(
      tester,
      size: const Size(1440, 900),
      brightness: Brightness.light,
      observationFactory: observation.factory,
      operationFactory: _operationsDriver().factory,
    );
    await tester.tap(find.byKey(const Key('operation-force-stop-gateway')));
    await tester.pumpAndSettle();
    await expectLater(
      find.byType(MaterialApp),
      matchesGoldenFile('goldens/confirm-force-stop-light-1440x900.png'),
    );
  });

  testWidgets('release acceptance Start all confirmation', (tester) async {
    final observation = _healthyDriver();
    addTearDown(observation.dispose);
    await _pump(
      tester,
      size: const Size(1440, 900),
      brightness: Brightness.light,
      observationFactory: observation.factory,
      operationFactory: _operationsDriver().factory,
    );
    await tester.tap(find.byKey(const Key('stack-start-all')));
    await tester.pumpAndSettle();
    await expectLater(
      find.byType(MaterialApp),
      matchesGoldenFile('goldens/stack-start-confirmation-light-1440x900.png'),
    );
  });

  testWidgets('release acceptance app-server active Turn warning', (
    tester,
  ) async {
    final observation = ObservationStreamDriver(<EventEnvelope>[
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
            failureCategory: FailureCategory.appServerCrashed,
            initializationState: AppServerInitializationState.failed,
          ),
        ]).toJson(),
      ),
    ]);
    addTearDown(observation.dispose);
    await _pump(
      tester,
      size: const Size(1440, 900),
      brightness: Brightness.light,
      observationFactory: observation.factory,
      operationFactory: _operationsDriver().factory,
    );
    final restart = find.byKey(const Key('operation-restart-codex-app-server'));
    await tester.scrollUntilVisible(
      restart,
      320,
      scrollable: find.byType(Scrollable).first,
    );
    await tester.pumpAndSettle();
    await tester.tap(restart);
    await tester.pumpAndSettle();
    expect(find.textContaining('正在进行的 Codex Turn 会中断'), findsOneWidget);
    await expectLater(
      find.byType(MaterialApp),
      matchesGoldenFile(
        'goldens/confirm-app-server-active-turn-light-1440x900.png',
      ),
    );
  });

  testWidgets('release acceptance Supervisor restart confirmation', (
    tester,
  ) async {
    await _pump(
      tester,
      size: const Size(1440, 900),
      brightness: Brightness.light,
      connector: const _FixedConnector(
        DisconnectedSupervisorSession(
          failure: ConnectionFailure(
            kind: ConnectionFailureKind.staleSession,
            descriptorPath: testDescriptorPath,
          ),
        ),
      ),
    );
    await tester.tap(find.byKey(const Key('restart-supervisor')));
    await tester.pumpAndSettle();
    await expectLater(
      find.byType(MaterialApp),
      matchesGoldenFile(
        'goldens/confirm-restart-supervisor-light-1440x900.png',
      ),
    );
  });

  for (final category in FailureCategory.values) {
    testWidgets('release acceptance Failure Category ${category.wireValue}', (
      tester,
    ) async {
      final observation = _failureDriver(category);
      addTearDown(observation.dispose);
      await _pump(
        tester,
        size: const Size(1440, 900),
        brightness: Brightness.light,
        observationFactory: observation.factory,
      );
      final label = find.text('失败分类：${category.wireValue}');
      await tester.scrollUntilVisible(
        label,
        320,
        scrollable: find.byType(Scrollable).first,
      );
      await tester.pumpAndSettle();
      await expectLater(
        find.byType(Scaffold),
        matchesGoldenFile(
          'goldens/failure-${category.wireValue}-light-1440x900.png',
        ),
      );
    });
  }

  testWidgets('release acceptance cached-data replay gap label', (
    tester,
  ) async {
    final snapshot = testSnapshot(<ServiceObservation>[
      testGatewayObservation(),
      testGatewayObservation(
        serviceId: ServiceId.hostAgent,
        gatewayConnectivity: GatewayConnectivity.connected,
      ),
    ]).toJson();
    snapshot['replayGap'] = true;
    snapshot['asOfSequence'] = 17;
    final observation = ObservationStreamDriver(<EventEnvelope>[
      testEnvelope(eventType: EventType.snapshot, payload: snapshot),
    ]);
    addTearDown(observation.dispose);
    await _pump(
      tester,
      size: const Size(1024, 720),
      brightness: Brightness.light,
      observationFactory: observation.factory,
    );
    await expectLater(
      find.byType(Scaffold),
      matchesGoldenFile('goldens/cached-replay-gap-light-1024x720.png'),
    );
  });
}

ObservationStreamDriver _healthyDriver() {
  return ObservationStreamDriver(<EventEnvelope>[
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
          initializationState: AppServerInitializationState.initialized,
        ),
      ]).toJson(),
    ),
  ]);
}

ObservationStreamDriver _failureDriver(FailureCategory category) {
  final appServerCategory = switch (category) {
    FailureCategory.codexCliMissing ||
    FailureCategory.codexNotAuthenticated ||
    FailureCategory.appServerStartFailed ||
    FailureCategory.appServerCrashed ||
    FailureCategory.appServerIncompatible => true,
    _ => false,
  };
  final serviceId = appServerCategory
      ? ServiceId.codexAppServer
      : category == FailureCategory.hostAgentInvalidResponse ||
            category == FailureCategory.hostAgentUnreachable ||
            category == FailureCategory.hostAgentGatewayDisconnected
      ? ServiceId.hostAgent
      : ServiceId.gateway;
  return ObservationStreamDriver(<EventEnvelope>[
    testEnvelope(
      eventType: EventType.snapshot,
      payload: testSnapshot(<ServiceObservation>[
        testGatewayObservation(
          failureCategory: serviceId == ServiceId.gateway ? category : null,
          lifecycleState: serviceId == ServiceId.gateway
              ? LifecycleState.failed
              : LifecycleState.running,
          healthState: serviceId == ServiceId.gateway
              ? HealthState.unhealthy
              : HealthState.healthy,
        ),
        testGatewayObservation(
          serviceId: ServiceId.hostAgent,
          gatewayConnectivity: GatewayConnectivity.connected,
          failureCategory: serviceId == ServiceId.hostAgent ? category : null,
          lifecycleState: serviceId == ServiceId.hostAgent
              ? LifecycleState.failed
              : LifecycleState.running,
          healthState: serviceId == ServiceId.hostAgent
              ? HealthState.unhealthy
              : HealthState.healthy,
        ),
        testGatewayObservation(
          serviceId: ServiceId.codexAppServer,
          parentServiceId: ServiceId.hostAgent,
          initializationState: serviceId == ServiceId.codexAppServer
              ? AppServerInitializationState.failed
              : AppServerInitializationState.initialized,
          failureCategory: serviceId == ServiceId.codexAppServer
              ? category
              : null,
          lifecycleState: serviceId == ServiceId.codexAppServer
              ? LifecycleState.failed
              : LifecycleState.running,
          healthState: serviceId == ServiceId.codexAppServer
              ? HealthState.unhealthy
              : HealthState.healthy,
        ),
      ]).toJson(),
    ),
  ]);
}

OperationClientDriver _operationsDriver() {
  return OperationClientDriver(
    onSubmit: ({
      required serviceId,
      required action,
      required clientOperationId,
      confirmation,
    }) async => testOperation(action: action, serviceId: serviceId),
    onSubmitStack: ({
      required action,
      required clientOperationId,
      confirmation,
    }) async => testStackOperation(action: action),
  );
}

Future<void> _pump(
  WidgetTester tester, {
  required Size size,
  required Brightness brightness,
  double devicePixelRatio = 1,
  SupervisorConnector? connector,
  SupervisorObservationClientFactory? observationFactory,
  SupervisorOperationClientFactory? operationFactory,
  ConfigurationClientDriver? configurationDriver,
}) async {
  final resolvedConfigurationDriver =
      configurationDriver ?? ConfigurationClientDriver();
  tester.view.physicalSize = size * devicePixelRatio;
  tester.view.devicePixelRatio = devicePixelRatio;
  addTearDown(tester.view.resetPhysicalSize);
  addTearDown(tester.view.resetDevicePixelRatio);
  await tester.pumpWidget(
    RepaintBoundary(
      key: const Key('release-acceptance-root'),
      child: OperationsApp(
        connector: connector ?? _FixedConnector(testConnectedSession()),
        observationClientFactory:
            observationFactory ?? createLoopbackObservationClient,
        operationClientFactory:
            operationFactory ?? createLoopbackOperationClient,
        configurationClientFactory: resolvedConfigurationDriver.factory,
        themeMode: brightness == Brightness.dark
            ? ThemeMode.dark
            : ThemeMode.light,
      ),
    ),
  );
  await tester.pumpAndSettle();
}

final class _FixedConnector implements SupervisorConnector {
  const _FixedConnector(this.result);

  final SupervisorConnectionResult result;

  @override
  Future<SupervisorConnectionResult> connect() async => result;
}

Future<Size> _imageSize(
  RenderRepaintBoundary boundary,
  double pixelRatio,
) async {
  final image = await boundary.toImage(pixelRatio: pixelRatio);
  try {
    return Size(image.width.toDouble(), image.height.toDouble());
  } finally {
    image.dispose();
  }
}
