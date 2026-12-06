import 'package:flutter/services.dart';

/// Ensures the bound Service Supervisor child process is running under the
/// Operations App lifecycle.
abstract interface class SupervisorProcessLauncher {
  Future<void> ensureStarted();

  Future<void> restartSupervisor();

  Future<void> shutdownSupervisorAndExit();
}

final class MethodChannelSupervisorProcessLauncher
    implements SupervisorProcessLauncher {
  const MethodChannelSupervisorProcessLauncher();

  static const _channel = MethodChannel('gpt_remote/supervisor_process');

  @override
  Future<void> ensureStarted() => _invokeAction(
    'ensureStarted',
    fallbackMessage: 'Service Supervisor 进程无法启动。',
  );

  @override
  Future<void> restartSupervisor() => _invokeAction(
    'restartSupervisor',
    fallbackMessage: 'Service Supervisor 进程无法重启。',
  );

  Future<void> _invokeAction(
    String method, {
    required String fallbackMessage,
  }) async {
    try {
      await _channel.invokeMethod<Object?>(method);
    } on PlatformException catch (error) {
      throw SupervisorProcessLaunchException(
        error.code,
        error.message ?? fallbackMessage,
      );
    } on MissingPluginException {
      throw const SupervisorProcessLaunchException(
        'supervisor_process_unavailable',
        '当前构建未包含 Service Supervisor 进程托管能力。',
      );
    }
  }

  @override
  Future<void> shutdownSupervisorAndExit() async {
    try {
      await _channel.invokeMethod<Object?>('shutdownSupervisorAndExit');
    } on MissingPluginException {
      // Headless or widget-test builds without the native runner channel.
    } on PlatformException {
      // Allow the window close sequence to complete even if native reports an error.
    }
  }
}

final class SupervisorProcessLaunchException implements Exception {
  const SupervisorProcessLaunchException(this.code, this.message);

  final String code;
  final String message;

  @override
  String toString() => 'SupervisorProcessLaunchException($code, $message)';
}
