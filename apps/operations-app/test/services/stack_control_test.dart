import 'package:flutter_test/flutter_test.dart';
import 'package:forui/forui.dart';
import 'package:gpt_remote_operations/app.dart';
import 'package:gpt_remote_operations/features/services/operations_overview.dart';
import 'package:gpt_remote_operations/session/supervisor_connector.dart';
import 'package:gpt_remote_operations/theme/app_theme.dart';
import 'package:material_ui/material_ui.dart';
import 'package:operations_protocol/operations_protocol.dart';

import '../support/service_fixtures.dart';

void main() {
  testWidgets(
    'Start all and Stop all confirmations list dependency order, descendants, and Turn risk',
    (tester) async {
      final actions = <OperationAction>[];
      final snapshot = _healthySnapshot();
      tester.view.physicalSize = const Size(1280, 900);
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
              snapshot: snapshot,
              onStackOperation: (action) async {
                actions.add(action);
              },
            ),
          ),
        ),
      );
      await _pumpFrames(tester);

      await tester.tap(find.byKey(const Key('stack-stop-all')));
      await _pumpFrames(tester);
      expect(find.text('全部停止服务栈？'), findsOneWidget);
      expect(find.textContaining('本机助手 → Codex 引擎 → 网关'), findsOneWidget);
      expect(find.textContaining('网关、本机助手、Codex 引擎'), findsOneWidget);
      expect(
        find.byKey(const Key('stack-confirmation-turn-risk')),
        findsOneWidget,
      );
      await tester.tap(find.byKey(const Key('confirm-stack-stop-all')));
      await _pumpFrames(tester);

      await tester.tap(find.byKey(const Key('stack-start-all')));
      await _pumpFrames(tester);
      expect(find.text('全部启动服务栈？'), findsOneWidget);
      expect(find.textContaining('网关 → 本机助手 → Codex 引擎'), findsOneWidget);
      await tester.tap(find.byKey(const Key('confirm-stack-start-all')));
      await _pumpFrames(tester);

      expect(actions, <OperationAction>[
        OperationAction.stopAll,
        OperationAction.startAll,
      ]);
    },
  );

  testWidgets(
    'waiting Stop all choice remains visible and Force stop requires the strong phrase',
    (tester) async {
      final waiting = _waitingStopAllOperation();
      final operationClient = OperationClientDriver(
        onSubmit: ({
          required serviceId,
          required action,
          required clientOperationId,
          confirmation,
        }) async => testOperation(),
        onSubmitStack: ({
          required action,
          required clientOperationId,
          confirmation,
        }) async => waiting,
        onChoose:
            ({
              required operationId,
              required choice,
              required confirmation,
            }) async {
              expect(operationId, waiting.id);
              expect(choice, StackChoice.forceStop);
              expect(confirmation, 'force-stop:host-agent');
              return waiting;
            },
      );
      await _pumpApp(tester, operationClient);

      await tester.tap(find.byKey(const Key('stack-stop-all')));
      await _pumpFrames(tester);
      await tester.tap(find.byKey(const Key('confirm-stack-stop-all')));
      await _pumpFrames(tester);

      expect(find.byKey(const Key('stack-step-list')), findsOneWidget);
      expect(find.byKey(const Key('stack-turn-risk')), findsOneWidget);
      expect(find.byKey(const Key('stack-choice-panel')), findsOneWidget);
      expect(find.byKey(const Key('stack-choice-force-stop')), findsOneWidget);
      expect(find.byKey(const Key('stack-choice-continue')), findsOneWidget);
      expect(find.textContaining('本机助手未在 15 秒内停止'), findsOneWidget);

      await tester.tap(find.byKey(const Key('stack-choice-force-stop')));
      await _pumpFrames(tester);
      final confirm = find.byKey(const Key('confirm-stack-force-stop'));
      expect(tester.widget<FButton>(confirm).onPress, isNull);
      await tester.enterText(
        find.byKey(const Key('stack-force-confirmation')),
        'force-stop:host-agent',
      );
      await tester.pump();
      expect(tester.widget<FButton>(confirm).onPress, isNotNull);
      await tester.tap(confirm);
      await _pumpFrames(tester);

      expect(operationClient.chosenStackChoices, <StackChoice>[
        StackChoice.forceStop,
      ]);
    },
  );

  testWidgets(
    'reconnect hydrates a waiting Stack Operation from currentOperationId',
    (tester) async {
      final waiting = _waitingStopAllOperation();
      var lookups = 0;
      final operationClient = OperationClientDriver(
        onSubmit: ({
          required serviceId,
          required action,
          required clientOperationId,
          confirmation,
        }) async => testOperation(),
        onGetOperation: (operationId) async {
          expect(operationId, waiting.id);
          lookups += 1;
          return waiting;
        },
      );
      final snapshot = testSnapshot(<ServiceObservation>[
        testGatewayObservation(currentOperationId: waiting.id),
        testGatewayObservation(
          serviceId: ServiceId.hostAgent,
          gatewayConnectivity: GatewayConnectivity.connected,
          currentOperationId: waiting.id,
        ),
        testGatewayObservation(
          serviceId: ServiceId.codexAppServer,
          parentServiceId: ServiceId.hostAgent,
          initializationState: AppServerInitializationState.initialized,
          currentOperationId: waiting.id,
        ),
      ]);
      final observationDriver = ObservationStreamDriver(<EventEnvelope>[
        testEnvelope(eventType: EventType.snapshot, payload: snapshot.toJson()),
      ]);
      addTearDown(observationDriver.dispose);
      tester.view.physicalSize = const Size(1440, 1000);
      tester.view.devicePixelRatio = 1;
      addTearDown(tester.view.resetPhysicalSize);
      addTearDown(tester.view.resetDevicePixelRatio);
      final configurationDriver = ConfigurationClientDriver();
      await tester.pumpWidget(
        OperationsApp(
          connector: _FixedConnector(testConnectedSession()),
          observationClientFactory: observationDriver.factory,
          operationClientFactory: operationClient.factory,
          configurationClientFactory: configurationDriver.factory,
        ),
      );
      await _pumpFrames(tester);

      expect(lookups, 1);
      expect(find.byKey(const Key('stack-choice-panel')), findsOneWidget);
      expect(find.byKey(const Key('stack-choice-continue')), findsOneWidget);
    },
  );

  testWidgets(
    'a running Stack Operation exposes the same best-effort cancellation control',
    (tester) async {
      final running = testStackOperation(
        status: OperationStatus.running,
        progress: 0.1,
        message: 'Stopping Host Agent.',
        currentStepId: 'host-agent-stop',
        steps: <StackStep>[
          testStackStep(
            stepId: 'host-agent-stop',
            serviceId: ServiceId.hostAgent,
            status: StackStepStatus.running,
          ),
          testStackStep(
            stepId: 'codex-app-server-stop',
            serviceId: ServiceId.codexAppServer,
          ),
          testStackStep(stepId: 'gateway-stop', serviceId: ServiceId.gateway),
        ],
      );
      final cancelled = <String>[];
      final operationClient = OperationClientDriver(
        onSubmit: ({
          required serviceId,
          required action,
          required clientOperationId,
          confirmation,
        }) async => testOperation(),
        onSubmitStack: ({
          required action,
          required clientOperationId,
          confirmation,
        }) async => running,
        onCancel: (operationId) async {
          cancelled.add(operationId);
          return testStackOperation(
            id: operationId,
            status: OperationStatus.cancelled,
            progress: 1,
            message: 'Cancelled before process mutation.',
          );
        },
      );
      await _pumpApp(tester, operationClient);

      await tester.tap(find.byKey(const Key('stack-stop-all')));
      await _pumpFrames(tester);
      await tester.tap(find.byKey(const Key('confirm-stack-stop-all')));
      await _pumpFrames(tester);

      final cancel = find.byKey(const Key('cancel-operation'));
      expect(cancel, findsOneWidget);
      expect(
        find.byKey(const Key('operation-cancel-guidance')),
        findsOneWidget,
      );
      await tester.tap(cancel);
      await _pumpFrames(tester);

      expect(cancelled, <String>[running.id]);
      expect(find.textContaining('全部停止已取消'), findsOneWidget);
    },
  );
}

ServiceOperation _waitingStopAllOperation() {
  return testStackOperation(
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
}

ServiceTreeSnapshot _healthySnapshot() {
  return testSnapshot(<ServiceObservation>[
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
}

Future<void> _pumpApp(
  WidgetTester tester,
  OperationClientDriver operationClient,
) async {
  tester.view.physicalSize = const Size(1440, 1000);
  tester.view.devicePixelRatio = 1;
  addTearDown(tester.view.resetPhysicalSize);
  addTearDown(tester.view.resetDevicePixelRatio);
  final observationDriver = ObservationStreamDriver(<EventEnvelope>[
    testEnvelope(
      eventType: EventType.snapshot,
      payload: _healthySnapshot().toJson(),
    ),
  ]);
  addTearDown(observationDriver.dispose);
  final configurationDriver = ConfigurationClientDriver();
  await tester.pumpWidget(
    OperationsApp(
      connector: _FixedConnector(testConnectedSession()),
      observationClientFactory: observationDriver.factory,
      operationClientFactory: operationClient.factory,
      configurationClientFactory: configurationDriver.factory,
    ),
  );
  await _pumpFrames(tester);
}

final class _FixedConnector implements SupervisorConnector {
  const _FixedConnector(this.result);

  final SupervisorConnectionResult result;

  @override
  Future<SupervisorConnectionResult> connect() async => result;
}

Future<void> _pumpFrames(WidgetTester tester) async {
  await tester.pump();
  for (var i = 0; i < 12; i++) {
    await tester.pump(const Duration(milliseconds: 100));
  }
}
