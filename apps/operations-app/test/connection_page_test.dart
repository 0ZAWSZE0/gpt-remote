import 'package:flutter_test/flutter_test.dart';
import 'package:gpt_remote_operations/app.dart';
import 'package:gpt_remote_operations/session/supervisor_connector.dart';
import 'package:material_ui/material_ui.dart';
import 'package:operations_protocol/operations_protocol.dart';

void main() {
  testWidgets('shows disconnected remediation and connects after Retry', (
    tester,
  ) async {
    final connector = _SequenceConnector();

    await tester.pumpWidget(OperationsApp(connector: connector));
    await tester.pumpAndSettle();

    expect(find.text('未连接'), findsOneWidget);
    expect(find.text('无法连接本机 Service Supervisor。'), findsOneWidget);
    expect(find.textContaining('supervisor-session.json'), findsOneWidget);
    expect(find.bySemanticsLabel('连接状态：未连接'), findsOneWidget);

    await tester.tap(find.byKey(const Key('retry-connection')));
    await tester.pumpAndSettle();

    expect(connector.calls, 2);
    expect(find.text('已连接'), findsOneWidget);
    expect(find.text('0.1.0'), findsOneWidget);
    expect(find.text('1.0.0'), findsOneWidget);
    expect(find.bySemanticsLabel('连接状态：已连接'), findsOneWidget);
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
          descriptorPath: r'C:\Users\Owner\AppData\Local\GPT Remote Operations\run\supervisor-session.json',
        ),
      );
    }

    return const ConnectedSupervisorSession(
      handshake: SessionHandshake(
        protocolVersion: '1.0.0',
        protocolMajor: 1,
        instanceId: '11111111-2222-3333-8444-555555555555',
        supervisorVersion: '0.1.0',
        pid: 4242,
        startedAt: '2026-11-27T10:20:30.000Z',
      ),
      port: 53124,
      descriptorPath: r'C:\Users\Owner\AppData\Local\GPT Remote Operations\run\supervisor-session.json',
    );
  }
}
