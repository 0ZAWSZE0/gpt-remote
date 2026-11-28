import 'dart:async';
import 'dart:convert';
import 'dart:io';
import 'dart:typed_data';

import 'package:operations_protocol/operations_protocol.dart';

import 'supervisor_connector.dart';

abstract interface class SupervisorOperationClient {
  Future<ServiceOperation> submit({
    required ServiceId serviceId,
    required OperationAction action,
    required String clientOperationId,
    String? confirmation,
  });

  Future<ServiceOperation> submitStack({
    required OperationAction action,
    required String clientOperationId,
    String? confirmation,
  });

  Future<ServiceOperation> choose({
    required String operationId,
    required StackChoice choice,
    required String confirmation,
  });

  Future<ServiceOperation> getOperation(String operationId);

  Future<ServiceOperation> cancel(String operationId);

  Future<ServiceEventPage> serviceEvents({
    required ServiceId serviceId,
    int after = 0,
    int limit = 50,
    EventSeverity? severity,
    FailureCategory? failureCategory,
    ServiceEventKind? kind,
    String? operationId,
  });

  Future<AuditEntryPage> auditEntries({
    required ServiceId serviceId,
    int after = 0,
    int limit = 50,
    AuditSeverity? severity,
    AuditOutcome? outcome,
    OperationAction? action,
    String? operationId,
  });
}

typedef SupervisorOperationClientFactory = SupervisorOperationClient Function(
  ConnectedSupervisorSession session,
);

SupervisorOperationClient createLoopbackOperationClient(
  ConnectedSupervisorSession session,
) {
  return LoopbackSupervisorOperationClient(session);
}

final class SupervisorOperationException implements Exception {
  const SupervisorOperationException({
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
    return 'SupervisorOperationException$status: $code: $message';
  }
}

final class LoopbackSupervisorOperationClient
    implements SupervisorOperationClient {
  LoopbackSupervisorOperationClient(
    this._session, {
    HttpClient Function()? httpClientFactory,
  }) : _httpClientFactory = httpClientFactory ?? HttpClient.new;

  static const Duration _connectionTimeout = Duration(seconds: 3);
  static const int _maximumResponseBytes = 512 * 1024;

  final ConnectedSupervisorSession _session;
  final HttpClient Function() _httpClientFactory;

  @override
  Future<ServiceOperation> submit({
    required ServiceId serviceId,
    required OperationAction action,
    required String clientOperationId,
    String? confirmation,
  }) {
    return _requestObject(
      method: 'POST',
      path: '$operationsServicePathPrefix${serviceId.wireValue}/operations',
      body: <String, dynamic>{
        'clientOperationId': clientOperationId,
        'action': action.wireValue,
        'confirmation': confirmation,
      },
    ).then(ServiceOperation.fromJson);
  }

  @override
  Future<ServiceOperation> submitStack({
    required OperationAction action,
    required String clientOperationId,
    String? confirmation,
  }) {
    return _requestObject(
      method: 'POST',
      path: '/v1/stack/operations',
      body: <String, dynamic>{
        'clientOperationId': clientOperationId,
        'action': action.wireValue,
        'confirmation': confirmation,
      },
    ).then(ServiceOperation.fromJson);
  }

  @override
  Future<ServiceOperation> choose({
    required String operationId,
    required StackChoice choice,
    required String confirmation,
  }) {
    return _requestObject(
      method: 'POST',
      path: '$operationsOperationPathPrefix$operationId/choice',
      body: <String, dynamic>{
        'choice': choice.wireValue,
        'confirmation': confirmation,
      },
    ).then(ServiceOperation.fromJson);
  }

  @override
  Future<ServiceOperation> getOperation(String operationId) {
    return _requestObject(
      method: 'GET',
      path: '$operationsOperationPathPrefix$operationId',
    ).then(ServiceOperation.fromJson);
  }

  @override
  Future<ServiceOperation> cancel(String operationId) {
    return _requestObject(
      method: 'POST',
      path: '$operationsOperationPathPrefix$operationId/cancel',
      body: const <String, dynamic>{},
    ).then(ServiceOperation.fromJson);
  }

  @override
  Future<ServiceEventPage> serviceEvents({
    required ServiceId serviceId,
    int after = 0,
    int limit = 50,
    EventSeverity? severity,
    FailureCategory? failureCategory,
    ServiceEventKind? kind,
    String? operationId,
  }) {
    return _requestObject(
      method: 'GET',
      path:
          '$operationsServicePathPrefix${serviceId.wireValue}$operationsServiceEventsPathSuffix',
      queryParameters: <String, String>{
        'after': '$after',
        'limit': '$limit',
        'severity': ?severity?.wireValue,
        'failureCategory': ?failureCategory?.wireValue,
        'kind': ?kind?.wireValue,
        'operationId': ?operationId,
      },
    ).then(ServiceEventPage.fromJson);
  }

  @override
  Future<AuditEntryPage> auditEntries({
    required ServiceId serviceId,
    int after = 0,
    int limit = 50,
    AuditSeverity? severity,
    AuditOutcome? outcome,
    OperationAction? action,
    String? operationId,
  }) {
    return _requestObject(
      method: 'GET',
      path:
          '$operationsServicePathPrefix${serviceId.wireValue}$operationsServiceAuditPathSuffix',
      queryParameters: <String, String>{
        'after': '$after',
        'limit': '$limit',
        'severity': ?severity?.wireValue,
        'outcome': ?outcome?.wireValue,
        'action': ?action?.wireValue,
        'operationId': ?operationId,
      },
    ).then(AuditEntryPage.fromJson);
  }

  Future<Map<String, dynamic>> _requestObject({
    required String method,
    required String path,
    Map<String, dynamic>? body,
    Map<String, String>? queryParameters,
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
        queryParameters: queryParameters,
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

      final response = await request.close().timeout(_connectionTimeout);
      final bytes = await _readLimited(response);
      final decoded = _decodeObject(bytes);
      if (response.statusCode >= 200 && response.statusCode < 300) {
        return decoded;
      }
      final error = ApiErrorEnvelope.fromJson(decoded).error;
      throw SupervisorOperationException(
        code: error.code,
        message: error.message,
        remediation: error.remediation,
        statusCode: response.statusCode,
      );
    } on SupervisorOperationException {
      rethrow;
    } on FormatException catch (error) {
      throw SupervisorOperationException(
        code: 'invalid_response',
        message: 'Supervisor returned an invalid response: $error',
      );
    } on TimeoutException {
      throw const SupervisorOperationException(
        code: 'supervisor_unavailable',
        message: 'The local Supervisor operation request timed out.',
      );
    } on SocketException catch (error) {
      throw SupervisorOperationException(
        code: 'supervisor_unavailable',
        message: 'The local Supervisor operation request failed: $error',
      );
    } on HttpException catch (error) {
      throw SupervisorOperationException(
        code: 'supervisor_unavailable',
        message: 'The local Supervisor operation request failed: $error',
      );
    } finally {
      client.close(force: true);
    }
  }

  Future<Uint8List> _readLimited(HttpClientResponse response) async {
    final builder = BytesBuilder(copy: false);
    var total = 0;
    await for (final chunk in response.timeout(_connectionTimeout)) {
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
