import 'package:flutter_test/flutter_test.dart';
import 'package:gpt_remote_operations/app.dart';
import 'package:gpt_remote_operations/session/recovery_launcher.dart';
import 'package:gpt_remote_operations/session/recovery_status_store.dart';
import 'package:gpt_remote_operations/session/supervisor_log_opener.dart';
import 'package:gpt_remote_operations/session/supervisor_connector.dart';
import 'package:material_ui/material_ui.dart';
import 'package:operations_protocol/operations_protocol.dart';

import 'support/service_fixtures.dart';

void main() {
  testWidgets(
    'shows disconnected remediation and enters live overview after Retry',
    (tester) async {
      final connector = _SequenceConnector();
      final snapshot = testSnapshot([testGatewayObservation()]);
      final driver = ObservationStreamDriver([
        testEnvelope(eventType: EventType.snapshot, payload: snapshot.toJson()),
      ]);
      addTearDown(driver.dispose);
      final configurations = ConfigurationClientDriver();

      await tester.pumpWidget(
        OperationsApp(
          connector: connector,
          observationClientFactory: driver.factory,
          configurationClientFactory: configurations.factory,
        ),
      );
      await tester.pumpAndSettle();

      expect(find.text('未连接'), findsOneWidget);
      expect(find.text('无法连接本机 Service Supervisor。'), findsOneWidget);
      expect(find.textContaining('supervisor-session.json'), findsOneWidget);
      expect(find.bySemanticsLabel('连接状态：未连接'), findsOneWidget);

      await tester.tap(find.byKey(const Key('retry-connection')));
      await tester.pumpAndSettle();

      expect(connector.calls, 2);
      expect(find.text('服务树'), findsOneWidget);
      expect(find.text('Gateway'), findsOneWidget);
      expect(find.text('healthy'), findsOneWidget);
      expect(find.text('running'), findsNWidgets(2));
      expect(find.text('managed'), findsOneWidget);
      expect(
        find.bySemanticsLabel(
          'Gateway，生命周期状态：running，健康状态：healthy，期望状态：running，实例：managed',
        ),
        findsOneWidget,
      );
    },
  );

  testWidgets(
    'starts the Supervisor from a missing descriptor and reconnects',
    (tester) async {
      final connector = _RecoveryConnector();
      final launcher = _RecordingRecoveryLauncher();
      final driver = ObservationStreamDriver([
        testEnvelope(
          eventType: EventType.snapshot,
          payload: testSnapshot([testGatewayObservation()]).toJson(),
        ),
      ]);
      addTearDown(driver.dispose);

      await tester.pumpWidget(
        OperationsApp(
          connector: connector,
          observationClientFactory: driver.factory,
          recoveryLauncher: launcher,
        ),
      );
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const Key('start-supervisor')));
      await _pumpRecovery(tester);

      expect(launcher.actions, [SupervisorRecoveryAction.start]);
      expect(find.text('服务树'), findsOneWidget);
    },
  );

  testWidgets('restart Supervisor requires confirmation', (tester) async {
    final launcher = _RecordingRecoveryLauncher();
    final connector = _RecoveryConnector(
      initial: const DisconnectedSupervisorSession(
        failure: ConnectionFailure(
          kind: ConnectionFailureKind.staleSession,
          descriptorPath: testDescriptorPath,
        ),
      ),
    );
    final driver = ObservationStreamDriver([
      testEnvelope(
        eventType: EventType.snapshot,
        payload: testSnapshot([testGatewayObservation()]).toJson(),
      ),
    ]);
    addTearDown(driver.dispose);

    await tester.pumpWidget(
      OperationsApp(
        connector: connector,
        observationClientFactory: driver.factory,
        recoveryLauncher: launcher,
      ),
    );
    await tester.pumpAndSettle();

    await tester.tap(find.byKey(const Key('restart-supervisor')));
    await tester.pumpAndSettle();
    expect(find.text('重启 Service Supervisor？'), findsOneWidget);
    await tester.tap(find.text('取消'));
    await tester.pumpAndSettle();
    expect(launcher.actions, isEmpty);

    await tester.tap(find.byKey(const Key('restart-supervisor')));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('confirm-restart-supervisor')));
    await _pumpRecovery(tester);

    expect(launcher.actions, [SupervisorRecoveryAction.restart]);
    expect(find.text('服务树'), findsOneWidget);
  });

  testWidgets('surfaces a missing fixed recovery handler', (tester) async {
    final launcher = _FailingRecoveryLauncher();
    await tester.pumpWidget(
      OperationsApp(
        connector: _RecoveryConnector(connectOnLaunch: false),
        recoveryLauncher: launcher,
      ),
    );
    await tester.pumpAndSettle();

    await tester.tap(find.byKey(const Key('start-supervisor')));
    await tester.pumpAndSettle();

    expect(find.textContaining('恢复入口不可用'), findsOneWidget);
    expect(find.byKey(const Key('retry-connection')), findsOneWidget);
  });

  testWidgets('surfaces a failed recovery task from the status file', (
    tester,
  ) async {
    await tester.pumpWidget(
      OperationsApp(
        connector: _RecoveryConnector(connectOnLaunch: false),
        recoveryLauncher: _RecordingRecoveryLauncher(),
        recoveryStatusReader: _FailedStatusReader(),
      ),
    );
    await tester.pumpAndSettle();

    await tester.tap(find.byKey(const Key('start-supervisor')));
    await tester.pumpAndSettle();

    expect(find.textContaining('恢复失败：登录任务未注册'), findsOneWidget);
  });

  testWidgets('disconnected state opens the fixed Supervisor log', (
    tester,
  ) async {
    final opener = _RecordingSupervisorLogOpener();
    await tester.pumpWidget(
      OperationsApp(
        connector: _RecoveryConnector(connectOnLaunch: false),
        supervisorLogOpener: opener,
      ),
    );
    await tester.pumpAndSettle();

    expect(find.byKey(const Key('open-supervisor-log')), findsOneWidget);
    await tester.tap(find.byKey(const Key('open-supervisor-log')));
    await tester.pumpAndSettle();

    expect(opener.calls, 1);
  });
}

final class _SequenceConnector implements SupervisorConnector {
  int calls = 0;

  @override
  Future<SupervisorConnectionResult> connect() async {
    calls += 1;
    if (calls == 1) {
      return const DisconnectedSupervisorSession(
        failure: ConnectionFailure(
          kind: ConnectionFailureKind.unavailable,
          descriptorPath: testDescriptorPath,
        ),
      );
    }
    return testConnectedSession();
  }
}

final class _RecoveryConnector implements SupervisorConnector {
  _RecoveryConnector({
    this.initial = const DisconnectedSupervisorSession(
      failure: ConnectionFailure(
        kind: ConnectionFailureKind.descriptorMissing,
        descriptorPath: testDescriptorPath,
      ),
    ),
    this.connectOnLaunch = true,
  });

  final SupervisorConnectionResult initial;
  final bool connectOnLaunch;
  int calls = 0;

  @override
  Future<SupervisorConnectionResult> connect() async {
    calls += 1;
    if (connectOnLaunch && calls > 1) {
      return testConnectedSession();
    }
    return initial;
  }
}

final class _RecordingRecoveryLauncher implements SupervisorRecoveryLauncher {
  final actions = <SupervisorRecoveryAction>[];

  @override
  Future<void> launch(SupervisorRecoveryAction action) async {
    actions.add(action);
  }
}

final class _FailingRecoveryLauncher implements SupervisorRecoveryLauncher {
  @override
  Future<void> launch(SupervisorRecoveryAction action) {
    throw const SupervisorRecoveryLaunchException(
      'recovery_unavailable',
      '固定恢复入口尚未注册。',
    );
  }
}

final class _FailedStatusReader implements SupervisorRecoveryStatusReader {
  @override
  Future<SupervisorRecoveryStatus?> read() async {
    return SupervisorRecoveryStatus(
      action: 'start',
      state: SupervisorRecoveryStatusState.failed,
      code: 'task_missing',
      message: '登录任务未注册。',
      updatedAt: DateTime.now().add(const Duration(seconds: 1)),
    );
  }
}

final class _RecordingSupervisorLogOpener implements SupervisorLogOpener {
  int calls = 0;

  @override
  Future<void> open() async {
    calls += 1;
  }
}

Future<void> _pumpRecovery(WidgetTester tester) async {
  for (var attempt = 0; attempt < 10; attempt++) {
    await tester.pump(const Duration(milliseconds: 300));
  }
  await tester.pump();
}
