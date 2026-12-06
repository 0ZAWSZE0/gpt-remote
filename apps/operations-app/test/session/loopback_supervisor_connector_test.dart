import 'dart:convert';
import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:gpt_remote_operations/session/loopback_supervisor_connector.dart';
import 'package:gpt_remote_operations/session/session_descriptor_store.dart';
import 'package:gpt_remote_operations/session/supervisor_connector.dart';
import 'package:gpt_remote_operations/session/supervisor_process_launcher.dart';

const _token = 'test-session-token-abcdefghijklmnopqrstuvwxyz0123456789';
const _instanceId = '11111111-2222-3333-8444-555555555555';
const _startedAt = '2026-11-27T10:20:30.000Z';

void main() {
  late Directory temporaryDirectory;
  late HttpServer server;
  late String descriptorPath;

  setUp(() async {
    temporaryDirectory = await Directory.systemTemp.createTemp(
      'gpt-remote-ops-',
    );
    descriptorPath =
        '${temporaryDirectory.path}${Platform.pathSeparator}supervisor-session.json';
    server = await HttpServer.bind(InternetAddress.loopbackIPv4, 0);
  });

  tearDown(() async {
    await server.close(force: true);
    await temporaryDirectory.delete(recursive: true);
  });

  Future<void> writeDescriptor({
    int? port,
    int protocolMajor = 1,
    String protocolVersion = '1.0.0',
    String instanceId = _instanceId,
    Map<String, Object?> extra = const {},
  }) async {
    await File(descriptorPath).writeAsString(
      jsonEncode({
        'protocolVersion': protocolVersion,
        'protocolMajor': protocolMajor,
        'instanceId': instanceId,
        'pid': 4242,
        'port': port ?? server.port,
        'token': _token,
        'startedAt': _startedAt,
        ...extra,
      }),
    );
  }

  void serveJson({
    int statusCode = HttpStatus.ok,
    required Map<String, Object?> body,
  }) {
    server.listen((request) async {
      request.response.statusCode = statusCode;
      request.response.headers.contentType = ContentType.json;
      request.response.write(jsonEncode(body));
      await request.response.close();
    });
  }

  LoopbackSupervisorConnector connector() {
    return LoopbackSupervisorConnector(
      SessionDescriptorStore(descriptorPath: descriptorPath),
    );
  }

  test(
    'connects with the current descriptor token and verifies session identity',
    () async {
      final requests = <HttpRequest>[];
      server.listen((request) async {
        requests.add(request);
        final acceptsProtocol =
            request.headers.value('x-operations-protocol-major') == '1';
        final authorizes =
            request.headers.value(HttpHeaders.authorizationHeader) ==
            'Bearer $_token';
        if (!acceptsProtocol || !authorizes) {
          request.response.statusCode = HttpStatus.unauthorized;
          request.response.write(
            jsonEncode({
              'error': {'code': 'not_authorized', 'message': 'denied'},
            }),
          );
          await request.response.close();
          return;
        }

        request.response.headers.contentType = ContentType.json;
        request.response.write(
          jsonEncode({
            'protocolVersion': '1.0.0',
            'protocolMajor': 1,
            'instanceId': _instanceId,
            'supervisorVersion': '0.1.0',
            'pid': 4242,
            'startedAt': _startedAt,
          }),
        );
        await request.response.close();
      });
      await writeDescriptor();

      final result = await connector().connect();

      expect(result, isA<ConnectedSupervisorSession>());
      final connected = result as ConnectedSupervisorSession;
      expect(connected.port, server.port);
      expect(connected.handshake.supervisorVersion, '0.1.0');
      expect(requests, hasLength(1));
      expect(
        requests.single.connectionInfo?.remoteAddress.address,
        InternetAddress.loopbackIPv4.address,
      );
      expect(requests.single.uri.path, '/v1/session');
      expect(requests.single.headers.value('cache-control'), 'no-store');
    },
  );

  test(
    'reports an unauthorized session without presenting connected state',
    () async {
      serveJson(
        statusCode: HttpStatus.unauthorized,
        body: {
          'error': {'code': 'not_authorized', 'message': 'denied'},
        },
      );
      await writeDescriptor();

      final result = await connector().connect();

      expect(result, isA<DisconnectedSupervisorSession>());
      expect(
        (result as DisconnectedSupervisorSession).failure.kind,
        ConnectionFailureKind.unauthorized,
      );
    },
  );

  test('rejects a protocol-major mismatch', () async {
    serveJson(
      body: {
        'protocolVersion': '2.0.0',
        'protocolMajor': 2,
        'instanceId': _instanceId,
        'supervisorVersion': '2.0.0',
        'pid': 4242,
        'startedAt': _startedAt,
      },
    );
    await writeDescriptor();

    final result = await connector().connect();

    expect(result, isA<DisconnectedSupervisorSession>());
    expect(
      (result as DisconnectedSupervisorSession).failure.kind,
      ConnectionFailureKind.protocolIncompatible,
    );
  });

  test(
    'rejects a stale descriptor whose identity does not match the handshake',
    () async {
      serveJson(
        body: {
          'protocolVersion': '1.0.0',
          'protocolMajor': 1,
          'instanceId': 'aaaaaaaa-bbbb-4ccc-8ddd-eeeeeeeeeeee',
          'supervisorVersion': '0.1.0',
          'pid': 4242,
          'startedAt': _startedAt,
        },
      );
      await writeDescriptor();

      final result = await connector().connect();

      expect(result, isA<DisconnectedSupervisorSession>());
      expect(
        (result as DisconnectedSupervisorSession).failure.kind,
        ConnectionFailureKind.staleSession,
      );
    },
  );

  test(
    'rejects descriptors that attempt to introduce a network host',
    () async {
      await writeDescriptor(extra: {'host': '192.168.1.20'});

      final result = await connector().connect();

      expect(result, isA<DisconnectedSupervisorSession>());
      expect(
        (result as DisconnectedSupervisorSession).failure.kind,
        ConnectionFailureKind.descriptorInvalid,
      );
    },
  );

  test('reports a missing descriptor as disconnected', () async {
    final result = await connector().connect();

    expect(result, isA<DisconnectedSupervisorSession>());
    expect(
      (result as DisconnectedSupervisorSession).failure.kind,
      ConnectionFailureKind.descriptorMissing,
    );
  });

  test('reports an unreachable loopback endpoint as disconnected', () async {
    await writeDescriptor();
    await server.close(force: true);

    final result = await connector().connect();

    expect(result, isA<DisconnectedSupervisorSession>());
    expect(
      (result as DisconnectedSupervisorSession).failure.kind,
      ConnectionFailureKind.unavailable,
    );
  });

  test('ensures bound supervisor is started before connecting and waits for descriptor', () async {
    serveJson(
      body: {
        'protocolVersion': '1.0.0',
        'protocolMajor': 1,
        'instanceId': _instanceId,
        'supervisorVersion': '0.1.0',
        'pid': 4242,
        'startedAt': _startedAt,
      },
    );
    var ensureCalls = 0;
    final launcher = _FakeProcessLauncher(() async {
      ensureCalls += 1;
      // Simulate Service Supervisor writing its descriptor shortly after spawn.
      Future<void>.delayed(const Duration(milliseconds: 60), () async {
        await writeDescriptor();
      });
    });

    final boundConnector = LoopbackSupervisorConnector(
      SessionDescriptorStore(descriptorPath: descriptorPath),
      processLauncher: launcher,
      startupWaitTimeout: const Duration(seconds: 2),
      startupPollInterval: const Duration(milliseconds: 20),
    );

    final result = await boundConnector.connect();

    expect(ensureCalls, 1);
    expect(result, isA<ConnectedSupervisorSession>());
  });

  test('reports unavailable when bound supervisor fails to launch', () async {
    final launcher = _FakeProcessLauncher(() async {
      throw const SupervisorProcessLaunchException(
        'supervisor_binary_not_found',
        'missing binary',
      );
    });

    final boundConnector = LoopbackSupervisorConnector(
      SessionDescriptorStore(descriptorPath: descriptorPath),
      processLauncher: launcher,
    );

    final result = await boundConnector.connect();

    expect(result, isA<DisconnectedSupervisorSession>());
    expect(
      (result as DisconnectedSupervisorSession).failure.kind,
      ConnectionFailureKind.unavailable,
    );
  });
}

final class _FakeProcessLauncher implements SupervisorProcessLauncher {
  _FakeProcessLauncher(this._onEnsureStarted);

  final Future<void> Function() _onEnsureStarted;

  @override
  Future<void> ensureStarted() => _onEnsureStarted();

  @override
  Future<void> restartSupervisor() async {}

  @override
  Future<void> shutdownSupervisorAndExit() async {}
}
