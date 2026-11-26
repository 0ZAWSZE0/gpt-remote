import 'dart:convert';
import 'dart:io';

import 'package:operations_protocol/operations_protocol.dart';

enum DescriptorReadFailure { missing, invalid, protocolIncompatible }

final class DescriptorReadException implements Exception {
  const DescriptorReadException(this.failure, this.message);

  final DescriptorReadFailure failure;
  final String message;

  @override
  String toString() => 'DescriptorReadException($failure, $message)';
}

final class SessionDescriptorStore {
  SessionDescriptorStore({required this.descriptorPath});

  factory SessionDescriptorStore.forCurrentUser() {
    final localAppData = Platform.environment['LOCALAPPDATA'];
    if (localAppData == null || localAppData.trim().isEmpty) {
      throw const DescriptorReadException(
        DescriptorReadFailure.missing,
        'LOCALAPPDATA is not available for the current Owner.',
      );
    }

    return SessionDescriptorStore(
      descriptorPath: [
        localAppData,
        'GPT Remote Operations',
        'run',
        'supervisor-session.json',
      ].join(Platform.pathSeparator),
    );
  }

  static const int _maximumDescriptorBytes = 16 * 1024;
  static final RegExp _uuidPattern = RegExp(
    r'^[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[1-5][0-9a-fA-F]{3}-[89abAB][0-9a-fA-F]{3}-[0-9a-fA-F]{12}$',
  );

  final String descriptorPath;

  Future<SessionDescriptor> read() async {
    final entityType = await FileSystemEntity.type(
      descriptorPath,
      followLinks: false,
    );
    if (entityType == FileSystemEntityType.notFound) {
      throw const DescriptorReadException(
        DescriptorReadFailure.missing,
        'Supervisor session descriptor was not found.',
      );
    }
    if (entityType != FileSystemEntityType.file) {
      throw const DescriptorReadException(
        DescriptorReadFailure.invalid,
        'Supervisor session descriptor is not a regular file.',
      );
    }

    final file = File(descriptorPath);
    try {
      final length = await file.length();
      if (length <= 0 || length > _maximumDescriptorBytes) {
        throw const DescriptorReadException(
          DescriptorReadFailure.invalid,
          'Supervisor session descriptor has an invalid size.',
        );
      }

      final decoded = jsonDecode(await file.readAsString());
      if (decoded is! Map<String, dynamic>) {
        throw const DescriptorReadException(
          DescriptorReadFailure.invalid,
          'Supervisor session descriptor must be a JSON object.',
        );
      }

      final descriptor = SessionDescriptor.fromJson(decoded);
      _validate(descriptor);
      return descriptor;
    } on DescriptorReadException {
      rethrow;
    } on FileSystemException {
      throw const DescriptorReadException(
        DescriptorReadFailure.invalid,
        'Supervisor session descriptor could not be read.',
      );
    } on FormatException {
      throw const DescriptorReadException(
        DescriptorReadFailure.invalid,
        'Supervisor session descriptor is malformed.',
      );
    }
  }

  void _validate(SessionDescriptor descriptor) {
    final majorVersion = int.tryParse(
      descriptor.protocolVersion.split('.').first,
    );
    if (descriptor.protocolMajor != operationsProtocolMajor ||
        majorVersion != operationsProtocolMajor) {
      throw const DescriptorReadException(
        DescriptorReadFailure.protocolIncompatible,
        'Supervisor session descriptor uses an unsupported protocol major.',
      );
    }
    if (!_uuidPattern.hasMatch(descriptor.instanceId)) {
      throw const DescriptorReadException(
        DescriptorReadFailure.invalid,
        'Supervisor session instance identity is invalid.',
      );
    }
    if (descriptor.pid <= 0 ||
        descriptor.port <= 0 ||
        descriptor.port > 65535) {
      throw const DescriptorReadException(
        DescriptorReadFailure.invalid,
        'Supervisor session process or port is invalid.',
      );
    }
    if (descriptor.token.length < 32) {
      throw const DescriptorReadException(
        DescriptorReadFailure.invalid,
        'Supervisor session token is invalid.',
      );
    }
    if (DateTime.tryParse(descriptor.startedAt) == null) {
      throw const DescriptorReadException(
        DescriptorReadFailure.invalid,
        'Supervisor session start time is invalid.',
      );
    }
  }
}
