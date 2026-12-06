import 'package:flutter_test/flutter_test.dart';
import 'package:gpt_remote_operations/app.dart';
import 'package:gpt_remote_operations/session/supervisor_connector.dart';
import 'package:gpt_remote_operations/session/supervisor_process_launcher.dart';
import 'package:gpt_remote_operations/shell/window_controller.dart';
import 'package:material_ui/material_ui.dart';
import 'package:operations_protocol/operations_protocol.dart';

import '../support/service_fixtures.dart';

void main() {
  testWidgets(
    'onCloseRequested shows closing overlay, blocks duplicates, and shuts down supervisor',
    (tester) async {
      final windowController = _FakeWindowController();
      final processLauncher = _RecordingProcessLauncher();

      await tester.pumpWidget(
        OperationsApp(
          connector: _IdleConnector(),
          windowController: windowController,
          supervisorProcessLauncher: processLauncher,
        ),
      );
      await tester.pump();

      expect(find.byKey(const Key('closing-services-overlay')), findsNothing);
      expect(windowController.closeRequestHandler, isNotNull);

      final firstResult = await windowController.closeRequestHandler!();
      await tester.pump();

      expect(firstResult, isTrue);
      expect(find.byKey(const Key('closing-services-overlay')), findsOneWidget);
      expect(find.text('正在关闭服务...'), findsOneWidget);
      expect(processLauncher.shutdownCalls, 1);

      // Duplicate close request and close button tap must not re-trigger shutdown.
      final secondResult = await windowController.closeRequestHandler!();
      expect(secondResult, isTrue);
      await tester.tap(find.byKey(const Key('title-bar-close')));
      await tester.pump(const Duration(seconds: 1));

      expect(processLauncher.shutdownCalls, 1);
      expect(windowController.closeCalls, 0);
    },
  );

  testWidgets(
    'active Turn intercepts close with confirmation dialog; cancel keeps running and confirm shuts down',
    (tester) async {
      final windowController = _FakeWindowController();
      final processLauncher = _RecordingProcessLauncher();
      final snapshot = testSnapshot([
        testGatewayObservation(),
        testGatewayObservation(
          serviceId: ServiceId.hostAgent,
          gatewayConnectivity: GatewayConnectivity.connected,
        ),
        testGatewayObservation(
          serviceId: ServiceId.codexAppServer,
          parentServiceId: ServiceId.hostAgent,
          initializationState: AppServerInitializationState.initialized,
          activeTurnCount: 1,
        ),
      ]);
      final observationDriver = ObservationStreamDriver([
        testEnvelope(eventType: EventType.snapshot, payload: snapshot.toJson()),
      ]);
      final operationDriver = OperationClientDriver(
        onSubmit: ({
          required ServiceId serviceId,
          required OperationAction action,
          required String clientOperationId,
          String? confirmation,
        }) async => throw UnimplementedError(),
      );

      await tester.pumpWidget(
        OperationsApp(
          connector: _ConnectedConnector(),
          observationClientFactory: observationDriver.factory,
          operationClientFactory: operationDriver.factory,
          windowController: windowController,
          supervisorProcessLauncher: processLauncher,
        ),
      );
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 100));

      // First close attempt: cancel keeps Operations App and services running.
      final cancelFuture = windowController.closeRequestHandler!();
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 300));

      expect(find.byKey(const Key('active-turn-close-dialog')), findsOneWidget);
      expect(find.byKey(const Key('closing-services-overlay')), findsNothing);
      expect(processLauncher.shutdownCalls, 0);

      await tester.tap(find.byKey(const Key('cancel-active-turn-close')));
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 300));

      expect(await cancelFuture, isFalse);
      expect(find.byKey(const Key('active-turn-close-dialog')), findsNothing);
      expect(find.byKey(const Key('closing-services-overlay')), findsNothing);
      expect(processLauncher.shutdownCalls, 0);

      // Second close attempt: confirm proceeds to graceful shutdown.
      final confirmFuture = windowController.closeRequestHandler!();
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 300));

      expect(find.byKey(const Key('active-turn-close-dialog')), findsOneWidget);
      await tester.tap(find.byKey(const Key('confirm-active-turn-close')));
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 300));

      expect(await confirmFuture, isTrue);
      expect(find.byKey(const Key('closing-services-overlay')), findsOneWidget);
      expect(find.text('正在关闭服务...'), findsOneWidget);
      expect(processLauncher.shutdownCalls, 1);

      await observationDriver.dispose();
    },
  );

  testWidgets(
    'idle services with zero active turns close directly without confirmation dialog',
    (tester) async {
      final windowController = _FakeWindowController();
      final processLauncher = _RecordingProcessLauncher();
      final snapshot = testSnapshot([
        testGatewayObservation(),
        testGatewayObservation(
          serviceId: ServiceId.hostAgent,
          gatewayConnectivity: GatewayConnectivity.connected,
        ),
        testGatewayObservation(
          serviceId: ServiceId.codexAppServer,
          parentServiceId: ServiceId.hostAgent,
          initializationState: AppServerInitializationState.initialized,
          activeTurnCount: 0,
        ),
      ]);
      final observationDriver = ObservationStreamDriver([
        testEnvelope(eventType: EventType.snapshot, payload: snapshot.toJson()),
      ]);
      final operationDriver = OperationClientDriver(
        onSubmit: ({
          required ServiceId serviceId,
          required OperationAction action,
          required String clientOperationId,
          String? confirmation,
        }) async => throw UnimplementedError(),
      );

      await tester.pumpWidget(
        OperationsApp(
          connector: _ConnectedConnector(),
          observationClientFactory: observationDriver.factory,
          operationClientFactory: operationDriver.factory,
          windowController: windowController,
          supervisorProcessLauncher: processLauncher,
        ),
      );
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 100));

      final result = await windowController.closeRequestHandler!();
      await tester.pump();

      expect(result, isTrue);
      expect(find.byKey(const Key('active-turn-close-dialog')), findsNothing);
      expect(find.byKey(const Key('closing-services-overlay')), findsOneWidget);
      expect(processLauncher.shutdownCalls, 1);

      await observationDriver.dispose();
    },
  );
}

final class _ConnectedConnector implements SupervisorConnector {
  @override
  Future<SupervisorConnectionResult> connect() async {
    return testConnectedSession();
  }
}

final class _IdleConnector implements SupervisorConnector {
  @override
  Future<SupervisorConnectionResult> connect() async {
    return const DisconnectedSupervisorSession(
      failure: ConnectionFailure(
        kind: ConnectionFailureKind.unavailable,
        descriptorPath: 'test-supervisor-session.json',
      ),
    );
  }
}

final class _FakeWindowController implements AppWindowController {
  WindowCloseRequestHandler? closeRequestHandler;
  int closeCalls = 0;

  @override
  Future<void> beginDrag() async {}

  @override
  Future<void> close() async {
    closeCalls += 1;
  }

  @override
  Future<void> minimize() async {}

  @override
  Future<void> openWebUi({required int port}) async {}

  @override
  Future<void> toggleMaximize() async {}

  @override
  void setCloseRequestHandler(WindowCloseRequestHandler? handler) {
    closeRequestHandler = handler;
  }
}

final class _RecordingProcessLauncher implements SupervisorProcessLauncher {
  int shutdownCalls = 0;

  @override
  Future<void> ensureStarted() async {}

  @override
  Future<void> restartSupervisor() async {}

  @override
  Future<void> shutdownSupervisorAndExit() async {
    shutdownCalls += 1;
  }
}
