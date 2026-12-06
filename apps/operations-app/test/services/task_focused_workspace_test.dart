import 'package:flutter_test/flutter_test.dart';
import 'package:forui/forui.dart';
import 'package:gpt_remote_operations/app.dart';
import 'package:gpt_remote_operations/features/services/service_summary_graph.dart';
import 'package:gpt_remote_operations/theme/app_theme.dart';
import 'package:gpt_remote_operations/session/host_agent_pairing_client.dart';
import 'package:gpt_remote_operations/session/supervisor_connector.dart';
import 'package:gpt_remote_operations/shell/window_controller.dart';
import 'package:material_ui/material_ui.dart';
import 'package:operations_protocol/operations_protocol.dart';

import '../support/service_fixtures.dart';

void main() {
  testWidgets(
    'left navigation and compact service cards replace the single page',
    (tester) async {
      final harness = await _pumpWorkspace(tester);
      addTearDown(harness.dispose);

      expect(find.byKey(const Key('workspace-nav-services')), findsOneWidget);
      expect(find.byKey(const Key('workspace-nav-logs')), findsOneWidget);
      expect(find.byKey(const Key('workspace-nav-settings')), findsOneWidget);
      expect(find.byKey(const Key('services-page')), findsOneWidget);

      for (final service in <String>[
        'gateway',
        'host-agent',
        'codex-app-server',
      ]) {
        expect(
          find.byKey(Key('service-summary-card-$service')),
          findsOneWidget,
        );
      }
      expect(find.text('网关'), findsOneWidget);
      expect(find.text('本机助手'), findsOneWidget);
      expect(find.text('Codex 引擎'), findsOneWidget);
      expect(find.byKey(const Key('service-icon-gateway')), findsOneWidget);
      expect(find.byKey(const Key('service-icon-host-agent')), findsOneWidget);
      expect(
        find.byKey(const Key('service-icon-codex-app-server')),
        findsOneWidget,
      );
      expect(
        find.byKey(const Key('service-dependency-arrow-gateway-host-agent')),
        findsOneWidget,
      );
      expect(
        find.byKey(
          const Key('service-dependency-arrow-host-agent-codex-app-server'),
        ),
        findsOneWidget,
      );
      expect(find.bySemanticsLabel('依赖关系：网关 → 本机助手'), findsOneWidget);
      expect(
        find.byKey(const Key('service-event-audit-gateway')),
        findsNothing,
      );
      expect(find.byKey(const Key('service-logs-gateway')), findsNothing);
      expect(find.byKey(const Key('settings-page')), findsNothing);
      expect(find.byKey(const Key('gateway-password-card')), findsOneWidget);
      expect(find.byKey(const Key('web-ui-entry-card')), findsOneWidget);
      expect(
        tester
            .widget<SelectableText>(
              find.byKey(const Key('web-ui-local-address')),
            )
            .data,
        'http://127.0.0.1:8787/',
      );
    },
  );

  testWidgets(
    'service page exposes configured WebUI addresses and opens them',
    (tester) async {
      final windowController = _RecordingWindowController();
      final configuration = ConfigurationClientDriver(
        gatewayConfiguration: testConfigurationState(
          active: testConfigurationRevision(
            gateway: testGatewayConfiguration(port: 9898),
          ),
        ),
        globalSettings: testGlobalSettingsState(
          settings: testGlobalSettings(lanAddress: '192.168.1.20'),
        ),
      );
      final harness = await _pumpWorkspace(
        tester,
        configuration: configuration,
        windowController: windowController,
      );
      addTearDown(harness.dispose);

      expect(
        tester
            .widget<SelectableText>(
              find.byKey(const Key('web-ui-local-address')),
            )
            .data,
        'http://127.0.0.1:9898/',
      );
      expect(
        tester
            .widget<SelectableText>(find.byKey(const Key('web-ui-lan-address')))
            .data,
        'http://192.168.1.20:9898/',
      );

      final openButton = find.byKey(const Key('open-web-ui'));
      await tester.ensureVisible(openButton);
      await tester.tap(openButton);
      await _pumpFrames(tester);

      expect(windowController.openedPorts, <int>[9898]);
    },
  );

  testWidgets('unpaired Host Agent offers one-click automatic connection', (
    tester,
  ) async {
    final pairing = _RecordingPairingClient();
    final harness = await _pumpWorkspace(
      tester,
      services: <ServiceObservation>[
        testGatewayObservation(),
        testGatewayObservation(
          serviceId: ServiceId.hostAgent,
          gatewayConnectivity: GatewayConnectivity.unknown,
        ),
        testGatewayObservation(
          serviceId: ServiceId.codexAppServer,
          parentServiceId: ServiceId.hostAgent,
          initializationState: AppServerInitializationState.initialized,
        ),
      ],
      hostAgentPairingClient: pairing,
    );
    addTearDown(harness.dispose);

    expect(find.byKey(const Key('host-agent-connection-fix')), findsOneWidget);
    expect(find.text('本机助手还没连接'), findsOneWidget);
    expect(find.text('待连接'), findsOneWidget);

    final connect = find.byKey(const Key('pair-host-agent'));
    await tester.ensureVisible(connect);
    await tester.tap(connect);
    await _pumpFrames(tester);

    expect(pairing.calls, <bool>[true]);
    expect(find.text('本机助手已连接，正在刷新状态…'), findsOneWidget);
  });
  testWidgets(
    'paired Host Agent reconnects without waiting for a pairing code',
    (tester) async {
      final pairing = _RecordingPairingClient(pendingEnrollment: false);
      final harness = await _pumpWorkspace(
        tester,
        services: <ServiceObservation>[
          testGatewayObservation(),
          testGatewayObservation(
            serviceId: ServiceId.hostAgent,
            gatewayConnectivity: GatewayConnectivity.disconnected,
          ),
          testGatewayObservation(
            serviceId: ServiceId.codexAppServer,
            parentServiceId: ServiceId.hostAgent,
            initializationState: AppServerInitializationState.initialized,
          ),
        ],
        hostAgentPairingClient: pairing,
      );
      addTearDown(harness.dispose);

      final connect = find.byKey(const Key('pair-host-agent'));
      await tester.ensureVisible(connect);
      await tester.tap(connect);
      await _pumpFrames(tester);

      expect(pairing.calls, isEmpty);
      expect(find.text('本机助手已重启，正在重新连接…'), findsOneWidget);
    },
  );
  testWidgets('service cards form a horizontal or vertical dependency chain', (
    tester,
  ) async {
    for (final testCase in <({Size size, bool horizontal})>[
      (size: const Size(1440, 900), horizontal: true),
      (size: const Size(1024, 720), horizontal: true),
      (size: const Size(800, 900), horizontal: false),
    ]) {
      final harness = await _pumpWorkspace(tester, size: testCase.size);
      final gateway = tester.getTopLeft(
        find.byKey(const Key('service-summary-card-gateway')),
      );
      final hostAgent = tester.getTopLeft(
        find.byKey(const Key('service-summary-card-host-agent')),
      );
      final appServer = tester.getTopLeft(
        find.byKey(const Key('service-summary-card-codex-app-server')),
      );

      if (testCase.horizontal) {
        expect(hostAgent.dy, closeTo(gateway.dy, 0.1));
        expect(hostAgent.dx, greaterThan(gateway.dx));
        expect(appServer.dy, closeTo(gateway.dy, 0.1));
        expect(appServer.dx, greaterThan(hostAgent.dx));
      } else {
        expect(hostAgent.dy, greaterThan(gateway.dy));
        expect(hostAgent.dx, closeTo(gateway.dx, 0.1));
        expect(appServer.dy, greaterThan(hostAgent.dy));
        expect(appServer.dx, closeTo(gateway.dx, 0.1));
      }
      expect(
        tester
            .getSize(find.byKey(const Key('service-summary-card-gateway')))
            .height,
        lessThan(230),
      );
      await harness.dispose();
    }
  });

  testWidgets('start and stop share one stateful power control', (
    tester,
  ) async {
    var harness = await _pumpWorkspace(
      tester,
      services: <ServiceObservation>[
        testGatewayObservation(
          lifecycleState: LifecycleState.stopped,
          healthState: HealthState.unknown,
          desiredState: DesiredState.stopped,
          instanceKind: null,
        ),
      ],
    );
    expect(find.byKey(const Key('operation-start-gateway')), findsOneWidget);
    expect(find.byKey(const Key('operation-stop-gateway')), findsNothing);
    expect(find.text('启动'), findsOneWidget);
    await harness.dispose();
    await tester.pumpWidget(const SizedBox.shrink());

    harness = await _pumpWorkspace(tester);
    expect(find.byKey(const Key('operation-start-gateway')), findsNothing);
    expect(find.byKey(const Key('operation-stop-gateway')), findsOneWidget);
    expect(
      find.descendant(
        of: find.byKey(const Key('service-summary-card-gateway')),
        matching: find.text('停止'),
      ),
      findsOneWidget,
    );
    await harness.dispose();
  });

  testWidgets('status points use red yellow green and gray precedence', (
    tester,
  ) async {
    var harness = await _pumpWorkspace(
      tester,
      services: <ServiceObservation>[
        testGatewayObservation(
          lifecycleState: LifecycleState.failed,
          healthState: HealthState.unhealthy,
          failureCategory: FailureCategory.gatewayUnreachable,
        ),
        testGatewayObservation(
          serviceId: ServiceId.hostAgent,
          gatewayConnectivity: GatewayConnectivity.unknown,
        ),
        testGatewayObservation(
          serviceId: ServiceId.codexAppServer,
          parentServiceId: ServiceId.hostAgent,
          lifecycleState: LifecycleState.stopped,
          healthState: HealthState.unknown,
          desiredState: DesiredState.stopped,
        ),
      ],
    );
    final gatewayPoint = find.byKey(const Key('service-status-point-gateway'));
    final statusColors = FTheme.of(tester.element(gatewayPoint)).statusColors;
    expect(_statusColor(tester, ServiceId.gateway), statusColors.stopped);
    expect(_statusColor(tester, ServiceId.hostAgent), statusColors.degraded);
    expect(
      _statusColor(tester, ServiceId.codexAppServer),
      statusColors.unknown,
    );
    await harness.dispose();
    await tester.pumpWidget(const SizedBox.shrink());

    harness = await _pumpWorkspace(tester);
    expect(_statusColor(tester, ServiceId.gateway), statusColors.running);
    await harness.dispose();
  });

  testWidgets(
    'unknown managed lifecycle and unmanaged instances use yellow status',
    (tester) async {
      final statusColors = AppTheme.buildForui(Brightness.light).statusColors;
      var harness = await _pumpWorkspace(
        tester,
        services: <ServiceObservation>[
          testGatewayObservation(lifecycleState: LifecycleState.unknown),
        ],
      );
      expect(_statusColor(tester, ServiceId.gateway), statusColors.degraded);
      await harness.dispose();
      await tester.pumpWidget(const SizedBox.shrink());

      harness = await _pumpWorkspace(
        tester,
        services: <ServiceObservation>[
          testGatewayObservation(instanceKind: InstanceKind.unmanaged),
        ],
      );
      expect(_statusColor(tester, ServiceId.gateway), statusColors.degraded);
      await harness.dispose();
    },
  );

  testWidgets('card body opens Logs and Audit for the selected service', (
    tester,
  ) async {
    final harness = await _pumpWorkspace(tester);
    addTearDown(harness.dispose);

    await tester.tap(find.byKey(const Key('service-summary-card-host-agent')));
    await _pumpFrames(tester);

    expect(find.byKey(const Key('logs-and-audit-page')), findsOneWidget);
    expect(
      find.byKey(const Key('service-runtime-details-host-agent')),
      findsOneWidget,
    );
    expect(
      tester.widget<FSelect<ServiceId>>(
        find.byKey(const Key('logs-service-selector')),
      ),
      isNotNull,
    );
    expect(
      find.descendant(
        of: find.byKey(const Key('logs-service-selector')),
        matching: find.text('本机助手'),
      ),
      findsOneWidget,
    );
    expect(find.text('事件'), findsOneWidget);
    expect(find.text('审计'), findsOneWidget);
    expect(find.text('日志摘录'), findsOneWidget);
  });

  testWidgets('card controls execute operations without navigating', (
    tester,
  ) async {
    final operations = OperationClientDriver(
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
    final harness = await _pumpWorkspace(
      tester,
      services: <ServiceObservation>[
        testGatewayObservation(
          lifecycleState: LifecycleState.stopped,
          healthState: HealthState.unknown,
          desiredState: DesiredState.stopped,
        ),
        testGatewayObservation(
          serviceId: ServiceId.hostAgent,
          gatewayConnectivity: GatewayConnectivity.connected,
        ),
        testGatewayObservation(
          serviceId: ServiceId.codexAppServer,
          parentServiceId: ServiceId.hostAgent,
          initializationState: AppServerInitializationState.initialized,
        ),
      ],
      operations: operations,
    );
    addTearDown(harness.dispose);

    await tester.tap(find.byKey(const Key('operation-start-gateway')));
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 350));

    expect(operations.submittedActions, <OperationAction>[
      OperationAction.start,
    ]);
    expect(find.byKey(const Key('services-page')), findsOneWidget);
    expect(find.byKey(const Key('logs-and-audit-page')), findsNothing);
  });

  testWidgets('settings page separates service, global, and network settings', (
    tester,
  ) async {
    final harness = await _pumpWorkspace(tester);
    addTearDown(harness.dispose);

    await tester.tap(find.byKey(const Key('workspace-nav-settings')));
    await _pumpFrames(tester);

    expect(find.byKey(const Key('settings-page')), findsOneWidget);
    expect(find.byKey(const Key('settings-tab-selector')), findsOneWidget);
    expect(find.text('网关'), findsWidgets);
    expect(find.text('本机助手'), findsWidgets);

    await tester.tap(find.text('全局设置'));
    await _pumpFrames(tester);
    expect(find.text('全局运行设置'), findsOneWidget);
    expect(find.text('保存全局设置'), findsOneWidget);
    expect(find.byKey(const Key('gateway-password-card')), findsNothing);

    await tester.tap(find.text('网络检查'));
    await _pumpFrames(tester);
    expect(find.text('Network Readiness（只读）'), findsOneWidget);
  });
  testWidgets('password save uses a closable non-modal toast', (tester) async {
    final configuration = ConfigurationClientDriver();
    final harness = await _pumpWorkspace(tester, configuration: configuration);
    addTearDown(harness.dispose);

    final save = find.byKey(const Key('save-gateway-password'));
    await tester.ensureVisible(save);
    await tester.tap(save);
    await _pumpFrames(tester);

    final toast = find.byKey(const Key('app-notification-toast'));
    expect(toast, findsOneWidget);
    expect(find.textContaining('网页登录密码已保存'), findsOneWidget);
    expect(find.byType(Dialog), findsNothing);

    final passwordField = find.byKey(const Key('gateway-new-password'));
    EditableText passwordEditor() => tester.widget<EditableText>(
      find.descendant(of: passwordField, matching: find.byType(EditableText)),
    );
    expect(passwordEditor().obscureText, isTrue);
    await tester.tap(
      find.byKey(const Key('toggle-gateway-password-visibility')),
    );
    await tester.pump();
    expect(passwordEditor().obscureText, isFalse);
    expect(toast, findsOneWidget);

    await tester.tap(find.byKey(const Key('dismiss-app-notification')));
    await _pumpFrames(tester);
    expect(toast, findsNothing);
  });

  testWidgets('password load failure offers retry and recovers', (
    tester,
  ) async {
    final configuration = ConfigurationClientDriver()..passwordReadFailures = 2;
    final harness = await _pumpWorkspace(tester, configuration: configuration);
    addTearDown(harness.dispose);

    expect(find.byKey(const Key('gateway-password-error')), findsOneWidget);
    expect(find.byKey(const Key('retry-gateway-password')), findsOneWidget);

    configuration.passwordReadFailures = 0;
    await tester.tap(find.byKey(const Key('retry-gateway-password')));
    await _pumpFrames(tester);

    expect(find.byKey(const Key('gateway-password-error')), findsNothing);
    expect(find.byKey(const Key('gateway-password-card')), findsOneWidget);
  });
}

Future<_WorkspaceHarness> _pumpWorkspace(
  WidgetTester tester, {
  List<ServiceObservation>? services,
  OperationClientDriver? operations,
  ConfigurationClientDriver? configuration,
  AppWindowController? windowController,
  HostAgentPairingClient? hostAgentPairingClient,
  Size size = const Size(1440, 900),
}) async {
  tester.view.physicalSize = size;
  tester.view.devicePixelRatio = 1;
  addTearDown(tester.view.resetPhysicalSize);
  addTearDown(tester.view.resetDevicePixelRatio);

  final resolvedServices =
      services ??
      <ServiceObservation>[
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
      ];
  final observation = ObservationStreamDriver(<EventEnvelope>[
    testEnvelope(
      eventType: EventType.snapshot,
      payload: testSnapshot(resolvedServices).toJson(),
    ),
  ]);
  final operationDriver =
      operations ??
      OperationClientDriver(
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
  final resolvedConfiguration = configuration ?? ConfigurationClientDriver();

  await tester.pumpWidget(
    OperationsApp(
      connector: _FixedConnector(testConnectedSession()),
      observationClientFactory: observation.factory,
      operationClientFactory: operationDriver.factory,
      configurationClientFactory: resolvedConfiguration.factory,
      windowController:
          windowController ?? const MethodChannelAppWindowController(),
      hostAgentPairingClient:
          hostAgentPairingClient ?? const LocalHostAgentPairingClient(),
      themeMode: ThemeMode.light,
    ),
  );
  await _pumpFrames(tester);
  return _WorkspaceHarness(observation);
}

Color _statusColor(WidgetTester tester, ServiceId serviceId) {
  final customPaint = tester.widget<CustomPaint>(
    find.descendant(
      of: find.byKey(Key('service-status-point-${serviceId.wireValue}')),
      matching: find.byType(CustomPaint),
    ),
  );
  return (customPaint.painter! as ServiceStatusPointPainter).color;
}

final class _WorkspaceHarness {
  const _WorkspaceHarness(this.observation);

  final ObservationStreamDriver observation;

  Future<void> dispose() => observation.dispose();
}

final class _FixedConnector implements SupervisorConnector {
  const _FixedConnector(this.result);

  final SupervisorConnectionResult result;

  @override
  Future<SupervisorConnectionResult> connect() async => result;
}

final class _RecordingPairingClient implements HostAgentPairingClient {
  _RecordingPairingClient({this.pendingEnrollment = true});

  final bool pendingEnrollment;
  final List<bool> calls = <bool>[];

  @override
  Future<bool> hasPendingEnrollment() async => pendingEnrollment;

  @override
  Future<void> pair({
    required int gatewayPort,
    required String password,
    bool waitForNewCode = false,
    Future<void> Function()? restartBeforeWaiting,
  }) async {
    calls.add(waitForNewCode);
    await restartBeforeWaiting?.call();
  }
}

final class _RecordingWindowController implements AppWindowController {
  final List<int> openedPorts = <int>[];

  @override
  Future<void> beginDrag() async {}

  @override
  Future<void> close() async {}

  @override
  Future<void> minimize() async {}

  @override
  Future<void> openWebUi({required int port}) async {
    openedPorts.add(port);
  }

  @override
  Future<void> toggleMaximize() async {}

  @override
  void setCloseRequestHandler(WindowCloseRequestHandler? handler) {}
}

Future<void> _pumpFrames(WidgetTester tester) async {
  await tester.pump();
  for (var i = 0; i < 12; i++) {
    await tester.pump(const Duration(milliseconds: 100));
  }
}
