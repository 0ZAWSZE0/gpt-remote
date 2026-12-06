import 'dart:async';

import 'package:flutter/foundation.dart';
import 'package:forui/forui.dart';
import 'package:material_ui/material_ui.dart';

import 'features/connection/connection_page.dart';
import 'features/services/service_confirmation_dialogs.dart';
import 'shell/desktop_title_bar.dart';
import 'shell/window_controller.dart';
import 'theme/app_theme.dart';
import 'session/host_agent_pairing_client.dart';
import 'session/supervisor_configuration_client.dart';
import 'session/supervisor_connector.dart';
import 'session/supervisor_log_opener.dart';
import 'session/supervisor_observation_client.dart';
import 'session/supervisor_operation_client.dart';
import 'session/supervisor_process_launcher.dart';

final class OperationsApp extends StatefulWidget {
  const OperationsApp({
    super.key,
    required this.connector,
    this.observationClientFactory = createLoopbackObservationClient,
    this.operationClientFactory = createLoopbackOperationClient,
    this.supervisorLogOpener = const MethodChannelSupervisorLogOpener(),
    this.configurationClientFactory = createLoopbackConfigurationClient,
    this.themeMode = ThemeMode.system,
    this.windowController = const MethodChannelAppWindowController(),
    this.hostAgentPairingClient = const LocalHostAgentPairingClient(),
    this.supervisorProcessLauncher =
        const MethodChannelSupervisorProcessLauncher(),
  });

  final SupervisorConnector connector;
  final SupervisorObservationClientFactory observationClientFactory;
  final SupervisorOperationClientFactory operationClientFactory;
  final SupervisorLogOpener supervisorLogOpener;
  final SupervisorConfigurationClientFactory configurationClientFactory;
  final ThemeMode themeMode;
  final AppWindowController windowController;
  final HostAgentPairingClient hostAgentPairingClient;
  final SupervisorProcessLauncher supervisorProcessLauncher;

  @override
  State<OperationsApp> createState() => _OperationsAppState();
}

final class _OperationsAppState extends State<OperationsApp> {
  final GlobalKey<NavigatorState> _navigatorKey = GlobalKey<NavigatorState>();
  final ValueNotifier<int> _activeTurnCount = ValueNotifier<int>(0);

  @override
  void dispose() {
    _activeTurnCount.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    return MaterialApp(
      navigatorKey: _navigatorKey,
      title: 'GPT 远程控制',
      debugShowCheckedModeBanner: false,
      themeMode: widget.themeMode,
      locale: const Locale('zh', 'CN'),
      supportedLocales: const [Locale('zh', 'CN'), Locale('en')],
      localizationsDelegates: const <LocalizationsDelegate<dynamic>>[
        FLocalizations.delegate,
        ...GlobalMaterialLocalizations.delegates,
      ],
      theme: AppTheme.build(Brightness.light),
      darkTheme: AppTheme.build(Brightness.dark),
      builder: (context, child) => FTheme(
        data: AppTheme.buildForui(Theme.of(context).brightness),
        child: _DesktopWindowFrame(
          controller: widget.windowController,
          supervisorProcessLauncher: widget.supervisorProcessLauncher,
          navigatorKey: _navigatorKey,
          activeTurnCount: _activeTurnCount,
          child: child ?? const SizedBox.shrink(),
        ),
      ),
      home: ConnectionPage(
        connector: widget.connector,
        observationClientFactory: widget.observationClientFactory,
        operationClientFactory: widget.operationClientFactory,
        supervisorLogOpener: widget.supervisorLogOpener,
        configurationClientFactory: widget.configurationClientFactory,
        windowController: widget.windowController,
        hostAgentPairingClient: widget.hostAgentPairingClient,
        supervisorProcessLauncher: widget.supervisorProcessLauncher,
        onActiveTurnCountChanged: (count) => _activeTurnCount.value = count,
      ),
    );
  }
}

final class _DesktopWindowFrame extends StatefulWidget {
  const _DesktopWindowFrame({
    required this.controller,
    required this.supervisorProcessLauncher,
    required this.navigatorKey,
    required this.activeTurnCount,
    required this.child,
  });

  final AppWindowController controller;
  final SupervisorProcessLauncher supervisorProcessLauncher;
  final GlobalKey<NavigatorState> navigatorKey;
  final ValueListenable<int> activeTurnCount;
  final Widget child;

  @override
  State<_DesktopWindowFrame> createState() => _DesktopWindowFrameState();
}

final class _DesktopWindowFrameState extends State<_DesktopWindowFrame> {
  bool _isClosing = false;
  bool _confirmingClose = false;

  @override
  void initState() {
    super.initState();
    widget.controller.setCloseRequestHandler(_handleCloseRequested);
  }

  @override
  void didUpdateWidget(covariant _DesktopWindowFrame oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.controller != widget.controller) {
      oldWidget.controller.setCloseRequestHandler(null);
      widget.controller.setCloseRequestHandler(_handleCloseRequested);
    }
  }

  @override
  void dispose() {
    widget.controller.setCloseRequestHandler(null);
    super.dispose();
  }

  Future<bool> _confirmCloseIfNeeded() async {
    final activeTurns = widget.activeTurnCount.value;
    if (activeTurns <= 0) {
      return true;
    }
    final dialogContext = widget.navigatorKey.currentContext;
    if (dialogContext == null) {
      return true;
    }
    _confirmingClose = true;
    try {
      final confirmed = await showFDialog<bool>(
        context: dialogContext,
        builder: (context, style, animation) =>
            ActiveTurnCloseConfirmationDialog(
              activeTurnCount: activeTurns,
              animation: animation,
            ),
      );
      return confirmed == true;
    } finally {
      _confirmingClose = false;
    }
  }

  Future<bool> _handleCloseRequested() async {
    if (_isClosing) {
      return true;
    }
    if (_confirmingClose) {
      return false;
    }
    final shouldClose = await _confirmCloseIfNeeded();
    if (!shouldClose || !mounted) {
      return false;
    }
    setState(() {
      _isClosing = true;
    });
    unawaited(widget.supervisorProcessLauncher.shutdownSupervisorAndExit());
    return true;
  }

  @override
  Widget build(BuildContext context) {
    final colors = FTheme.of(context).colors;
    return ColoredBox(
      key: const Key('desktop-window-frame'),
      color: colors.background,
      child: Column(
        children: <Widget>[
          DesktopTitleBar(controller: widget.controller, closing: _isClosing),
          Expanded(
            child: Stack(
              children: <Widget>[
                AbsorbPointer(absorbing: _isClosing, child: widget.child),
                if (_isClosing)
                  Positioned.fill(
                    key: const Key('closing-services-overlay'),
                    child: ColoredBox(
                      color: colors.background.withValues(alpha: 0.86),
                      child: Center(
                        child: Container(
                          padding: const EdgeInsets.symmetric(
                            horizontal: 28,
                            vertical: 22,
                          ),
                          decoration: BoxDecoration(
                            color: colors.card,
                            borderRadius: BorderRadius.circular(12),
                            border: Border.all(color: colors.border),
                          ),
                          child: Row(
                            mainAxisSize: MainAxisSize.min,
                            children: <Widget>[
                              SizedBox(
                                width: 18,
                                height: 18,
                                child: CircularProgressIndicator(
                                  strokeWidth: 2.2,
                                  color: colors.primary,
                                ),
                              ),
                              const SizedBox(width: 14),
                              Text(
                                '正在关闭服务...',
                                style: Theme.of(context).textTheme.bodyMedium
                                    ?.copyWith(
                                      color: colors.foreground,
                                      fontWeight: FontWeight.w500,
                                    ),
                              ),
                            ],
                          ),
                        ),
                      ),
                    ),
                  ),
              ],
            ),
          ),
        ],
      ),
    );
  }
}
