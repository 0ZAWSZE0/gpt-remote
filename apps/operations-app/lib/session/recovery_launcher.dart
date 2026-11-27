import 'package:flutter/services.dart';

enum SupervisorRecoveryAction { start, restart }

extension SupervisorRecoveryActionWireName on SupervisorRecoveryAction {
  String get wireName => switch (this) {
    SupervisorRecoveryAction.start => 'start',
    SupervisorRecoveryAction.restart => 'restart',
  };
}

abstract interface class SupervisorRecoveryLauncher {
  Future<void> launch(SupervisorRecoveryAction action);
}

final class MethodChannelSupervisorRecoveryLauncher
    implements SupervisorRecoveryLauncher {
  const MethodChannelSupervisorRecoveryLauncher();

  static const _channel = MethodChannel('gpt_remote/recovery');

  @override
  Future<void> launch(SupervisorRecoveryAction action) async {
    try {
      await _channel.invokeMethod<String>(
        'launch',
        'gptremote-recovery://${action.wireName}',
      );
    } on PlatformException catch (error) {
      throw SupervisorRecoveryLaunchException(
        error.code,
        error.message ?? '固定恢复入口无法启动。',
      );
    } on MissingPluginException {
      throw const SupervisorRecoveryLaunchException(
        'recovery_unavailable',
        '当前构建未包含 Supervisor 恢复入口。',
      );
    }
  }
}

final class SupervisorRecoveryLaunchException implements Exception {
  const SupervisorRecoveryLaunchException(this.code, this.message);

  final String code;
  final String message;

  @override
  String toString() => 'SupervisorRecoveryLaunchException($code, $message)';
}
