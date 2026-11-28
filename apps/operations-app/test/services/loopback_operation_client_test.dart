import 'dart:convert';
import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:gpt_remote_operations/session/supervisor_operation_client.dart';
import 'package:operations_protocol/operations_protocol.dart';

import '../support/service_fixtures.dart';

void main() {
  test(
    'submits an authenticated operation and returns the accepted result',
    () async {
      final server = await HttpServer.bind(InternetAddress.loopbackIPv4, 0);
      addTearDown(() => server.close(force: true));
      final requests = <HttpRequest>[];
      final bodies = <Map<String, dynamic>>[];
      server.listen((request) async {
        requests.add(request);
        bodies.add(
          jsonDecode(await utf8.decoder.bind(request).join())
              as Map<String, dynamic>,
        );
        request.response
          ..statusCode = HttpStatus.accepted
          ..headers.contentType = ContentType.json
          ..write(jsonEncode(testOperation().toJson()));
        await request.response.close();
      });
      final client = LoopbackSupervisorOperationClient(
        testConnectedSession(port: server.port),
      );

      final operation = await client.submit(
        serviceId: ServiceId.gateway,
        action: OperationAction.stop,
        clientOperationId: 'stop-001',
        confirmation: 'gateway',
      );

      expect(operation.id, 'operation-1234');
      expect(operation.status, OperationStatus.running);
      expect(requests.single.uri.path, '/v1/services/gateway/operations');
      expect(requests.single.method, 'POST');
      expect(
        requests.single.headers.value(HttpHeaders.authorizationHeader),
        'Bearer $testSupervisorToken',
      );
      expect(
        requests.single.headers.value(operationsProtocolMajorHeader),
        '$operationsProtocolMajor',
      );
      expect(bodies.single, <String, dynamic>{
        'clientOperationId': 'stop-001',
        'action': 'stop',
        'confirmation': 'gateway',
      });
    },
  );

  test('surfaces stable conflict errors from the Supervisor', () async {
    final server = await HttpServer.bind(InternetAddress.loopbackIPv4, 0);
    addTearDown(() => server.close(force: true));
    server.listen((request) async {
      await utf8.decoder.bind(request).join();
      request.response
        ..statusCode = HttpStatus.conflict
        ..headers.contentType = ContentType.json
        ..write(
          jsonEncode(
            const ApiErrorEnvelope(
              error: ApiError(
                code: 'operation_in_progress',
                message:
                    'A conflicting Service Operation is already in progress.',
                remediation: 'Wait and retry.',
              ),
            ).toJson(),
          ),
        );
      await request.response.close();
    });
    final client = LoopbackSupervisorOperationClient(
      testConnectedSession(port: server.port),
    );

    await expectLater(
      client.submit(
        serviceId: ServiceId.gateway,
        action: OperationAction.restart,
        clientOperationId: 'restart-001',
        confirmation: 'gateway',
      ),
      throwsA(
        isA<SupervisorOperationException>()
            .having((error) => error.code, 'code', 'operation_in_progress')
            .having((error) => error.statusCode, 'statusCode', 409),
      ),
    );
  });

  test(
    'reads paginated history with filtered authenticated requests',
    () async {
      final server = await HttpServer.bind(InternetAddress.loopbackIPv4, 0);
      addTearDown(() => server.close(force: true));
      final requests = <HttpRequest>[];
      server.listen((request) async {
        requests.add(request);
        request.response
          ..statusCode = HttpStatus.ok
          ..headers.contentType = ContentType.json;
        if (request.uri.path.endsWith('/events')) {
          request.response.write(
            jsonEncode(
              ServiceEventPage(
                items: <ServiceEvent>[
                  ServiceEvent(
                    eventId: 7,
                    serviceId: ServiceId.gateway,
                    kind: ServiceEventKind.health,
                    severity: EventSeverity.error,
                    occurredAt: '2026-11-27T01:02:03.000Z',
                    lifecycleState: LifecycleState.running,
                    healthState: HealthState.unhealthy,
                    desiredState: DesiredState.running,
                    failureCategory: FailureCategory.gatewayUnreachable,
                    operationId: 'op-7',
                    clientOperationId: 'client-7',
                    message: 'durable event',
                  ),
                ],
                nextCursor: null,
                asOfSequence: 7,
                replayFloorSequence: 0,
                replayGap: false,
              ).toJson(),
            ),
          );
        } else {
          request.response.write(
            jsonEncode(
              AuditEntryPage(
                items: <AuditEntry>[],
                nextCursor: null,
                asOfSequence: 8,
                replayFloorSequence: 0,
                replayGap: false,
              ).toJson(),
            ),
          );
        }
        await request.response.close();
      });
      final client = LoopbackSupervisorOperationClient(
        testConnectedSession(port: server.port),
      );

      final events = await client.serviceEvents(
        serviceId: ServiceId.gateway,
        after: 4,
        limit: 20,
        severity: EventSeverity.error,
        failureCategory: FailureCategory.gatewayUnreachable,
      );
      final audit = await client.auditEntries(
        serviceId: ServiceId.gateway,
        after: 5,
        limit: 20,
        outcome: AuditOutcome.failed,
        action: OperationAction.stop,
      );

      expect(events.items.single.eventId, 7);
      expect(audit.items, isEmpty);
      expect(requests[0].uri.path, '/v1/services/gateway/events');
      expect(requests[0].uri.queryParameters['after'], '4');
      expect(requests[0].uri.queryParameters['severity'], 'error');
      expect(
        requests[0].uri.queryParameters['failureCategory'],
        'gateway_unreachable',
      );
      expect(requests[1].uri.path, '/v1/services/gateway/audit');
      expect(requests[1].uri.queryParameters['outcome'], 'failed');
      expect(requests[1].uri.queryParameters['action'], 'stop');
    },
  );

  test('reads terminal operation progress by server operation ID', () async {
    final server = await HttpServer.bind(InternetAddress.loopbackIPv4, 0);
    addTearDown(() => server.close(force: true));
    server.listen((request) async {
      request.response
        ..statusCode = HttpStatus.ok
        ..headers.contentType = ContentType.json
        ..write(
          jsonEncode(
            testOperation(
              status: OperationStatus.stopTimedOut,
              progress: 1,
              message: 'Force Stop is required.',
            ).toJson(),
          ),
        );
      await request.response.close();
    });
    final client = LoopbackSupervisorOperationClient(
      testConnectedSession(port: server.port),
    );

    final operation = await client.getOperation('operation-1234');

    expect(operation.status, OperationStatus.stopTimedOut);
    expect(operation.progress, 1);
  });

  test('cancels a reversible operation with an empty JSON request', () async {
    final server = await HttpServer.bind(InternetAddress.loopbackIPv4, 0);
    addTearDown(() => server.close(force: true));
    final requests = <HttpRequest>[];
    final bodies = <String>[];
    server.listen((request) async {
      requests.add(request);
      bodies.add(await utf8.decoder.bind(request).join());
      request.response
        ..statusCode = HttpStatus.ok
        ..headers.contentType = ContentType.json
        ..write(
          jsonEncode(
            testOperation(
              status: OperationStatus.cancelled,
              progress: 1,
              message: 'Cancelled before process mutation.',
            ).toJson(),
          ),
        );
      await request.response.close();
    });
    final client = LoopbackSupervisorOperationClient(
      testConnectedSession(port: server.port),
    );

    final operation = await client.cancel('operation-1234');

    expect(operation.status, OperationStatus.cancelled);
    expect(requests.single.method, 'POST');
    expect(requests.single.uri.path, '/v1/operations/operation-1234/cancel');
    expect(jsonDecode(bodies.single), <String, dynamic>{});
  });
}
