import 'package:flutter/services.dart';

typedef WindowCloseRequestHandler = Future<bool> Function();

abstract interface class AppWindowController {
  Future<void> beginDrag();

  Future<void> minimize();

  Future<void> toggleMaximize();

  Future<void> close();

  Future<void> openWebUi({required int port});

  void setCloseRequestHandler(WindowCloseRequestHandler? handler);
}

final class MethodChannelAppWindowController implements AppWindowController {
  const MethodChannelAppWindowController();

  static const MethodChannel _channel = MethodChannel('gpt_remote/window');

  @override
  Future<void> beginDrag() => _channel.invokeMethod<void>('beginDrag');

  @override
  Future<void> close() => _channel.invokeMethod<void>('close');

  @override
  Future<void> minimize() => _channel.invokeMethod<void>('minimize');

  @override
  Future<void> openWebUi({required int port}) =>
      _channel.invokeMethod<void>('openWebUi', <String, Object>{'port': port});

  @override
  Future<void> toggleMaximize() =>
      _channel.invokeMethod<void>('toggleMaximize');

  @override
  void setCloseRequestHandler(WindowCloseRequestHandler? handler) {
    if (handler == null) {
      _channel.setMethodCallHandler(null);
      return;
    }
    _channel.setMethodCallHandler((call) async {
      if (call.method == 'onCloseRequested') {
        return handler();
      }
      return null;
    });
  }
}
