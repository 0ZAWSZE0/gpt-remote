import 'dart:convert';
import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:gpt_remote_operations/session/supervisor_configuration_client.dart';
import 'package:operations_protocol/operations_protocol.dart';

import '../support/service_fixtures.dart';

void main() {
  test(
    'reads and saves complete Gateway Configuration without partial fields',
    () async {
      final server = await HttpServer.bind(InternetAddress.loopbackIPv4, 0);
      addTearDown(() => server.close(force: true));
      final bodies = <Map<String, dynamic>>[];
      final methods = <String>[];
      server.listen((request) async {
        methods.add(request.method);
        if (request.method == 'PUT') {
          bodies.add(
            jsonDecode(await utf8.decoder.bind(request).join())
                as Map<String, dynamic>,
          );
        }
        request.response
          ..statusCode = HttpStatus.ok
          ..headers.contentType = ContentType.json
          ..write(
            jsonEncode(
              testConfigurationState(
                pending: testConfigurationRevision(
                  revisionId: 2,
                  gateway: testGatewayConfiguration(port: 9898),
                ),
                restartRequired: true,
              ).toJson(),
            ),
          );
        await request.response.close();
      });
      final client = LoopbackSupervisorConfigurationClient(
        testConnectedSession(port: server.port),
      );

      final read = await client.getServiceConfiguration(ServiceId.gateway);
      expect(read.serviceId, ServiceId.gateway);
      expect(read.restartRequired, isTrue);

      final saved = await client.saveGatewayConfiguration(
        testGatewayConfiguration(port: 9898),
      );
      expect(saved.pending?.gateway?.port, 9898);
      expect(methods, <String>['GET', 'PUT']);
      expect(bodies.single, <String, dynamic>{
        'port': 9898,
        'dataDirectory': r'C:\ProgramData\GPT Remote\gateway-data',
      });
    },
  );

  test('saves and reloads the agreed hot global settings fields', () async {
    final server = await HttpServer.bind(InternetAddress.loopbackIPv4, 0);
    addTearDown(() => server.close(force: true));
    final bodies = <Map<String, dynamic>>[];
    server.listen((request) async {
      if (request.method == 'PUT') {
        bodies.add(
          jsonDecode(await utf8.decoder.bind(request).join())
              as Map<String, dynamic>,
        );
      }
      request.response
        ..statusCode = HttpStatus.ok
        ..headers.contentType = ContentType.json
        ..write(
          jsonEncode(
            testGlobalSettingsState(
              revision: 2,
              settings: testGlobalSettings(
                healthIntervalSeconds: 30,
                logRetentionDays: 3,
                lanAddress: '192.168.1.20',
                supervisorLoginStart: false,
                operationsAppLoginStart: true,
              ),
            ).toJson(),
          ),
        );
      await request.response.close();
    });
    final client = LoopbackSupervisorConfigurationClient(
      testConnectedSession(port: server.port),
    );

    final read = await client.getGlobalSettings();
    expect(read.revision, 2);
    final saved = await client.saveGlobalSettings(
      testGlobalSettings(
        healthIntervalSeconds: 30,
        logRetentionDays: 3,
        lanAddress: '192.168.1.20',
        supervisorLoginStart: false,
        operationsAppLoginStart: true,
      ),
    );
    expect(saved.settings.lanAddress, '192.168.1.20');
    expect(saved.settings.operationsAppLoginStart, isTrue);
    expect(bodies.single, <String, dynamic>{
      'healthIntervalSeconds': 30,
      'logRetentionDays': 3,
      'lanAddress': '192.168.1.20',
      'supervisorLoginStart': false,
      'operationsAppLoginStart': true,
    });
  });

  test('uses only loopback Network Readiness endpoints', () async {
    final server = await HttpServer.bind(InternetAddress.loopbackIPv4, 0);
    addTearDown(() => server.close(force: true));
    final requests = <String>[];
    server.listen((request) async {
      requests.add('${request.method} ${request.uri.path}');
      request.response
        ..statusCode = HttpStatus.ok
        ..headers.contentType = ContentType.json
        ..write(
          jsonEncode(
            testNetworkReadinessState(
              result: testNetworkReadinessReport(
                overall: NetworkReadinessOverall.insufficientPrivileges,
              ),
              sequence: 17,
            ).toJson(),
          ),
        );
      await request.response.close();
    });
    final client = LoopbackSupervisorConfigurationClient(
      testConnectedSession(port: server.port),
    );

    final latest = await client.getLatestNetworkReadiness();
    final checked = await client.checkNetworkReadiness();

    expect(latest.sequence, 17);
    expect(
      checked.result?.overall,
      NetworkReadinessOverall.insufficientPrivileges,
    );
    expect(requests, <String>[
      'GET /v1/network-readiness/latest',
      'POST /v1/network-readiness/check',
    ]);
  });

  test('surfaces strict validation errors from the Supervisor', () async {
    final server = await HttpServer.bind(InternetAddress.loopbackIPv4, 0);
    addTearDown(() => server.close(force: true));
    server.listen((request) async {
      await utf8.decoder.bind(request).join();
      request.response
        ..statusCode = HttpStatus.badRequest
        ..headers.contentType = ContentType.json
        ..write(
          jsonEncode(
            const ApiErrorEnvelope(
              error: ApiError(
                code: 'invalid_configuration',
                message: 'Unknown configuration field.',
                remediation: 'Use documented fields.',
              ),
            ).toJson(),
          ),
        );
      await request.response.close();
    });
    final client = LoopbackSupervisorConfigurationClient(
      testConnectedSession(port: server.port),
    );

    await expectLater(
      client.getServiceConfiguration(ServiceId.gateway),
      throwsA(
        isA<SupervisorConfigurationException>()
            .having((error) => error.code, 'code', 'invalid_configuration')
            .having((error) => error.statusCode, 'statusCode', 400),
      ),
    );
  });
  test(
    'reads and updates the WebUI password only through the Supervisor',
    () async {
      final server = await HttpServer.bind(InternetAddress.loopbackIPv4, 0);
      addTearDown(() => server.close(force: true));
      final requests = <String>[];
      final bodies = <Map<String, dynamic>>[];
      server.listen((request) async {
        requests.add('${request.method} ${request.uri.path}');
        if (request.method == 'PUT') {
          bodies.add(
            jsonDecode(await utf8.decoder.bind(request).join())
                as Map<String, dynamic>,
          );
        }
        request.response
          ..statusCode = HttpStatus.ok
          ..headers.contentType = ContentType.json
          ..write(
            jsonEncode(
              const GatewayPasswordStatus(
                configured: true,
                password: 'current-password',
              ).toJson(),
            ),
          );
        await request.response.close();
      });
      final client = LoopbackSupervisorConfigurationClient(
        testConnectedSession(port: server.port),
      );

      final read = await client.getGatewayPasswordStatus();
      final saved = await client.saveGatewayPassword(
        newPassword: 'new-password',
      );

      expect(read.configured, isTrue);
      expect(read.password, 'current-password');
      expect(saved.configured, isTrue);
      expect(saved.password, 'current-password');
      expect(requests, <String>[
        'GET /v1/gateway/password',
        'PUT /v1/gateway/password',
      ]);
      expect(bodies.single, <String, dynamic>{'newPassword': 'new-password'});
    },
  );
  test(
    'allows a cold password helper response to exceed three seconds',
    () async {
      final server = await HttpServer.bind(InternetAddress.loopbackIPv4, 0);
      addTearDown(() => server.close(force: true));
      server.listen((request) async {
        await Future<void>.delayed(const Duration(milliseconds: 3200));
        request.response
          ..statusCode = HttpStatus.ok
          ..headers.contentType = ContentType.json
          ..write(
            jsonEncode(
              const GatewayPasswordStatus(
                configured: true,
                password: 'current-password',
              ).toJson(),
            ),
          );
        await request.response.close();
      });
      final client = LoopbackSupervisorConfigurationClient(
        testConnectedSession(port: server.port),
      );

      final status = await client.getGatewayPasswordStatus();

      expect(status.configured, isTrue);
      expect(status.password, 'current-password');
    },
  );
}
