import 'package:flutter_test/flutter_test.dart';
import 'package:forui/forui.dart';
import 'package:gpt_remote_operations/features/services/operations_overview.dart';
import 'package:gpt_remote_operations/theme/app_theme.dart';
import 'package:material_ui/material_ui.dart';
import 'package:operations_protocol/operations_protocol.dart';

import '../support/service_fixtures.dart';

void main() {
  testWidgets(
    'Stop and Restart confirmations identify Gateway and 本机助手 connectivity impact',
    (tester) async {
      final requests = <({OperationAction action, String? confirmation})>[];
      await _pumpGateway(
        tester,
        onOperation: (serviceId, action, {confirmation}) async {
          expect(serviceId, ServiceId.gateway);
          requests.add((action: action, confirmation: confirmation));
        },
      );

      await tester.tap(find.byKey(const Key('operation-stop-gateway')));
      await tester.pumpAndSettle();
      expect(find.text('停止 网关？'), findsOneWidget);
      final dialog = find.byType(FDialog);
      expect(
        find.descendant(of: dialog, matching: find.textContaining('本机助手')),
        findsOneWidget,
      );
      expect(
        find.descendant(of: dialog, matching: find.textContaining('网关连接')),
        findsOneWidget,
      );
      expect(
        find.descendant(of: dialog, matching: find.textContaining('任务')),
        findsOneWidget,
      );
      await tester.tap(find.byKey(const Key('confirm-operation')));
      await tester.pumpAndSettle();

      await tester.tap(find.byKey(const Key('operation-restart-gateway')));
      await tester.pumpAndSettle();
      expect(find.text('重新启动 网关？'), findsOneWidget);
      await tester.tap(find.byKey(const Key('confirm-operation')));
      await tester.pumpAndSettle();

      expect(requests, <({OperationAction action, String? confirmation})>[
        (action: OperationAction.stop, confirmation: 'gateway'),
        (action: OperationAction.restart, confirmation: 'gateway'),
      ]);
    },
  );

  testWidgets(
    'Force Stop requires the exact strong confirmation phrase and warns about dependency impact',
    (tester) async {
      final requests = <({OperationAction action, String? confirmation})>[];
      await _pumpGateway(
        tester,
        lifecycleState: LifecycleState.stopTimedOut,
        healthState: HealthState.unknown,
        desiredState: DesiredState.stopped,
        onOperation: (serviceId, action, {confirmation}) async {
          requests.add((action: action, confirmation: confirmation));
        },
      );

      await tester.tap(find.byKey(const Key('operation-force-stop-gateway')));
      await tester.pumpAndSettle();
      expect(find.text('强制停止 网关？'), findsOneWidget);
      final dialog = find.byType(FDialog);
      expect(
        find.descendant(of: dialog, matching: find.textContaining('本机助手')),
        findsOneWidget,
      );
      expect(
        find.descendant(of: dialog, matching: find.textContaining('优雅停止')),
        findsOneWidget,
      );
      final confirm = find.byKey(const Key('confirm-force-stop'));
      expect(tester.widget<FButton>(confirm).onPress, isNull);

      await tester.enterText(
        find.byKey(const Key('force-stop-confirmation')),
        'force-stop:gateway',
      );
      await tester.pump();
      expect(tester.widget<FButton>(confirm).onPress, isNotNull);
      await tester.tap(confirm);
      await tester.pumpAndSettle();

      expect(requests.single.action, OperationAction.forceStop);
      expect(requests.single.confirmation, 'force-stop:gateway');
    },
  );
}

Future<void> _pumpGateway(
  WidgetTester tester, {
  LifecycleState lifecycleState = LifecycleState.running,
  HealthState healthState = HealthState.healthy,
  DesiredState desiredState = DesiredState.running,
  required Future<void> Function(
    ServiceId serviceId,
    OperationAction action, {
    String? confirmation,
  })
  onOperation,
}) async {
  tester.view.physicalSize = const Size(1280, 800);
  tester.view.devicePixelRatio = 1;
  addTearDown(tester.view.resetPhysicalSize);
  addTearDown(tester.view.resetDevicePixelRatio);
  final gateway = testGatewayObservation(
    lifecycleState: lifecycleState,
    healthState: healthState,
    desiredState: desiredState,
    instanceKind: lifecycleState == LifecycleState.stopped
        ? null
        : InstanceKind.managed,
  );
  await tester.pumpWidget(
    MaterialApp(
      theme: AppTheme.build(Brightness.light),
      builder: (context, child) => FTheme(
        data: AppTheme.buildForui(Brightness.light),
        child: child ?? const SizedBox.shrink(),
      ),
      home: Scaffold(
        body: ServiceOverview(
          snapshot: testSnapshot(<ServiceObservation>[gateway]),
          onOperation: onOperation,
        ),
      ),
    ),
  );
  await tester.pumpAndSettle();
}
