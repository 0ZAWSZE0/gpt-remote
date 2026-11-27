import 'package:flutter_test/flutter_test.dart';
import 'package:gpt_remote_operations/app.dart';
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
      expect(find.text('Gateway'), findsNWidgets(2));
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
