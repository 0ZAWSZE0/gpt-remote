import 'dart:convert';
import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:gpt_remote_operations/session/supervisor_operation_client.dart';
import 'package:operations_protocol/operations_protocol.dart';

import '../support/service_fixtures.dart';

void main() {
  test(
    'submits Stack Operations and timeout choices over the loopback contract',
    () async {
      final server = await HttpServer.bind(InternetAddress.loopbackIPv4, 0);
      addTearDown(() => server.close(force: true));
      final paths = <String>[];
      final bodies = <Map<String, dynamic>>[];
      final operation = testStackOperation(
        status: OperationStatus.waitingForUserChoice,
        currentStepId: 'host-agent-stop',
        choice: const StackChoicePrompt(
          reason: 'host-agent-stop-timeout',
          options: <StackChoice>[
            StackChoice.forceStop,
            StackChoice.continueWithoutGateway,
          ],
        ),
      );
      server.listen((request) async {
        paths.add(request.uri.path);
        bodies.add(
          jsonDecode(await utf8.decoder.bind(request).join())
              as Map<String, dynamic>,
        );
        request.response
          ..statusCode = request.uri.path == '/v1/stack/operations'
              ? HttpStatus.accepted
              : HttpStatus.ok
          ..headers.contentType = ContentType.json
          ..write(jsonEncode(operation.toJson()));
        await request.response.close();
      });
      final client = LoopbackSupervisorOperationClient(
        testConnectedSession(port: server.port),
      );

      final submitted = await client.submitStack(
        action: OperationAction.stopAll,
        clientOperationId: 'stop-all-001',
        confirmation: 'stop-all',
      );
      final chosen = await client.choose(
        operationId: submitted.id,
        choice: StackChoice.forceStop,
        confirmation: 'force-stop:host-agent',
      );

      expect(chosen.status, OperationStatus.waitingForUserChoice);
      expect(paths, <String>[
        '/v1/stack/operations',
        '/v1/operations/stack-operation-1234/choice',
      ]);
      expect(bodies, <Map<String, dynamic>>[
        <String, dynamic>{
          'clientOperationId': 'stop-all-001',
          'action': 'stop-all',
          'confirmation': 'stop-all',
        },
        <String, dynamic>{
          'choice': 'force-stop',
          'confirmation': 'force-stop:host-agent',
        },
      ]);
    },
  );
}
