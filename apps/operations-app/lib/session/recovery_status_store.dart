import 'dart:convert';
import 'dart:io';

enum SupervisorRecoveryStatusState { succeeded, failed }

final class SupervisorRecoveryStatus {
  const SupervisorRecoveryStatus({
    required this.action,
    required this.state,
    required this.code,
    required this.message,
    required this.updatedAt,
    this.instanceId,
  });

  final String action;
  final SupervisorRecoveryStatusState state;
  final String code;
  final String message;
  final DateTime updatedAt;
  final String? instanceId;

  bool get isFailure => state == SupervisorRecoveryStatusState.failed;
}

abstract interface class SupervisorRecoveryStatusReader {
  Future<SupervisorRecoveryStatus?> read();
}

final class RecoveryStatusStore implements SupervisorRecoveryStatusReader {
  RecoveryStatusStore({required this.statusPath});

  factory RecoveryStatusStore.forCurrentUser() {
    final localAppData = Platform.environment['LOCALAPPDATA'];
    if (localAppData == null || localAppData.trim().isEmpty) {
      throw const RecoveryStatusReadException(
        'LOCALAPPDATA is not available for the current Owner.',
      );
    }
    return RecoveryStatusStore(
      statusPath: [
        localAppData,
        'GPT Remote Operations',
        'run',
        'supervisor-recovery-status.json',
      ].join(Platform.pathSeparator),
    );
  }

  static RecoveryStatusStore? forCurrentUserIfAvailable() {
    try {
      return RecoveryStatusStore.forCurrentUser();
    } on RecoveryStatusReadException {
      return null;
    }
  }

  static const int _maximumStatusBytes = 16 * 1024;

  final String statusPath;

  @override
  Future<SupervisorRecoveryStatus?> read() async {
    final file = File(statusPath);
    try {
      if (!await file.exists()) return null;
      final length = await file.length();
      if (length <= 0 || length > _maximumStatusBytes) return null;
      final decoded = jsonDecode(await file.readAsString());
      if (decoded is! Map<String, dynamic>) return null;
      final action = decoded['action'];
      final state = decoded['state'];
      final code = decoded['code'];
      final message = decoded['message'];
      final updatedAt = DateTime.tryParse(
        decoded['updatedAt'] as String? ?? '',
      );
      if (action is! String ||
          state is! String ||
          code is! String ||
          message is! String ||
          updatedAt == null) {
        return null;
      }
      final parsedState = switch (state) {
        'succeeded' => SupervisorRecoveryStatusState.succeeded,
        'failed' => SupervisorRecoveryStatusState.failed,
        _ => null,
      };
      if (parsedState == null) return null;
      return SupervisorRecoveryStatus(
        action: action,
        state: parsedState,
        code: code,
        message: message,
        updatedAt: updatedAt,
        instanceId: decoded['instanceId'] as String?,
      );
    } on FileSystemException {
      return null;
    } on FormatException {
      return null;
    } on TypeError {
      return null;
    }
  }
}

final class RecoveryStatusReadException implements Exception {
  const RecoveryStatusReadException(this.message);

  final String message;

  @override
  String toString() => 'RecoveryStatusReadException($message)';
}
