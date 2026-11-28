import 'dart:async';

import 'package:flutter_test/flutter_test.dart';
import 'package:gpt_remote_operations/app.dart';
import 'package:gpt_remote_operations/session/supervisor_connector.dart';
import 'package:gpt_remote_operations/session/supervisor_operation_client.dart';
import 'package:material_ui/material_ui.dart';
import 'package:operations_protocol/operations_protocol.dart';

import '../support/service_fixtures.dart';

void main() {
  testWidgets('successful Gateway operation is shown as the terminal result', (
    tester,
  ) async {
    final operation = testOperation(action: OperationAction.stop);
    final operationClient = OperationClientDriver(
      onSubmit: ({
        required serviceId,
        required action,
        required clientOperationId,
        confirmation,
      }) async => operation,
    );
    final observationDriver = await _pumpApp(tester, operationClient);

    await _confirmStop(tester);

    expect(find.textContaining('操作 running'), findsOneWidget);
    observationDriver.emit(
      testEnvelope(
        eventType: EventType.operation,
        sequence: 2,
        payload: testOperation(
          action: OperationAction.stop,
          status: OperationStatus.succeeded,
          progress: 1,
          message: 'Gateway stopped after a graceful shutdown.',
        ).toJson(),
      ),
    );
    await tester.pumpAndSettle();

    expect(find.byKey(const Key('operation-result-banner')), findsOneWidget);
    expect(find.textContaining('操作结果：succeeded'), findsOneWidget);
  });

  testWidgets(
    'active operation can request cancellation before process mutation',
    (tester) async {
      final cancelled = <String>[];
      final operationClient = OperationClientDriver(
        onSubmit: ({
          required serviceId,
          required action,
          required clientOperationId,
          confirmation,
        }) async => testOperation(action: OperationAction.stop),
        onCancel: (operationId) async {
          cancelled.add(operationId);
          return testOperation(
            id: operationId,
            action: OperationAction.stop,
            status: OperationStatus.cancelled,
            progress: 1,
            message: 'Cancelled before process mutation.',
          );
        },
      );
      await _pumpApp(tester, operationClient);

      await _confirmStop(tester);
      final cancel = find.byKey(const Key('cancel-operation'));
      expect(cancel, findsOneWidget);
      expect(find.textContaining('进程变更后取消请求会被拒绝'), findsOneWidget);
      await tester.tap(cancel);
      await tester.pumpAndSettle();

      expect(cancelled, <String>['operation-1234']);
      expect(find.textContaining('操作结果：cancelled'), findsOneWidget);
      expect(
        find.byKey(const Key('operation-progress-operation-1234')),
        findsNothing,
      );
    },
  );

  testWidgets('conflicting Gateway operation surfaces a stable conflict code', (
    tester,
  ) async {
    final operationClient = OperationClientDriver(
      onSubmit:
          ({
            required serviceId,
            required action,
            required clientOperationId,
            confirmation,
          }) async {
            throw const SupervisorOperationException(
              code: 'operation_in_progress',
              message:
                  'A conflicting Service Operation is already in progress.',
              remediation:
                  'Wait for the current operation to finish before retrying.',
              statusCode: 409,
            );
          },
    );
    await _pumpApp(tester, operationClient);

    await _confirmStop(tester);

    expect(find.byKey(const Key('operation-error-banner')), findsOneWidget);
    expect(find.textContaining('operation_in_progress'), findsOneWidget);
    expect(find.byKey(const Key('retry-operation')), findsOneWidget);
  });

  testWidgets(
    'stop-timed-out terminal result remains visible and requires force stop',
    (tester) async {
      final operationClient = OperationClientDriver(
        onSubmit: ({
          required serviceId,
          required action,
          required clientOperationId,
          confirmation,
        }) async => testOperation(action: OperationAction.stop),
      );
      final observationDriver = await _pumpApp(tester, operationClient);

      await _confirmStop(tester);
      observationDriver.emit(
        testEnvelope(
          eventType: EventType.operation,
          sequence: 2,
          payload: testOperation(
            action: OperationAction.stop,
            status: OperationStatus.stopTimedOut,
            progress: 1,
            message: 'Force Stop is required.',
          ).toJson(),
        ),
      );
      await tester.pumpAndSettle();

      expect(find.textContaining('操作结果：stop-timed-out'), findsOneWidget);
      expect(find.textContaining('Force Stop is required'), findsOneWidget);
    },
  );

  testWidgets('failed start operation remains visible as a failed result', (
    tester,
  ) async {
    final operationClient = OperationClientDriver(
      onSubmit: ({
        required serviceId,
        required action,
        required clientOperationId,
        confirmation,
      }) async => testOperation(action: OperationAction.start),
    );
    final observationDriver = await _pumpApp(
      tester,
      operationClient,
      gateway: testGatewayObservation(
        lifecycleState: LifecycleState.stopped,
        healthState: HealthState.unknown,
        desiredState: DesiredState.stopped,
        instanceKind: null,
      ),
    );

    await tester.tap(find.byKey(const Key('operation-start-gateway')));
    await tester.pumpAndSettle();
    observationDriver.emit(
      testEnvelope(
        eventType: EventType.operation,
        sequence: 2,
        payload: testOperation(
          action: OperationAction.start,
          status: OperationStatus.failed,
          progress: 1,
          message: 'Gateway did not become healthy within the health window.',
        ).toJson(),
      ),
    );
    await tester.pumpAndSettle();

    expect(find.textContaining('操作结果：failed'), findsOneWidget);
    expect(find.textContaining('did not become healthy'), findsOneWidget);
  });

  testWidgets(
    'terminal response to an idempotent retry is shown as the completed result',
    (tester) async {
      var attempts = 0;
      final operationClient = OperationClientDriver(
        onSubmit:
            ({
              required serviceId,
              required action,
              required clientOperationId,
              confirmation,
            }) async {
              attempts += 1;
              if (attempts == 1) {
                throw const SupervisorOperationException(
                  code: 'supervisor_unavailable',
                  message: 'Local Supervisor request timed out.',
                );
              }
              return testOperation(
                action: OperationAction.start,
                status: OperationStatus.succeeded,
                progress: 1,
                message:
                    'Gateway start succeeded after reaching healthy state.',
              );
            },
      );
      await _pumpApp(
        tester,
        operationClient,
        gateway: testGatewayObservation(
          lifecycleState: LifecycleState.stopped,
          healthState: HealthState.unknown,
          desiredState: DesiredState.stopped,
          instanceKind: null,
        ),
      );

      await tester.tap(find.byKey(const Key('operation-start-gateway')));
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const Key('retry-operation')));
      await tester.pumpAndSettle();

      expect(find.byKey(const Key('operation-result-banner')), findsOneWidget);
      expect(find.textContaining('操作结果：succeeded'), findsOneWidget);
      expect(find.textContaining('操作 running'), findsNothing);
    },
  );

  testWidgets(
    'nested app-server failure preserves the degraded stack summary',
    (tester) async {
      final operationClient = OperationClientDriver(
        onSubmit: ({
          required serviceId,
          required action,
          required clientOperationId,
          confirmation,
        }) async => throw StateError('not used'),
      );
      final services = <ServiceObservation>[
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
      ];
      final observationDriver = await _pumpApp(
        tester,
        operationClient,
        services: services,
      );

      expect(find.text('部分降级 · degraded', skipOffstage: false), findsOneWidget);
      observationDriver.emit(
        testEnvelope(
          eventType: EventType.serviceObservation,
          sequence: 1,
          payload: testGatewayObservation(
            serviceId: ServiceId.codexAppServer,
            parentServiceId: ServiceId.hostAgent,
            lifecycleState: LifecycleState.failed,
            healthState: HealthState.unhealthy,
            failureCategory: FailureCategory.appServerStartFailed,
            initializationState: AppServerInitializationState.failed,
          ).toJson(),
        ),
      );
      await tester.pumpAndSettle();

      expect(find.text('部分降级 · degraded', skipOffstage: false), findsOneWidget);
      expect(find.textContaining('unhealthy · unhealthy'), findsNothing);
    },
  );

  testWidgets(
    'late non-terminal response cannot overwrite a terminal operation event',
    (tester) async {
      final response = Completer<ServiceOperation>();
      final operationClient = OperationClientDriver(
        onSubmit: ({
          required serviceId,
          required action,
          required clientOperationId,
          confirmation,
        }) => response.future,
      );
      final observationDriver = await _pumpApp(
        tester,
        operationClient,
        gateway: testGatewayObservation(
          lifecycleState: LifecycleState.stopped,
          healthState: HealthState.unknown,
          desiredState: DesiredState.stopped,
          instanceKind: null,
        ),
      );

      await tester.tap(find.byKey(const Key('operation-start-gateway')));
      await tester.pumpAndSettle();
      observationDriver.emit(
        testEnvelope(
          eventType: EventType.operation,
          sequence: 1,
          payload: testOperation(
            action: OperationAction.start,
            status: OperationStatus.succeeded,
            progress: 1,
            message: 'Gateway start succeeded after reaching healthy state.',
          ).toJson(),
        ),
      );
      await tester.pumpAndSettle();
      response.complete(testOperation(action: OperationAction.start));
      await tester.pumpAndSettle();

      expect(find.byKey(const Key('operation-result-banner')), findsOneWidget);
      expect(find.textContaining('操作结果：succeeded'), findsOneWidget);
      expect(find.textContaining('操作 running'), findsNothing);
    },
  );

  testWidgets('transport retry reuses the same client operation ID', (
    tester,
  ) async {
    var attempts = 0;
    final operationClient = OperationClientDriver(
      onSubmit:
          ({
            required serviceId,
            required action,
            required clientOperationId,
            confirmation,
          }) async {
            attempts += 1;
            if (attempts == 1) {
              throw const SupervisorOperationException(
                code: 'supervisor_unavailable',
                message: 'Local Supervisor request timed out.',
              );
            }
            return testOperation(action: OperationAction.start);
          },
    );
    await _pumpApp(
      tester,
      operationClient,
      gateway: testGatewayObservation(
        lifecycleState: LifecycleState.stopped,
        healthState: HealthState.unknown,
        desiredState: DesiredState.stopped,
        instanceKind: null,
      ),
    );

    await tester.tap(find.byKey(const Key('operation-start-gateway')));
    await tester.pumpAndSettle();
    expect(find.byKey(const Key('retry-operation')), findsOneWidget);
    await tester.tap(find.byKey(const Key('retry-operation')));
    await tester.pumpAndSettle();

    expect(operationClient.submittedClientOperationIds, hasLength(2));
    expect(
      operationClient.submittedClientOperationIds[0],
      operationClient.submittedClientOperationIds[1],
    );
  });
}

Future<ObservationStreamDriver> _pumpApp(
  WidgetTester tester,
  OperationClientDriver operationClient, {
  ServiceObservation? gateway,
  List<ServiceObservation>? services,
}) async {
  tester.view.physicalSize = const Size(1280, 800);
  tester.view.devicePixelRatio = 1;
  addTearDown(tester.view.resetPhysicalSize);
  addTearDown(tester.view.resetDevicePixelRatio);
  final snapshot = testSnapshot(
    services ?? <ServiceObservation>[gateway ?? testGatewayObservation()],
  );
  final observationDriver = ObservationStreamDriver(<EventEnvelope>[
    testEnvelope(eventType: EventType.snapshot, payload: snapshot.toJson()),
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
  await tester.pumpAndSettle();
  return observationDriver;
}

Future<void> _confirmStop(WidgetTester tester) async {
  final stop = find.byKey(const Key('operation-stop-gateway'));
  await tester.ensureVisible(stop);
  await tester.tap(stop);
  await tester.pumpAndSettle();
  await tester.tap(find.byKey(const Key('confirm-operation')));
  await tester.pumpAndSettle();
}

final class _FixedConnector implements SupervisorConnector {
  const _FixedConnector(this.result);

  final SupervisorConnectionResult result;

  @override
  Future<SupervisorConnectionResult> connect() async => result;
}
