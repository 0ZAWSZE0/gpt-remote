import 'dart:async';
import 'dart:convert';
import 'dart:io';
import 'dart:typed_data';

const Duration _pairingTimeout = Duration(seconds: 12);
const int _maximumResponseBytes = 64 * 1024;

abstract interface class HostAgentPairingClient {
  Future<bool> hasPendingEnrollment();

  Future<void> pair({
    required int gatewayPort,
    required String password,
    bool waitForNewCode = false,
    Future<void> Function()? restartBeforeWaiting,
  });
}

final class HostAgentPairingException implements Exception {
  const HostAgentPairingException(this.code, this.message);

  final String code;
  final String message;

  @override
  String toString() => 'HostAgentPairingException($code): $message';
}

final class LocalHostAgentPairingClient implements HostAgentPairingClient {
  const LocalHostAgentPairingClient({this.enrollmentCodePath});

  final String? enrollmentCodePath;

  @override
  Future<bool> hasPendingEnrollment() async {
    final path = enrollmentCodePath ?? _defaultEnrollmentCodePath();
    return await _readEnrollmentCode(path) != null;
  }

  @override
  Future<void> pair({
    required int gatewayPort,
    required String password,
    bool waitForNewCode = false,
    Future<void> Function()? restartBeforeWaiting,
  }) async {
    if (gatewayPort < 1 || gatewayPort > 65535) {
      throw const HostAgentPairingException(
        'invalid_gateway_port',
        '网关端口无效，暂时无法连接本机助手。',
      );
    }
    final path = enrollmentCodePath ?? _defaultEnrollmentCodePath();
    final initialCode = await _readEnrollmentCode(path);
    if (waitForNewCode && restartBeforeWaiting != null) {
      if (initialCode == null) {
        throw const HostAgentPairingException(
          'enrollment_not_pending',
          '没有找到待配对信息。请先启动本机助手，再点一次“一键连接”。',
        );
      }
      await restartBeforeWaiting();
    }
    final code = waitForNewCode
        ? await _waitForFreshCode(path, initialCode)
        : initialCode;
    if (code == null) {
      throw const HostAgentPairingException(
        'enrollment_not_pending',
        '没有找到待配对信息。请先启动本机助手，再点一次“一键连接”。',
      );
    }

    final client = HttpClient()
      ..connectionTimeout = _pairingTimeout
      ..findProxy = ((_) => 'DIRECT');
    try {
      final loginRequest = await client
          .postUrl(
            Uri(
              scheme: 'http',
              host: InternetAddress.loopbackIPv4.address,
              port: gatewayPort,
              path: '/api/login',
            ),
          )
          .timeout(_pairingTimeout);
      loginRequest.followRedirects = false;
      loginRequest.headers.contentType = ContentType.json;
      loginRequest.write(jsonEncode(<String, String>{'password': password}));
      final loginResponse = await loginRequest.close().timeout(_pairingTimeout);
      await _readBody(loginResponse);
      if (loginResponse.statusCode < 200 || loginResponse.statusCode >= 300) {
        throw HostAgentPairingException(
          'gateway_login_failed',
          _loginMessage(loginResponse.statusCode),
        );
      }
      final sessionCookie = _sessionCookie(loginResponse.cookies);
      if (sessionCookie == null) {
        throw const HostAgentPairingException(
          'gateway_session_missing',
          '网关没有返回登录会话，请重试。',
        );
      }

      final enrollRequest = await client
          .postUrl(
            Uri(
              scheme: 'http',
              host: InternetAddress.loopbackIPv4.address,
              port: gatewayPort,
              path: '/api/hosts/enroll',
            ),
          )
          .timeout(_pairingTimeout);
      enrollRequest.followRedirects = false;
      enrollRequest.headers.contentType = ContentType.json;
      enrollRequest.headers.set(
        HttpHeaders.cookieHeader,
        '${sessionCookie.name}=${sessionCookie.value}',
      );
      enrollRequest.write(jsonEncode(<String, String>{'code': code}));
      final enrollResponse = await enrollRequest.close().timeout(
        _pairingTimeout,
      );
      final enrollBody = await _readBody(enrollResponse);
      if (enrollResponse.statusCode < 200 || enrollResponse.statusCode >= 300) {
        throw HostAgentPairingException(
          'gateway_enrollment_failed',
          _enrollmentMessage(enrollResponse.statusCode, enrollBody),
        );
      }
    } on HostAgentPairingException {
      rethrow;
    } on TimeoutException {
      throw const HostAgentPairingException(
        'gateway_timeout',
        '连接网关超时，请确认网关正在运行后重试。',
      );
    } on SocketException {
      throw const HostAgentPairingException(
        'gateway_unreachable',
        '无法连接网关，请先启动全部服务后重试。',
      );
    } on HttpException {
      throw const HostAgentPairingException(
        'gateway_unreachable',
        '无法连接网关，请先启动全部服务后重试。',
      );
    } finally {
      client.close(force: true);
    }
  }

  Future<String?> _readEnrollmentCode(String path) async {
    final file = File(path);
    if (!await file.exists()) return null;
    final code = (await file.readAsString()).trim();
    return code.isEmpty ? null : code;
  }

  Future<String?> _waitForFreshCode(String path, String? initialCode) async {
    final deadline = DateTime.now().add(const Duration(seconds: 20));
    while (DateTime.now().isBefore(deadline)) {
      final code = await _readEnrollmentCode(path);
      if (code != null && code != initialCode) return code;
      await Future<void>.delayed(const Duration(milliseconds: 300));
    }
    return null;
  }

  String _defaultEnrollmentCodePath() {
    final configured =
        Platform.environment['GPT_REMOTE_OPERATIONS_HOST_AGENT_DATA_DIR'];
    if (configured != null && configured.trim().isNotEmpty) {
      return _joinPath(configured.trim(), 'enrollment-code.txt');
    }
    final localAppData = Platform.environment['LOCALAPPDATA'];
    if (localAppData == null || localAppData.trim().isEmpty) {
      return 'enrollment-code.txt';
    }
    return _joinPath(
      _joinPath(localAppData.trim(), 'GPT Remote Operations'),
      _joinPath('host-agent-data', 'enrollment-code.txt'),
    );
  }

  String _joinPath(String left, String right) {
    final separator = Platform.pathSeparator;
    return left.endsWith(separator) ? '$left$right' : '$left$separator$right';
  }

  Cookie? _sessionCookie(List<Cookie> cookies) {
    for (final cookie in cookies) {
      if (cookie.name == 'gpt_remote_session') return cookie;
    }
    return null;
  }

  Future<String> _readBody(HttpClientResponse response) async {
    final builder = BytesBuilder();
    var total = 0;
    await for (final chunk in response) {
      total += chunk.length;
      if (total > _maximumResponseBytes) {
        throw const HostAgentPairingException(
          'gateway_response_too_large',
          '网关返回了过大的响应，请重试。',
        );
      }
      builder.add(chunk);
    }
    return utf8.decode(builder.takeBytes(), allowMalformed: true);
  }

  String _loginMessage(int statusCode) {
    if (statusCode == 401) {
      return '网页登录密码不正确，请先在服务页确认密码。';
    }
    return '网页登录失败（HTTP $statusCode），请确认网关已启动。';
  }

  String _enrollmentMessage(int statusCode, String body) {
    if (body.contains('invalid or expired')) {
      return '配对码已过期，请重启本机助手后再试。';
    }
    return '本机助手配对失败（HTTP $statusCode），请稍后重试。';
  }
}
