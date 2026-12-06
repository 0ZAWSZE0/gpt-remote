import 'package:flutter_test/flutter_test.dart';
import 'package:forui/forui.dart';
import 'package:gpt_remote_operations/features/services/operations_overview.dart';
import 'package:gpt_remote_operations/theme/app_theme.dart';
import 'package:material_ui/material_ui.dart';
import 'package:operations_protocol/operations_protocol.dart';

import '../support/service_fixtures.dart';

void main() {
  testWidgets(
    '本机助手 exposes root controls and warns that restart interrupts Turns',
    (tester) async {
      final requests =
          <
            ({
              ServiceId serviceId,
              OperationAction action,
              String? confirmation,
            })
          >[];
      await _pumpServices(
        tester,
        services: <ServiceObservation>[
          testGatewayObservation(),
          testGatewayObservation(serviceId: ServiceId.hostAgent),
          _appServer(),
        ],
        onOperation: (serviceId, action, {confirmation}) async {
          requests.add((
            serviceId: serviceId,
            action: action,
            confirmation: confirmation,
          ));
        },
      );

      expect(find.byKey(const Key('operation-start-host-agent')), findsNothing);
      expect(
        find.byKey(const Key('operation-stop-host-agent')),
        findsOneWidget,
      );
      expect(
        find.byKey(const Key('operation-restart-host-agent')),
        findsOneWidget,
      );
      expect(
        find.byKey(const Key('operation-force-stop-host-agent')),
        findsOneWidget,
      );

      final restart = find.byKey(const Key('operation-restart-host-agent'));
      await tester.ensureVisible(restart);
      await tester.tap(restart);
      await tester.pumpAndSettle();
      expect(find.text('重新启动 本机助手？'), findsOneWidget);
      expect(find.textContaining('Codex 引擎'), findsWidgets);
      expect(find.textContaining('任务'), findsWidgets);
      await tester.tap(find.byKey(const Key('confirm-operation')));
      await tester.pumpAndSettle();

      expect(requests.single.serviceId, ServiceId.hostAgent);
      expect(requests.single.action, OperationAction.restart);
      expect(requests.single.confirmation, 'host-agent');
    },
  );

  testWidgets(
    'Codex 引擎 exposes restart only and explains unsupported direct actions',
    (tester) async {
      final requests = <({OperationAction action, String? confirmation})>[];
      await _pumpServices(
        tester,
        services: <ServiceObservation>[
          testGatewayObservation(),
          testGatewayObservation(serviceId: ServiceId.hostAgent),
          _appServer(
            lifecycleState: LifecycleState.failed,
            healthState: HealthState.unhealthy,
            failureCategory: FailureCategory.appServerStartFailed,
            initializationState: AppServerInitializationState.failed,
          ),
        ],
        onOperation: (serviceId, action, {confirmation}) async {
          expect(serviceId, ServiceId.codexAppServer);
          requests.add((action: action, confirmation: confirmation));
        },
      );

      expect(
        find.byKey(const Key('operation-restart-codex-app-server')),
        findsOneWidget,
      );
      expect(
        find.byKey(const Key('operation-start-codex-app-server')),
        findsNothing,
      );
      expect(
        find.byKey(const Key('operation-stop-codex-app-server')),
        findsNothing,
      );
      expect(
        find.byKey(const Key('operation-force-stop-codex-app-server')),
        findsNothing,
      );
      expect(
        find.byKey(const Key('app-server-unsupported-help')),
        findsOneWidget,
      );
      expect(find.textContaining('直接启动、停止或强制停止不可用'), findsOneWidget);

      final restart = find.byKey(
        const Key('operation-restart-codex-app-server'),
      );
      await tester.ensureVisible(restart);
      await tester.tap(restart);
      await tester.pumpAndSettle();
      expect(find.text('重新启动 Codex 引擎？'), findsOneWidget);
      expect(find.textContaining('正在进行的 Codex 任务'), findsOneWidget);
      await tester.tap(find.byKey(const Key('confirm-operation')));
      await tester.pumpAndSettle();

      expect(requests.single.action, OperationAction.restart);
      expect(requests.single.confirmation, 'codex-app-server');
    },
  );

  testWidgets(
    'timed-out app-server restart is disabled with 本机助手 remediation',
    (tester) async {
      await _pumpServices(
        tester,
        services: <ServiceObservation>[
          testGatewayObservation(),
          testGatewayObservation(serviceId: ServiceId.hostAgent),
          _appServer(
            lifecycleState: LifecycleState.stopTimedOut,
            healthState: HealthState.unknown,
            initializationState: AppServerInitializationState.initialized,
          ),
        ],
        onOperation: (serviceId, action, {confirmation}) async {},
      );

      final restart = tester.widget<FButton>(
        find.byKey(const Key('operation-restart-codex-app-server')),
      );
      expect(restart.onPress, isNull);
      expect(find.textContaining('请重新启动或强制停止本机助手'), findsOneWidget);
    },
  );
}

ServiceObservation _appServer({
  LifecycleState lifecycleState = LifecycleState.running,
  HealthState healthState = HealthState.healthy,
  FailureCategory? failureCategory,
  AppServerInitializationState initializationState =
      AppServerInitializationState.initialized,
}) {
  return testGatewayObservation(
    serviceId: ServiceId.codexAppServer,
    parentServiceId: ServiceId.hostAgent,
    lifecycleState: lifecycleState,
    healthState: healthState,
    failureCategory: failureCategory,
    initializationState: initializationState,
  );
}

Future<void> _pumpServices(
  WidgetTester tester, {
  required List<ServiceObservation> services,
  required Future<void> Function(
    ServiceId serviceId,
    OperationAction action, {
    String? confirmation,
  })
  onOperation,
}) async {
  tester.view.physicalSize = const Size(1440, 1000);
  tester.view.devicePixelRatio = 1;
  addTearDown(tester.view.resetPhysicalSize);
  addTearDown(tester.view.resetDevicePixelRatio);
  await tester.pumpWidget(
    MaterialApp(
      theme: AppTheme.build(Brightness.light),
      builder: (context, child) => FTheme(
        data: AppTheme.buildForui(Brightness.light),
        child: child ?? const SizedBox.shrink(),
      ),
      home: Scaffold(
        body: SingleChildScrollView(
          child: ServiceOverview(
            snapshot: testSnapshot(services),
            onOperation: onOperation,
          ),
        ),
      ),
    ),
  );
  await tester.pumpAndSettle();
}
