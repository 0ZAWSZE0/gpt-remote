import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'package:operations_protocol/operations_protocol.dart';

import 'supervisor_connector.dart';

abstract interface class SupervisorObservationClient {
  Stream<EventEnvelope> events({int? after});

  Future<LogPage> logs({
    required ServiceId serviceId,
    required int after,
    required int limit,
    required int maxBytes,
  });
}

typedef SupervisorObservationClientFactory =
    SupervisorObservationClient Function(ConnectedSupervisorSession session);

SupervisorObservationClient createLoopbackObservationClient(
  ConnectedSupervisorSession session,
) {
  return LoopbackSupervisorObservationClient(session);
}

final class LoopbackSupervisorObservationClient
    implements SupervisorObservationClient {
  LoopbackSupervisorObservationClient(this._session);

  static const Duration _connectionTimeout = Duration(seconds: 3);

  final ConnectedSupervisorSession _session;

  @override
  Future<LogPage> logs({
    required ServiceId serviceId,
    required int after,
    required int limit,
    required int maxBytes,
  }) async {
    final client = HttpClient();
    client.connectionTimeout = _connectionTimeout;
    client.findProxy = (_) => 'DIRECT';
    try {
      final uri = Uri(
        scheme: 'http',
        host: InternetAddress.loopbackIPv4.address,
        port: _session.port,
        path:
            '$operationsServicePathPrefix${serviceId.wireValue}'
            '$operationsServiceLogsPathSuffix',
        queryParameters: <String, String>{
          'after': '$after',
          'limit': '$limit',
          'maxBytes': '$maxBytes',
        },
      );
      final request = await client
          .openUrl('GET', uri)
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
      final response = await request.close().timeout(_connectionTimeout);
      final body = await utf8.decoder.bind(response).join();
      if (response.statusCode < 200 || response.statusCode >= 300) {
        throw FormatException(
          'Supervisor log request failed with HTTP ${response.statusCode}.',
        );
      }
      final decoded = jsonDecode(body);
      if (decoded is! Map<String, dynamic>) {
        throw const FormatException(
          'Supervisor log response must be an object.',
        );
      }
      return LogPage.fromJson(decoded);
    } finally {
      client.close(force: true);
    }
  }

  @override
  Stream<EventEnvelope> events({int? after}) async* {
    final uri = Uri(
      scheme: 'ws',
      host: InternetAddress.loopbackIPv4.address,
      port: _session.port,
      path: operationsEventsPath,
      queryParameters: after == null
          ? null
          : <String, String>{'after': '$after'},
    );
    WebSocket? socket;
    try {
      socket = await WebSocket.connect(
        uri.toString(),
        headers: <String, dynamic>{
          HttpHeaders.authorizationHeader:
              'Bearer ${_session.descriptor.token}',
          operationsProtocolMajorHeader: '$operationsProtocolMajor',
          HttpHeaders.acceptHeader: 'application/json',
          HttpHeaders.cacheControlHeader: 'no-store',
        },
      ).timeout(_connectionTimeout);

      await for (final message in socket) {
        final envelope = _decodeEnvelope(message);
        if (envelope.protocolMajor != operationsProtocolMajor ||
            int.tryParse(envelope.protocolVersion.split('.').first) !=
                operationsProtocolMajor) {
          throw const FormatException(
            'Supervisor event stream uses an incompatible protocol.',
          );
        }
        yield envelope;
      }
    } finally {
      final openSocket = socket;
      if (openSocket != null) {
        unawaited(openSocket.close(WebSocketStatus.normalClosure));
      }
    }
  }

  EventEnvelope _decodeEnvelope(Object? message) {
    final String encoded;
    if (message is String) {
      encoded = message;
    } else if (message is List<int>) {
      encoded = utf8.decode(message);
    } else {
      throw const FormatException(
        'Supervisor event stream must contain JSON text frames.',
      );
    }
    final decoded = jsonDecode(encoded);
    if (decoded is! Map<String, dynamic>) {
      throw const FormatException(
        'Supervisor event stream frame must be a JSON object.',
      );
    }
    return EventEnvelope.fromJson(decoded);
  }
}
