import 'package:operations_protocol/operations_protocol.dart';

sealed class SupervisorConnectionResult {
  const SupervisorConnectionResult();
}

final class ConnectedSupervisorSession extends SupervisorConnectionResult {
  const ConnectedSupervisorSession({
    required this.handshake,
    required this.descriptor,
    required this.descriptorPath,
  });

  final SessionHandshake handshake;
  final SessionDescriptor descriptor;
  final String descriptorPath;

  int get port => descriptor.port;
}

final class DisconnectedSupervisorSession extends SupervisorConnectionResult {
  const DisconnectedSupervisorSession({required this.failure});

  final ConnectionFailure failure;
}

enum ConnectionFailureKind {
  descriptorMissing,
  descriptorInvalid,
  protocolIncompatible,
  staleSession,
  unauthorized,
  unavailable,
  invalidResponse,
}

final class ConnectionFailure {
  const ConnectionFailure({
    required this.kind,
    required this.descriptorPath,
    this.httpStatus,
  });

  final ConnectionFailureKind kind;
  final String descriptorPath;
  final int? httpStatus;
}

abstract interface class SupervisorConnector {
  Future<SupervisorConnectionResult> connect();
}
