import 'package:flutter/services.dart';

abstract interface class SupervisorLogOpener {
  Future<void> open();
}

final class MethodChannelSupervisorLogOpener implements SupervisorLogOpener {
  const MethodChannelSupervisorLogOpener();

  static const _channel = MethodChannel('gpt_remote/recovery');

  @override
  Future<void> open() async {
    try {
      await _channel.invokeMethod<String>('openSupervisorLog');
    } on PlatformException catch (error) {
      throw SupervisorLogOpenException(
        error.code,
        error.message ?? 'Supervisor 日志无法打开。',
      );
    } on MissingPluginException {
      throw const SupervisorLogOpenException(
        'log_opener_unavailable',
        '当前构建未包含固定的 Supervisor 日志打开入口。',
      );
    }
  }
}

final class SupervisorLogOpenException implements Exception {
  const SupervisorLogOpenException(this.code, this.message);

  final String code;
  final String message;

  @override
  String toString() => 'SupervisorLogOpenException($code, $message)';
}
