import 'dart:convert';
import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:gpt_remote_operations/session/host_agent_pairing_client.dart';

void main() {
  test('logs in and approves the local Host Agent enrollment', () async {
    final directory = Directory.systemTemp.createTempSync(
      'gpt-remote-pairing-',
    );
    addTearDown(() => directory.delete(recursive: true));
    final codePath = File(
      '${directory.path}${Platform.pathSeparator}enrollment-code.txt',
    );
    await codePath.writeAsString('ABCD-EFGH\n');
    var restarted = false;

    final requests = <String>[];
    final server = await HttpServer.bind(InternetAddress.loopbackIPv4, 0);
    addTearDown(() => server.close(force: true));
    server.listen((request) async {
      final body = await utf8.decoder.bind(request).join();
      requests.add('${request.method} ${request.uri.path} $body');
      if (request.uri.path == '/api/login') {
        expect(jsonDecode(body), <String, String>{
          'password': 'owner-password',
        });
        request.response.headers.add(
          HttpHeaders.setCookieHeader,
          'gpt_remote_session=session-token; Path=/; HttpOnly; SameSite=Lax',
        );
        request.response.statusCode = HttpStatus.ok;
        request.response.write('{"ok":true}');
      } else if (request.uri.path == '/api/hosts/enroll') {
        expect(
          request.headers.value(HttpHeaders.cookieHeader),
          'gpt_remote_session=session-token',
        );
        expect(jsonDecode(body), <String, String>{'code': 'IJKL-MNOP'});
        request.response.statusCode = HttpStatus.ok;
        request.response.write('{"host":{"status":"online"}}');
      } else {
        request.response.statusCode = HttpStatus.notFound;
      }
      await request.response.close();
    });

    await LocalHostAgentPairingClient(enrollmentCodePath: codePath.path).pair(
      gatewayPort: server.port,
      password: 'owner-password',
      waitForNewCode: true,
      restartBeforeWaiting: () async {
        restarted = true;
        await codePath.writeAsString('IJKL-MNOP\n');
      },
    );

    expect(restarted, isTrue);
    expect(requests, hasLength(2));
    expect(requests[0], startsWith('POST /api/login '));
    expect(requests[1], startsWith('POST /api/hosts/enroll '));
  });

  test('reports when no enrollment code is pending', () async {
    await expectLater(
      const LocalHostAgentPairingClient(
        enrollmentCodePath: r'C:\does-not-exist\enrollment-code.txt',
      ).pair(gatewayPort: 1, password: 'owner-password'),
      throwsA(
        isA<HostAgentPairingException>().having(
          (error) => error.code,
          'code',
          'enrollment_not_pending',
        ),
      ),
    );
  });
}
