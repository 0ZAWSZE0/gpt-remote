import 'dart:async';

import 'package:flutter/foundation.dart';

import '../../session/supervisor_connector.dart';

enum SupervisorConnectionPhase { connecting, connected, disconnected }

final class SupervisorConnectionController extends ChangeNotifier {
  SupervisorConnectionController(this._connector);

  final SupervisorConnector _connector;

  SupervisorConnectionPhase _phase = SupervisorConnectionPhase.connecting;
  SupervisorConnectionResult? _result;
  int _generation = 0;
  bool _disposed = false;

  SupervisorConnectionPhase get phase => _phase;
  ConnectedSupervisorSession? get connected =>
      _result is ConnectedSupervisorSession
      ? _result as ConnectedSupervisorSession
      : null;
  DisconnectedSupervisorSession? get disconnected =>
      _result is DisconnectedSupervisorSession
      ? _result as DisconnectedSupervisorSession
      : null;

  void start() {
    unawaited(refresh());
  }

  Future<void> refresh() async {
    final generation = ++_generation;
    _phase = SupervisorConnectionPhase.connecting;
    _result = null;
    _notify();

    final result = await _connector.connect();
    if (_disposed || generation != _generation) return;

    _result = result;
    _phase = switch (result) {
      ConnectedSupervisorSession() => SupervisorConnectionPhase.connected,
      DisconnectedSupervisorSession() => SupervisorConnectionPhase.disconnected,
    };
    _notify();
  }

  void _notify() {
    if (!_disposed) notifyListeners();
  }

  @override
  void dispose() {
    _disposed = true;
    super.dispose();
  }
}
