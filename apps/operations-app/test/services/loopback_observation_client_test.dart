import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:gpt_remote_operations/session/loopback_supervisor_connector.dart';
import 'package:gpt_remote_operations/session/supervisor_observation_client.dart';
import 'package:gpt_remote_operations/session/session_descriptor_store.dart';
import 'package:gpt_remote_operations/session/supervisor_connector.dart';
import 'package:operations_protocol/operations_protocol.dart';

import '../support/service_fixtures.dart';

void main() {
  test(
    'descriptor handshake and authenticated WebSocket deliver a typed snapshot',
    () async {
      final temporaryDirectory = await Directory.systemTemp.createTemp(
        'gpt-remote-loopback-observation-',
      );
      final descriptorPath = [
        temporaryDirectory.path,
        'supervisor-session.json',
      ].join(Platform.pathSeparator);
      late HttpServer server;
      try {
        server = await HttpServer.bind(InternetAddress.loopbackIPv4, 0);
        final descriptor = testSessionDescriptor(port: server.port);
        await File(descriptorPath)
            .writeAsString(jsonEncode(descriptor.toJson()));
        final observedHeaders = <String, String?>{};

        server.listen((request) async {
          observedHeaders['authorization'] = request.headers.value(
            HttpHeaders.authorizationHeader,
          );
          observedHeaders['protocol'] = request.headers.value(
            operationsProtocolMajorHeader,
          );
          if (request.uri.path == operationsSessionPath) {
            request.response.headers.contentType = ContentType.json;
            request.response.write(
              jsonEncode(
                const SessionHandshake(
                  protocolVersion: testProtocolVersion,
                  protocolMajor: operationsProtocolMajor,
                  instanceId: testInstanceId,
                  supervisorVersion: '0.1.0',
                  pid: 4242,
                  startedAt: testStartedAt,
                ).toJson(),
              ),
            );
            await request.response.close();
            return;
          }
          if (request.uri.path == operationsEventsPath) {
            final socket = await WebSocketTransformer.upgrade(request);
            final snapshot = testSnapshot(<ServiceObservation>[
              testGatewayObservation(),
            ]);
            socket.add(
              jsonEncode(
                testEnvelope(
                  eventType: EventType.snapshot,
                  payload: snapshot.toJson(),
                ).toJson(),
              ),
            );
            await Future<void>.delayed(const Duration(milliseconds: 10));
            unawaited(socket.close(WebSocketStatus.normalClosure));
            return;
          }
          request.response.statusCode = HttpStatus.notFound;
          await request.response.close();
        });

        final connector = LoopbackSupervisorConnector(
          SessionDescriptorStore(descriptorPath: descriptorPath),
        );
        final result = await connector.connect();
        expect(result, isA<ConnectedSupervisorSession>());
        final client = LoopbackSupervisorObservationClient(
          result as ConnectedSupervisorSession,
        );
        final events = await client.events().toList();

        expect(events, hasLength(1));
        expect(events.single.eventType, EventType.snapshot);
        final snapshot = ServiceTreeSnapshot.fromJson(events.single.payload);
        expect(snapshot.services.single.serviceId, ServiceId.gateway);
        expect(snapshot.services.single.healthState, HealthState.healthy);
        expect(observedHeaders['authorization'], 'Bearer $testSupervisorToken');
        expect(observedHeaders['protocol'], '$operationsProtocolMajor');
      } finally {
        await server.close(force: true);
        await temporaryDirectory.delete(recursive: true);
      }
    },
  );
}
