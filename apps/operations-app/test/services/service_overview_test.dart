import 'package:flutter_test/flutter_test.dart';
import 'package:forui/forui.dart';
import 'package:gpt_remote_operations/features/services/operations_overview.dart';
import 'package:gpt_remote_operations/theme/app_theme.dart';
import 'package:material_ui/material_ui.dart';
import 'package:operations_protocol/operations_protocol.dart';

import '../support/service_fixtures.dart';

void main() {
  final statusColors = AppTheme.buildForui(Brightness.light).statusColors;
  testWidgets(
    'stopped, unhealthy, and unknown Gateway states have distinct accessible indicators',
    (tester) async {
      final stopped = testGatewayObservation(
        lifecycleState: LifecycleState.stopped,
        healthState: HealthState.unknown,
        desiredState: DesiredState.stopped,
        instanceKind: null,
      );
      await _pumpOverview(tester, stopped);
      expect(find.text('stopped'), findsNWidgets(2));
      expect(find.text('已停止'), findsOneWidget);
      expect(
        find.bySemanticsLabel('网关，生命周期状态：stopped，健康状态：unknown，期望状态：stopped'),
        findsOneWidget,
      );
      final stoppedIcon = tester.widget<Icon>(
        find.byKey(const Key('health-indicator-gateway')),
      );
      expect(stoppedIcon.icon, FLucideIcons.circleStop);
      expect(stoppedIcon.color, statusColors.unknown);

      final unhealthy = testGatewayObservation(
        healthState: HealthState.unhealthy,
        failureCategory: FailureCategory.gatewayInvalidResponse,
      );
      await _pumpOverview(tester, unhealthy);
      expect(find.text('unhealthy'), findsOneWidget);
      expect(find.text('不健康'), findsOneWidget);
      expect(find.textContaining('gateway_invalid_response'), findsOneWidget);
      expect(
        find.bySemanticsLabel(
          '网关，生命周期状态：running，健康状态：unhealthy，期望状态：running，失败分类：gateway_invalid_response，实例：managed',
        ),
        findsOneWidget,
      );
      final unhealthyIcon = tester.widget<Icon>(
        find.byKey(const Key('health-indicator-gateway')),
      );
      expect(unhealthyIcon.icon, FLucideIcons.circleAlert);
      expect(unhealthyIcon.color, statusColors.stopped);

      final unknown = testGatewayObservation(healthState: HealthState.unknown);
      await _pumpOverview(tester, unknown);
      expect(find.text('unknown'), findsOneWidget);
      expect(find.text('状态未知'), findsOneWidget);
      final unknownIcon = tester.widget<Icon>(
        find.byKey(const Key('health-indicator-gateway')),
      );
      expect(unknownIcon.icon, FLucideIcons.circleQuestionMark);
      expect(unknownIcon.color, statusColors.degraded);

      expect(stoppedIcon.color, isNot(unhealthyIcon.color));
      expect(unhealthyIcon.color, isNot(unknownIcon.color));
      expect(stoppedIcon.icon, isNot(unknownIcon.icon));
    },
  );

  testWidgets(
    'Service Tree separates Host Agent health, Gateway connectivity, and app-server initialization',
    (tester) async {
      final services = <ServiceObservation>[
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
      ];
      await tester.pumpWidget(
        MaterialApp(
          theme: AppTheme.build(Brightness.light),
          builder: (context, child) => FTheme(
            data: AppTheme.buildForui(Brightness.light),
            child: child ?? const SizedBox.shrink(),
          ),
          home: Scaffold(
            body: ServiceOverview(snapshot: testSnapshot(services)),
          ),
        ),
      );
      await tester.pumpAndSettle();

      expect(find.text('有服务需处理'), findsOneWidget);
      expect(find.text('网关连接'), findsOneWidget);
      expect(find.text('disconnected'), findsOneWidget);
      expect(find.text('初始化状态'), findsOneWidget);
      expect(find.text('failed'), findsNWidgets(2));
      expect(find.textContaining('app_server_start_failed'), findsOneWidget);
      expect(
        find.bySemanticsLabel(
          '本机助手，生命周期状态：running，健康状态：healthy，期望状态：running，网关连接：disconnected，实例：managed',
        ),
        findsOneWidget,
      );
      expect(
        find.bySemanticsLabel(
          'Codex 引擎，生命周期状态：failed，健康状态：unhealthy，期望状态：running，初始化状态：failed，失败分类：app_server_start_failed，实例：managed',
        ),
        findsOneWidget,
      );
    },
  );

  testWidgets(
    'Service Tree shell supports two roots and nested app-server children',
    (tester) async {
      final services = <ServiceObservation>[
        testGatewayObservation(),
        testGatewayObservation(
          serviceId: ServiceId.hostAgent,
          lifecycleState: LifecycleState.running,
          healthState: HealthState.unhealthy,
          failureCategory: FailureCategory.hostAgentUnreachable,
        ),
        testGatewayObservation(
          serviceId: ServiceId.codexAppServer,
          parentServiceId: ServiceId.hostAgent,
          lifecycleState: LifecycleState.running,
          healthState: HealthState.unknown,
          instanceKind: InstanceKind.unmanaged,
        ),
      ];
      await tester.pumpWidget(
        MaterialApp(
          theme: AppTheme.build(Brightness.light),
          builder: (context, child) => FTheme(
            data: AppTheme.buildForui(Brightness.light),
            child: child ?? const SizedBox.shrink(),
          ),
          home: Scaffold(
            body: ServiceOverview(snapshot: testSnapshot(services)),
          ),
        ),
      );
      await tester.pumpAndSettle();

      expect(find.text('网关'), findsOneWidget);
      expect(find.text('本机助手'), findsOneWidget);
      expect(find.text('Codex 引擎'), findsOneWidget);
      expect(find.byIcon(FLucideIcons.cornerDownRight), findsOneWidget);
      expect(find.text('unmanaged'), findsOneWidget);
      expect(find.text('外部实例'), findsOneWidget);
    },
  );

  testWidgets(
    'unmanaged root service explains the Owner-controlled recovery path',
    (tester) async {
      await _pumpOverview(
        tester,
        testGatewayObservation(instanceKind: InstanceKind.unmanaged),
      );

      expect(
        find.byKey(const Key('unmanaged-guidance-gateway')),
        findsOneWidget,
      );
      expect(find.textContaining('请手动停止该外部实例'), findsOneWidget);
      expect(
        find.textContaining('Supervisor 不会按 PID 强制结束、收养或控制外部进程'),
        findsOneWidget,
      );
    },
  );

  testWidgets(
    'service detail exposes Overview, Events, Logs, Configuration, and version information',
    (tester) async {
      await tester.pumpWidget(
        MaterialApp(
          theme: AppTheme.build(Brightness.light),
          builder: (context, child) => FTheme(
            data: AppTheme.buildForui(Brightness.light),
            child: child ?? const SizedBox.shrink(),
          ),
          home: Scaffold(
            body: ServiceOverview(
              snapshot: testSnapshot(<ServiceObservation>[
                testGatewayObservation(),
              ]),
              handshake: testConnectedSession().handshake,
              loadEvents:
                  ({
                    required serviceId,
                    required after,
                    required limit,
                    severity,
                    failureCategory,
                    kind,
                    operationId,
                  }) async => const ServiceEventPage(
                    items: <ServiceEvent>[],
                    nextCursor: null,
                    asOfSequence: 0,
                    replayFloorSequence: 0,
                    replayGap: false,
                  ),
              loadAudit:
                  ({
                    required serviceId,
                    required after,
                    required limit,
                    severity,
                    outcome,
                    action,
                    operationId,
                  }) async => const AuditEntryPage(
                    items: <AuditEntry>[],
                    nextCursor: null,
                    asOfSequence: 0,
                    replayFloorSequence: 0,
                    replayGap: false,
                  ),
              loadLogs:
                  ({
                    required serviceId,
                    required after,
                    required limit,
                    required maxBytes,
                  }) async => const LogPage(
                    items: <LogExcerpt>[],
                    highWaterSequence: 0,
                    oldestRetainedSequence: null,
                    prunedThroughSequence: 0,
                    gap: false,
                    hasMore: false,
                    retentionDays: 7,
                    retentionBytes: 2097152,
                  ),
              logEvents: const Stream<LogExcerpt>.empty(),
              gatewayConfigurationWorkspace: const Text('网关专属配置'),
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();

      for (final tab in <String>[
        'overview',
        'events',
        'logs',
        'configuration',
      ]) {
        expect(find.byKey(Key('service-tab-$tab-gateway')), findsOneWidget);
      }
      expect(find.text('Supervisor 版本：0.1.0'), findsOneWidget);
      expect(find.text('Operations Protocol：1.0.0 (major 1)'), findsOneWidget);

      await tester.tap(find.byKey(const Key('service-tab-events-gateway')));
      await tester.pumpAndSettle();
      expect(
        find.byKey(const Key('service-event-audit-gateway')),
        findsOneWidget,
      );

      await tester.tap(find.byKey(const Key('service-tab-logs-gateway')));
      await tester.pumpAndSettle();
      expect(find.byKey(const Key('service-logs-gateway')), findsOneWidget);

      await tester.tap(
        find.byKey(const Key('service-tab-configuration-gateway')),
      );
      await tester.pumpAndSettle();
      expect(find.text('网关专属配置'), findsOneWidget);

      await tester.tap(find.byKey(const Key('service-tab-overview-gateway')));
      await tester.pumpAndSettle();
      expect(find.byKey(const Key('service-about-gateway')), findsOneWidget);
    },
  );
}

Future<void> _pumpOverview(
  WidgetTester tester,
  ServiceObservation observation,
) async {
  tester.view.physicalSize = const Size(1024, 720);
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
        body: ServiceOverview(
          snapshot: testSnapshot(<ServiceObservation>[observation]),
        ),
      ),
    ),
  );
  await tester.pumpAndSettle();
}
