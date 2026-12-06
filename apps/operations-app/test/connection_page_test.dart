import 'dart:async';

import 'package:flutter_test/flutter_test.dart';
import 'package:gpt_remote_operations/app.dart';
import 'package:gpt_remote_operations/session/supervisor_log_opener.dart';
import 'package:gpt_remote_operations/session/supervisor_connector.dart';
import 'package:gpt_remote_operations/session/supervisor_process_launcher.dart';
import 'package:material_ui/material_ui.dart';
import 'package:operations_protocol/operations_protocol.dart';

import 'support/service_fixtures.dart';

void main() {
  testWidgets('shows connecting status while awaiting supervisor connection', (
    tester,
  ) async {
    final completer = Completer<SupervisorConnectionResult>();
    await tester.pumpWidget(
      OperationsApp(connector: _PendingConnector(completer.future)),
    );
    await tester.pump();

    expect(find.text('正在连接'), findsOneWidget);
    expect(find.text('正在读取会话文件并完成本机鉴权…'), findsOneWidget);
    expect(find.bySemanticsLabel('连接状态：正在连接'), findsOneWidget);

    completer.complete(
      const DisconnectedSupervisorSession(
        failure: ConnectionFailure(
          kind: ConnectionFailureKind.unavailable,
          descriptorPath: testDescriptorPath,
        ),
      ),
    );
    await tester.pumpAndSettle();

    expect(find.text('未连接'), findsOneWidget);
  });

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
      expect(find.byKey(const Key('services-page')), findsOneWidget);
      expect(
        find.byKey(const Key('service-summary-card-gateway')),
        findsOneWidget,
      );
      expect(find.text('网关'), findsOneWidget);
      expect(find.text('正常'), findsOneWidget);
      expect(
        find.bySemanticsLabel(
          '网关，状态：正常，生命周期：running，健康：healthy，期望：running，实例：managed',
        ),
        findsOneWidget,
      );
    },
  );

  testWidgets(
    'starts the Supervisor from a missing descriptor and reconnects',
    (tester) async {
      final connector = _RecoveryConnector();
      final launcher = _RecordingProcessLauncher();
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
          supervisorProcessLauncher: launcher,
        ),
      );
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const Key('start-supervisor')));
      await _pumpRecovery(tester);

      expect(launcher.ensureStartedCalls, 1);
      expect(launcher.restartCalls, 0);
      expect(find.byKey(const Key('services-page')), findsOneWidget);
    },
  );

  testWidgets('restart Supervisor requires confirmation', (tester) async {
    final launcher = _RecordingProcessLauncher();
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
        supervisorProcessLauncher: launcher,
      ),
    );
    await tester.pumpAndSettle();

    await tester.tap(find.byKey(const Key('restart-supervisor')));
    await tester.pumpAndSettle();
    expect(find.text('重启 Service Supervisor？'), findsOneWidget);
    await tester.tap(find.text('取消'));
    await tester.pumpAndSettle();
    expect(launcher.restartCalls, 0);

    await tester.tap(find.byKey(const Key('restart-supervisor')));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('confirm-restart-supervisor')));
    await _pumpRecovery(tester);

    expect(launcher.restartCalls, 1);
    expect(launcher.ensureStartedCalls, 0);
    expect(find.byKey(const Key('services-page')), findsOneWidget);
  });

  testWidgets('surfaces a failed in-app Supervisor start', (tester) async {
    final launcher = _FailingProcessLauncher();
    await tester.pumpWidget(
      OperationsApp(
        connector: _RecoveryConnector(connectOnLaunch: false),
        supervisorProcessLauncher: launcher,
      ),
    );
    await tester.pumpAndSettle();

    await tester.tap(find.byKey(const Key('start-supervisor')));
    await tester.pumpAndSettle();

    expect(find.textContaining('Service Supervisor 启动失败'), findsOneWidget);
    expect(find.byKey(const Key('app-notification-toast')), findsOneWidget);
    expect(find.byKey(const Key('retry-connection')), findsOneWidget);
  });

  testWidgets('surfaces a failed in-app Supervisor restart', (tester) async {
    final launcher = _FailingProcessLauncher();
    await tester.pumpWidget(
      OperationsApp(
        connector: _RecoveryConnector(connectOnLaunch: false),
        supervisorProcessLauncher: launcher,
      ),
    );
    await tester.pumpAndSettle();

    await tester.tap(find.byKey(const Key('restart-supervisor')));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('confirm-restart-supervisor')));
    await tester.pumpAndSettle();

    expect(find.textContaining('Service Supervisor 启动失败'), findsOneWidget);
    expect(find.byKey(const Key('app-notification-toast')), findsOneWidget);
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

final class _PendingConnector implements SupervisorConnector {
  const _PendingConnector(this._future);

  final Future<SupervisorConnectionResult> _future;

  @override
  Future<SupervisorConnectionResult> connect() => _future;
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

final class _RecordingProcessLauncher implements SupervisorProcessLauncher {
  int ensureStartedCalls = 0;
  int restartCalls = 0;

  @override
  Future<void> ensureStarted() async {
    ensureStartedCalls += 1;
  }

  @override
  Future<void> restartSupervisor() async {
    restartCalls += 1;
  }

  @override
  Future<void> shutdownSupervisorAndExit() async {}
}

final class _FailingProcessLauncher implements SupervisorProcessLauncher {
  @override
  Future<void> ensureStarted() {
    throw const SupervisorProcessLaunchException(
      'supervisor_binary_not_found',
      'Could not locate gpt-remote-service-supervisor.exe.',
    );
  }

  @override
  Future<void> restartSupervisor() {
    throw const SupervisorProcessLaunchException(
      'supervisor_binary_not_found',
      'Could not locate gpt-remote-service-supervisor.exe.',
    );
  }

  @override
  Future<void> shutdownSupervisorAndExit() async {}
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
