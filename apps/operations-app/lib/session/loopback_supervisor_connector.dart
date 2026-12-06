import 'dart:async';
import 'dart:convert';
import 'dart:io';
import 'dart:typed_data';

import 'package:operations_protocol/operations_protocol.dart';

import 'session_descriptor_store.dart';
import 'supervisor_connector.dart';
import 'supervisor_process_launcher.dart';

final class LoopbackSupervisorConnector implements SupervisorConnector {
  factory LoopbackSupervisorConnector(
    SessionDescriptorStore descriptorStore, {
    HttpClient Function()? httpClientFactory,
    SupervisorProcessLauncher? processLauncher,
    Duration startupWaitTimeout = const Duration(seconds: 5),
    Duration startupPollInterval = const Duration(milliseconds: 150),
  }) => LoopbackSupervisorConnector._(
    descriptorStore,
    httpClientFactory ?? HttpClient.new,
    processLauncher,
    startupWaitTimeout,
    startupPollInterval,
  );

  LoopbackSupervisorConnector._(
    this._descriptorStore,
    this._httpClientFactory,
    this._processLauncher,
    this._startupWaitTimeout,
    this._startupPollInterval,
  );

  static const Duration _connectionTimeout = Duration(seconds: 3);
  static const int _maximumResponseBytes = 64 * 1024;

  final SessionDescriptorStore _descriptorStore;
  final HttpClient Function() _httpClientFactory;
  final SupervisorProcessLauncher? _processLauncher;
  final Duration _startupWaitTimeout;
  final Duration _startupPollInterval;

  @override
  Future<SupervisorConnectionResult> connect() async {
    final path = _descriptorStore.descriptorPath;
    if (_processLauncher != null) {
      try {
        await _processLauncher.ensureStarted();
      } on SupervisorProcessLaunchException {
        return DisconnectedSupervisorSession(
          failure: ConnectionFailure(
            kind: ConnectionFailureKind.unavailable,
            descriptorPath: path,
          ),
        );
      }

      final deadline = DateTime.now().add(_startupWaitTimeout);
      while (true) {
        final result = await _connectOnce(path);
        if (result is ConnectedSupervisorSession) {
          return result;
        }
        final failure = (result as DisconnectedSupervisorSession).failure;
        final retryable =
            failure.kind == ConnectionFailureKind.descriptorMissing ||
            failure.kind == ConnectionFailureKind.descriptorInvalid ||
            failure.kind == ConnectionFailureKind.unavailable ||
            failure.kind == ConnectionFailureKind.staleSession;
        if (!retryable || !DateTime.now().isBefore(deadline)) {
          return result;
        }
        await Future<void>.delayed(_startupPollInterval);
      }
    }
    return _connectOnce(path);
  }

  Future<SupervisorConnectionResult> _connectOnce(String path) async {
    SessionDescriptor descriptor;
    try {
      descriptor = await _descriptorStore.read();
    } on DescriptorReadException catch (error) {
      return DisconnectedSupervisorSession(
        failure: ConnectionFailure(
          kind: switch (error.failure) {
            DescriptorReadFailure.missing =>
              ConnectionFailureKind.descriptorMissing,
            DescriptorReadFailure.invalid =>
              ConnectionFailureKind.descriptorInvalid,
            DescriptorReadFailure.protocolIncompatible =>
              ConnectionFailureKind.protocolIncompatible,
          },
          descriptorPath: path,
        ),
      );
    }

    final client = _httpClientFactory();
    client.connectionTimeout = _connectionTimeout;
    client.findProxy = (_) => 'DIRECT';

    try {
      final response = await _requestSession(client, descriptor);
      final body = await _readLimited(response);
      final decoded = _decodeObject(body);

      if (response.statusCode == HttpStatus.unauthorized ||
          response.statusCode == HttpStatus.forbidden) {
        return DisconnectedSupervisorSession(
          failure: ConnectionFailure(
            kind: ConnectionFailureKind.unauthorized,
            descriptorPath: path,
            httpStatus: response.statusCode,
          ),
        );
      }
      if (response.statusCode == HttpStatus.upgradeRequired ||
          _errorCode(decoded) == 'protocol_incompatible') {
        return DisconnectedSupervisorSession(
          failure: ConnectionFailure(
            kind: ConnectionFailureKind.protocolIncompatible,
            descriptorPath: path,
            httpStatus: response.statusCode,
          ),
        );
      }
      if (response.statusCode != HttpStatus.ok) {
        return DisconnectedSupervisorSession(
          failure: ConnectionFailure(
            kind: ConnectionFailureKind.invalidResponse,
            descriptorPath: path,
            httpStatus: response.statusCode,
          ),
        );
      }

      final handshake = SessionHandshake.fromJson(decoded);
      if (!_protocolMajorIsCompatible(handshake)) {
        return DisconnectedSupervisorSession(
          failure: ConnectionFailure(
            kind: ConnectionFailureKind.protocolIncompatible,
            descriptorPath: path,
            httpStatus: response.statusCode,
          ),
        );
      }
      if (handshake.instanceId != descriptor.instanceId ||
          handshake.pid != descriptor.pid ||
          handshake.startedAt != descriptor.startedAt) {
        return DisconnectedSupervisorSession(
          failure: ConnectionFailure(
            kind: ConnectionFailureKind.staleSession,
            descriptorPath: path,
            httpStatus: response.statusCode,
          ),
        );
      }

      return ConnectedSupervisorSession(
        handshake: handshake,
        descriptor: descriptor,
        descriptorPath: path,
      );
    } on FormatException {
      return DisconnectedSupervisorSession(
        failure: ConnectionFailure(
          kind: ConnectionFailureKind.invalidResponse,
          descriptorPath: path,
        ),
      );
    } on TimeoutException {
      return DisconnectedSupervisorSession(
        failure: ConnectionFailure(
          kind: ConnectionFailureKind.unavailable,
          descriptorPath: path,
        ),
      );
    } on SocketException {
      return DisconnectedSupervisorSession(
        failure: ConnectionFailure(
          kind: ConnectionFailureKind.unavailable,
          descriptorPath: path,
        ),
      );
    } on HttpException {
      return DisconnectedSupervisorSession(
        failure: ConnectionFailure(
          kind: ConnectionFailureKind.unavailable,
          descriptorPath: path,
        ),
      );
    } finally {
      client.close(force: true);
    }
  }

  Future<HttpClientResponse> _requestSession(
    HttpClient client,
    SessionDescriptor descriptor,
  ) async {
    final uri = Uri(
      scheme: 'http',
      host: InternetAddress.loopbackIPv4.address,
      port: descriptor.port,
      path: operationsSessionPath,
    );
    final request = await client.getUrl(uri).timeout(_connectionTimeout);
    request.followRedirects = false;
    request.headers.set(
      HttpHeaders.authorizationHeader,
      'Bearer ${descriptor.token}',
    );
    if (request.headers.value(operationsProtocolMajorHeader) == null) {
      request.headers.set(
        operationsProtocolMajorHeader,
        '$operationsProtocolMajor',
      );
    }
    request.headers.set(HttpHeaders.acceptHeader, 'application/json');
    request.headers.set(HttpHeaders.cacheControlHeader, 'no-store');
    return request.close().timeout(_connectionTimeout);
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

  bool _protocolMajorIsCompatible(SessionHandshake handshake) {
    final majorVersion = int.tryParse(
      handshake.protocolVersion.split('.').first,
    );
    return handshake.protocolMajor == operationsProtocolMajor &&
        majorVersion == operationsProtocolMajor;
  }

  String? _errorCode(Map<String, dynamic> body) {
    final error = body['error'];
    if (error is Map<String, dynamic>) {
      final code = error['code'];
      if (code is String) return code;
    }
    return null;
  }
}
