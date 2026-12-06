import 'dart:async';
import 'dart:convert';
import 'dart:io';
import 'dart:typed_data';

import 'package:operations_protocol/operations_protocol.dart';

import 'supervisor_connector.dart';

abstract interface class SupervisorConfigurationClient {
  Future<ServiceConfigurationState> getServiceConfiguration(
    ServiceId serviceId,
  );

  Future<ServiceConfigurationState> saveGatewayConfiguration(
    GatewayConfiguration configuration,
  );

  Future<ServiceConfigurationState> saveHostAgentConfiguration(
    HostAgentConfiguration configuration,
  );

  Future<GlobalSettingsState> getGlobalSettings();

  Future<GlobalSettingsState> saveGlobalSettings(GlobalSettings settings);

  Future<GatewayPasswordStatus> getGatewayPasswordStatus();

  Future<GatewayPasswordStatus> saveGatewayPassword({
    required String newPassword,
  });

  Future<NetworkReadinessState> getLatestNetworkReadiness();

  Future<NetworkReadinessState> checkNetworkReadiness();
}

typedef SupervisorConfigurationClientFactory =
    SupervisorConfigurationClient Function(ConnectedSupervisorSession session);

SupervisorConfigurationClient createLoopbackConfigurationClient(
  ConnectedSupervisorSession session,
) {
  return LoopbackSupervisorConfigurationClient(session);
}

final class SupervisorConfigurationException implements Exception {
  const SupervisorConfigurationException({
    required this.code,
    required this.message,
    this.remediation,
    this.statusCode,
  });

  final String code;
  final String message;
  final String? remediation;
  final int? statusCode;

  @override
  String toString() {
    final status = statusCode == null ? '' : ' (HTTP $statusCode)';
    return 'SupervisorConfigurationException$status: $code: $message';
  }
}

final class LoopbackSupervisorConfigurationClient
    implements SupervisorConfigurationClient {
  LoopbackSupervisorConfigurationClient(
    this._session, {
    HttpClient Function()? httpClientFactory,
  }) : _httpClientFactory = httpClientFactory ?? HttpClient.new;

  static const Duration _connectionTimeout = Duration(seconds: 3);
  static const Duration _responseTimeout = Duration(seconds: 12);
  static const int _maximumResponseBytes = 64 * 1024;

  final ConnectedSupervisorSession _session;
  final HttpClient Function() _httpClientFactory;

  @override
  Future<ServiceConfigurationState> getServiceConfiguration(
    ServiceId serviceId,
  ) async {
    final body = await _request(
      method: 'GET',
      path:
          '$operationsServicePathPrefix${serviceId.wireValue}'
          '$operationsServiceConfigurationPathSuffix',
    );
    return ServiceConfigurationState.fromJson(body);
  }

  @override
  Future<ServiceConfigurationState> saveGatewayConfiguration(
    GatewayConfiguration configuration,
  ) async {
    final body = await _request(
      method: 'PUT',
      path:
          '${operationsServicePathPrefix}gateway'
          '$operationsServiceConfigurationPathSuffix',
      body: configuration.toJson(),
    );
    return ServiceConfigurationState.fromJson(body);
  }

  @override
  Future<ServiceConfigurationState> saveHostAgentConfiguration(
    HostAgentConfiguration configuration,
  ) async {
    final body = await _request(
      method: 'PUT',
      path:
          '${operationsServicePathPrefix}host-agent'
          '$operationsServiceConfigurationPathSuffix',
      body: configuration.toJson(),
    );
    return ServiceConfigurationState.fromJson(body);
  }

  @override
  Future<GlobalSettingsState> getGlobalSettings() async {
    final body = await _request(
      method: 'GET',
      path: operationsGlobalSettingsPath,
    );
    return GlobalSettingsState.fromJson(body);
  }

  @override
  Future<GlobalSettingsState> saveGlobalSettings(
    GlobalSettings settings,
  ) async {
    final body = await _request(
      method: 'PUT',
      path: operationsGlobalSettingsPath,
      body: settings.toJson(),
    );
    return GlobalSettingsState.fromJson(body);
  }

  @override
  Future<GatewayPasswordStatus> getGatewayPasswordStatus() async {
    final body = await _request(
      method: 'GET',
      path: operationsGatewayPasswordPath,
    );
    return GatewayPasswordStatus.fromJson(body);
  }

  @override
  Future<GatewayPasswordStatus> saveGatewayPassword({
    required String newPassword,
  }) async {
    final body = await _request(
      method: 'PUT',
      path: operationsGatewayPasswordPath,
      body: GatewayPasswordUpdateRequest(newPassword: newPassword).toJson(),
    );
    return GatewayPasswordStatus.fromJson(body);
  }

  @override
  Future<NetworkReadinessState> getLatestNetworkReadiness() async {
    final body = await _request(
      method: 'GET',
      path: operationsNetworkReadinessLatestPath,
    );
    return NetworkReadinessState.fromJson(body);
  }

  @override
  Future<NetworkReadinessState> checkNetworkReadiness() async {
    final body = await _request(
      method: 'POST',
      path: operationsNetworkReadinessCheckPath,
    );
    return NetworkReadinessState.fromJson(body);
  }

  Future<Map<String, dynamic>> _request({
    required String method,
    required String path,
    Map<String, dynamic>? body,
  }) async {
    final client = _httpClientFactory();
    client.connectionTimeout = _connectionTimeout;
    client.findProxy = (_) => 'DIRECT';
    try {
      final uri = Uri(
        scheme: 'http',
        host: InternetAddress.loopbackIPv4.address,
        port: _session.descriptor.port,
        path: path,
      );
      final request = await client
          .openUrl(method, uri)
          .timeout(_connectionTimeout);
      request.followRedirects = false;
      request.headers.set(
        HttpHeaders.authorizationHeader,
        'Bearer ${_session.descriptor.token}',
      );
      request.headers.set(
        operationsProtocolMajorHeader,
        '$operationsProtocolMajor',
      );
      request.headers.set(HttpHeaders.acceptHeader, 'application/json');
      request.headers.set(HttpHeaders.cacheControlHeader, 'no-store');
      if (body != null) {
        request.headers.contentType = ContentType.json;
        request.write(jsonEncode(body));
      }

      final response = await request.close().timeout(_responseTimeout);
      final bytes = await _readLimited(response);
      final decoded = _decodeObject(bytes);
      if (response.statusCode >= 200 && response.statusCode < 300) {
        return decoded;
      }
      final error = ApiErrorEnvelope.fromJson(decoded).error;
      throw SupervisorConfigurationException(
        code: error.code,
        message: error.message,
        remediation: error.remediation,
        statusCode: response.statusCode,
      );
    } on SupervisorConfigurationException {
      rethrow;
    } on FormatException catch (error) {
      throw SupervisorConfigurationException(
        code: 'invalid_response',
        message: 'Supervisor returned invalid configuration data: $error',
      );
    } on TimeoutException {
      throw const SupervisorConfigurationException(
        code: 'supervisor_unavailable',
        message: 'The local Supervisor configuration request timed out.',
      );
    } on SocketException catch (error) {
      throw SupervisorConfigurationException(
        code: 'supervisor_unavailable',
        message: 'The local Supervisor configuration request failed: $error',
      );
    } on HttpException catch (error) {
      throw SupervisorConfigurationException(
        code: 'supervisor_unavailable',
        message: 'The local Supervisor configuration request failed: $error',
      );
    } finally {
      client.close(force: true);
    }
  }

  Future<Uint8List> _readLimited(HttpClientResponse response) async {
    final builder = BytesBuilder(copy: false);
    var total = 0;
    await for (final chunk in response.timeout(_responseTimeout)) {
      total += chunk.length;
      if (total > _maximumResponseBytes) {
        throw const FormatException('Supervisor response is too large.');
      }
      builder.add(chunk);
    }
    return builder.takeBytes();
  }

  Map<String, dynamic> _decodeObject(Uint8List body) {
    final decoded = jsonDecode(utf8.decode(body));
    if (decoded is! Map<String, dynamic>) {
      throw const FormatException('Supervisor response must be a JSON object.');
    }
    return decoded;
  }
}
