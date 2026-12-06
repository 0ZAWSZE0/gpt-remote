import 'package:forui/forui.dart';
import 'package:material_ui/material_ui.dart';

import '../../session/host_agent_pairing_client.dart';
import '../../session/supervisor_configuration_client.dart';
import '../../session/supervisor_connector.dart';
import '../../session/supervisor_log_opener.dart';
import '../../session/supervisor_observation_client.dart';
import '../../session/supervisor_operation_client.dart';
import '../../session/supervisor_process_launcher.dart';
import '../../notifications/app_notifications.dart';
import '../../shell/window_controller.dart';
import '../../theme/app_theme.dart';
import '../services/operations_overview.dart';
import 'connection_controller.dart';

enum _SupervisorLifecycleAction { start, restart }

final class ConnectionPage extends StatefulWidget {
  const ConnectionPage({
    super.key,
    required this.connector,
    required this.observationClientFactory,
    required this.operationClientFactory,
    required this.supervisorLogOpener,
    this.configurationClientFactory = createLoopbackConfigurationClient,
    this.windowController = const MethodChannelAppWindowController(),
    this.hostAgentPairingClient = const LocalHostAgentPairingClient(),
    this.supervisorProcessLauncher =
        const MethodChannelSupervisorProcessLauncher(),
    this.onActiveTurnCountChanged,
  });

  final SupervisorConnector connector;
  final SupervisorObservationClientFactory observationClientFactory;
  final SupervisorOperationClientFactory operationClientFactory;
  final SupervisorLogOpener supervisorLogOpener;
  final SupervisorConfigurationClientFactory configurationClientFactory;
  final AppWindowController windowController;
  final HostAgentPairingClient hostAgentPairingClient;
  final SupervisorProcessLauncher supervisorProcessLauncher;
  final ValueChanged<int>? onActiveTurnCountChanged;

  @override
  State<ConnectionPage> createState() => _ConnectionPageState();
}

final class _ConnectionPageState extends State<ConnectionPage> {
  late final SupervisorConnectionController _controller;
  bool _recoveryInProgress = false;
  String? _recoveryMessage;
  bool _openingSupervisorLog = false;
  final AppNotificationCenter _notifications = AppNotificationCenter();

  @override
  void initState() {
    super.initState();
    _controller = SupervisorConnectionController(widget.connector);
    _controller.addListener(_onChanged);
    _controller.start();
  }

  void _onChanged() {
    if (mounted) setState(() {});
  }

  @override
  void dispose() {
    _controller
      ..removeListener(_onChanged)
      ..dispose();
    _notifications.dispose();
    super.dispose();
  }

  Future<void> _startSupervisor() async {
    await _runSupervisorLifecycleAction(_SupervisorLifecycleAction.start);
  }

  Future<void> _restartSupervisor() async {
    final confirmed = await showFDialog<bool>(
      context: context,
      builder: (context, style, animation) => FDialog(
        animation: animation,
        builder: (context, style) => Padding(
          padding: const EdgeInsets.all(24),
          child: Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              Text('重启 Service Supervisor？', style: style.titleTextStyle),
              const SizedBox(height: 8),
              Text(
                '将先请求当前 Service Supervisor 优雅退出（超时后强制结束进程树），再立即启动新的绑定子进程。'
                '正在执行的 Turn 可能中断。',
                style: style.bodyTextStyle,
              ),
              const SizedBox(height: 20),
              Row(
                mainAxisAlignment: MainAxisAlignment.end,
                children: [
                  FButton(
                    variant: FButtonVariant.outline,
                    mainAxisSize: MainAxisSize.min,
                    onPress: () => Navigator.of(context).pop(false),
                    child: const Text('取消'),
                  ),
                  const SizedBox(width: 8),
                  FButton(
                    key: const Key('confirm-restart-supervisor'),
                    mainAxisSize: MainAxisSize.min,
                    onPress: () => Navigator.of(context).pop(true),
                    child: const Text('确认重启'),
                  ),
                ],
              ),
            ],
          ),
        ),
      ),
    );
    if (confirmed == true) {
      await _runSupervisorLifecycleAction(_SupervisorLifecycleAction.restart);
    }
  }

  Future<void> _openSupervisorLog() async {
    if (_openingSupervisorLog) return;
    setState(() => _openingSupervisorLog = true);
    try {
      await widget.supervisorLogOpener.open();
    } on SupervisorLogOpenException catch (error) {
      if (mounted) {
        _notifications.show(
          message: '打开 Supervisor 日志失败 · ${error.code}：${error.message}',
          tone: AppNotificationTone.error,
        );
      }
    } on Object catch (error) {
      if (mounted) {
        _notifications.show(
          message: '打开 Supervisor 日志失败 · $error',
          tone: AppNotificationTone.error,
        );
      }
    } finally {
      if (mounted) setState(() => _openingSupervisorLog = false);
    }
  }

  Future<void> _runSupervisorLifecycleAction(
    _SupervisorLifecycleAction action,
  ) async {
    if (_recoveryInProgress) return;
    setState(() {
      _recoveryInProgress = true;
      _recoveryMessage = action == _SupervisorLifecycleAction.start
          ? '正在启动 Service Supervisor 子进程，并等待新会话就绪…'
          : '正在重启 Service Supervisor 子进程，并等待旧会话退出与新会话就绪…';
    });
    try {
      switch (action) {
        case _SupervisorLifecycleAction.start:
          await widget.supervisorProcessLauncher.ensureStarted();
        case _SupervisorLifecycleAction.restart:
          await widget.supervisorProcessLauncher.restartSupervisor();
      }
      for (var attempt = 0; attempt < 8; attempt++) {
        await Future<void>.delayed(const Duration(milliseconds: 250));
        if (!mounted) return;
        await _controller.refresh();
        if (_controller.connected != null) {
          if (mounted) {
            _notifications.show(
              message: 'Service Supervisor 已连接。',
              tone: AppNotificationTone.success,
            );
          }
          return;
        }
      }
      if (mounted) {
        setState(() => _recoveryMessage = null);
        _notifications.show(
          message: 'Supervisor 尚未就绪，请检查 Supervisor 日志后重试。',
          tone: AppNotificationTone.warning,
          action: AppNotificationAction(
            label: '重试',
            onPressed: () => _runSupervisorLifecycleAction(action),
          ),
        );
      }
    } on SupervisorProcessLaunchException catch (error) {
      if (mounted) {
        setState(() => _recoveryMessage = null);
        _showLifecycleFailure(
          'Service Supervisor 启动失败 · ${error.message}',
          retryAction: action,
        );
      }
    } catch (error) {
      if (mounted) {
        setState(() => _recoveryMessage = null);
        _showLifecycleFailure(
          'Service Supervisor 启动失败 · $error',
          retryAction: action,
        );
      }
    } finally {
      if (mounted) {
        setState(() => _recoveryInProgress = false);
      }
    }
  }

  void _showLifecycleFailure(
    String message, {
    required _SupervisorLifecycleAction retryAction,
  }) {
    _notifications.show(
      message: message,
      tone: AppNotificationTone.error,
      action: AppNotificationAction(
        label: '重试',
        onPressed: () => _runSupervisorLifecycleAction(retryAction),
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    final connected = _controller.connected;
    final theme = FTheme.of(context);
    final colors = theme.colors;
    final typography = theme.typography;
    return AppNotificationHost(
      center: _notifications,
      child: Scaffold(
        backgroundColor: colors.background,
        body: SafeArea(
          child: connected != null
              ? OperationsOverviewPage(
                  session: connected,
                  observationClientFactory: widget.observationClientFactory,
                  operationClientFactory: widget.operationClientFactory,
                  configurationClientFactory: widget.configurationClientFactory,
                  windowController: widget.windowController,
                  hostAgentPairingClient: widget.hostAgentPairingClient,
                  onActiveTurnCountChanged: widget.onActiveTurnCountChanged,
                )
              : LayoutBuilder(
                  builder: (context, constraints) {
                    return SingleChildScrollView(
                      padding: const EdgeInsets.all(32),
                      child: Center(
                        child: ConstrainedBox(
                          constraints: const BoxConstraints(maxWidth: 960),
                          child: Column(
                            crossAxisAlignment: CrossAxisAlignment.stretch,
                            children: [
                              Text(
                                '服务监督器连接',
                                style: typography.display.lg.copyWith(
                                  color: colors.foreground,
                                  fontWeight: FontWeight.w600,
                                ),
                              ),
                              const SizedBox(height: 8),
                              Text(
                                '检查当前 Windows Owner 会话中的本机 Service Supervisor。',
                                style: typography.body.md.copyWith(
                                  color: colors.mutedForeground,
                                ),
                              ),
                              const SizedBox(height: 24),
                              _StatusCard(
                                phase: _controller.phase,
                                disconnected: _controller.disconnected,
                                onRetry: _controller.refresh,
                                onStartSupervisor: _startSupervisor,
                                onRestartSupervisor: _restartSupervisor,
                                onOpenSupervisorLog: _openSupervisorLog,
                                recoveryInProgress: _recoveryInProgress,
                                recoveryMessage: _recoveryMessage,
                                openingSupervisorLog: _openingSupervisorLog,
                              ),
                              const SizedBox(height: 16),
                              const _LoopbackNotice(),
                            ],
                          ),
                        ),
                      ),
                    );
                  },
                ),
        ),
      ),
    );
  }
}

final class _StatusCard extends StatelessWidget {
  const _StatusCard({
    required this.phase,
    required this.disconnected,
    required this.onRetry,
    required this.onStartSupervisor,
    required this.onRestartSupervisor,
    required this.onOpenSupervisorLog,
    required this.recoveryInProgress,
    required this.recoveryMessage,
    required this.openingSupervisorLog,
  });

  final SupervisorConnectionPhase phase;
  final DisconnectedSupervisorSession? disconnected;
  final Future<void> Function() onRetry;
  final Future<void> Function() onStartSupervisor;
  final Future<void> Function() onRestartSupervisor;
  final Future<void> Function() onOpenSupervisorLog;
  final bool recoveryInProgress;
  final String? recoveryMessage;
  final bool openingSupervisorLog;

  @override
  Widget build(BuildContext context) {
    final theme = FTheme.of(context);
    final statusColors = theme.statusColors;
    final isConnected = phase == SupervisorConnectionPhase.connected;
    final isConnecting = phase == SupervisorConnectionPhase.connecting;
    final statusLabel = switch (phase) {
      SupervisorConnectionPhase.connecting => '正在连接',
      SupervisorConnectionPhase.connected => '已连接',
      SupervisorConnectionPhase.disconnected => '未连接',
    };
    final accent = isConnected
        ? statusColors.running
        : isConnecting
        ? statusColors.info
        : statusColors.stopped;

    return FCard(
      child: Padding(
        padding: const EdgeInsets.all(24),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            Semantics(
              container: true,
              liveRegion: true,
              label: '连接状态：$statusLabel',
              child: ExcludeSemantics(
                child: Row(
                  children: [
                    Icon(
                      isConnected
                          ? FLucideIcons.circleCheck
                          : isConnecting
                          ? FLucideIcons.refreshCw
                          : FLucideIcons.circleAlert,
                      color: accent,
                      size: 32,
                    ),
                    const SizedBox(width: 14),
                    Text(
                      statusLabel,
                      style: theme.typography.display.md.copyWith(
                        color: accent,
                        fontWeight: FontWeight.w700,
                      ),
                    ),
                  ],
                ),
              ),
            ),
            const SizedBox(height: 20),
            if (isConnecting)
              const _ConnectingContent()
            else if (disconnected != null)
              _DisconnectedContent(
                failure: disconnected!.failure,
                onRetry: onRetry,
                onStartSupervisor: onStartSupervisor,
                onRestartSupervisor: onRestartSupervisor,
                onOpenSupervisorLog: onOpenSupervisorLog,
                recoveryInProgress: recoveryInProgress,
                recoveryMessage: recoveryMessage,
                openingSupervisorLog: openingSupervisorLog,
              ),
          ],
        ),
      ),
    );
  }
}

final class _ConnectingContent extends StatelessWidget {
  const _ConnectingContent();

  @override
  Widget build(BuildContext context) {
    final theme = FTheme.of(context);
    return Row(
      children: [
        const FCircularProgress(size: FCircularProgressSizeVariant.md),
        const SizedBox(width: 12),
        Text(
          '正在读取会话文件并完成本机鉴权…',
          style: theme.typography.body.md.copyWith(
            color: theme.colors.foreground,
          ),
        ),
      ],
    );
  }
}

final class _DisconnectedContent extends StatelessWidget {
  const _DisconnectedContent({
    required this.failure,
    required this.onRetry,
    required this.onStartSupervisor,
    required this.onRestartSupervisor,
    required this.onOpenSupervisorLog,
    required this.recoveryInProgress,
    required this.recoveryMessage,
    required this.openingSupervisorLog,
  });

  final ConnectionFailure failure;
  final Future<void> Function() onRetry;
  final Future<void> Function() onStartSupervisor;
  final Future<void> Function() onRestartSupervisor;
  final Future<void> Function() onOpenSupervisorLog;
  final bool recoveryInProgress;
  final String? recoveryMessage;
  final bool openingSupervisorLog;

  @override
  Widget build(BuildContext context) {
    final theme = FTheme.of(context);
    final colors = theme.colors;
    final typography = theme.typography;
    final message = _failureMessage(failure.kind);
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Text(
          message.title,
          style: typography.display.sm.copyWith(
            color: colors.foreground,
            fontWeight: FontWeight.w600,
          ),
        ),
        const SizedBox(height: 8),
        Text(
          message.remediation,
          style: typography.body.md.copyWith(color: colors.foreground),
        ),
        if (recoveryMessage != null) ...[
          const SizedBox(height: 14),
          _RecoveryMessage(
            message: recoveryMessage!,
            inProgress: recoveryInProgress,
          ),
        ],
        const SizedBox(height: 20),
        Text(
          '会话文件',
          style: typography.body.sm.copyWith(
            color: colors.foreground,
            fontWeight: FontWeight.w600,
          ),
        ),
        const SizedBox(height: 6),
        SelectableText(
          failure.descriptorPath,
          style: typography.body.sm.copyWith(color: colors.mutedForeground),
        ),
        const SizedBox(height: 20),
        Wrap(
          alignment: WrapAlignment.end,
          spacing: 12,
          runSpacing: 12,
          children: [
            FButton(
              key: const Key('open-supervisor-log'),
              variant: FButtonVariant.outline,
              mainAxisSize: MainAxisSize.min,
              onPress: openingSupervisorLog ? null : onOpenSupervisorLog,
              prefix: openingSupervisorLog
                  ? const FCircularProgress(
                      size: FCircularProgressSizeVariant.sm,
                    )
                  : const Icon(FLucideIcons.fileText),
              child: const Text('打开 Supervisor 日志'),
            ),
            FButton(
              key: const Key('restart-supervisor'),
              variant: FButtonVariant.outline,
              mainAxisSize: MainAxisSize.min,
              onPress: recoveryInProgress ? null : onRestartSupervisor,
              prefix: const Icon(FLucideIcons.rotateCcw),
              child: const Text('重启 Supervisor'),
            ),
            if (failure.kind == ConnectionFailureKind.descriptorMissing ||
                failure.kind == ConnectionFailureKind.unavailable)
              FButton(
                key: const Key('start-supervisor'),
                variant: FButtonVariant.primary,
                mainAxisSize: MainAxisSize.min,
                onPress: recoveryInProgress ? null : onStartSupervisor,
                prefix: const Icon(FLucideIcons.play),
                child: const Text('启动 Supervisor'),
              ),
            FButton(
              key: const Key('retry-connection'),
              variant: FButtonVariant.ghost,
              mainAxisSize: MainAxisSize.min,
              onPress: recoveryInProgress ? null : onRetry,
              prefix: const Icon(FLucideIcons.refreshCw),
              child: const Text('重试'),
            ),
          ],
        ),
      ],
    );
  }
}

final class _RecoveryMessage extends StatelessWidget {
  const _RecoveryMessage({required this.message, required this.inProgress});

  final String message;
  final bool inProgress;

  @override
  Widget build(BuildContext context) {
    return Semantics(
      liveRegion: true,
      label: message,
      child: FAlert(
        liveRegion: false,
        icon: inProgress
            ? const FCircularProgress(size: FCircularProgressSizeVariant.sm)
            : const Icon(FLucideIcons.info),
        title: Text(message),
      ),
    );
  }
}

final class _LoopbackNotice extends StatelessWidget {
  const _LoopbackNotice();

  @override
  Widget build(BuildContext context) {
    return const FAlert(
      icon: Icon(FLucideIcons.network),
      title: Text(
        '本应用只连接 127.0.0.1，不经过 LAN 或系统代理。'
        'Service Supervisor 不可用时请从 Windows 开始菜单启动它，然后重试。',
      ),
    );
  }
}

({String title, String remediation}) _failureMessage(
  ConnectionFailureKind kind,
) {
  return switch (kind) {
    ConnectionFailureKind.descriptorMissing => (
      title: '尚未发现 Service Supervisor。',
      remediation: '请从 Windows 开始菜单启动 Service Supervisor，然后重试。',
    ),
    ConnectionFailureKind.descriptorInvalid => (
      title: 'Supervisor 会话文件无效。',
      remediation: '关闭当前会话文件对应的进程，重新启动 Service Supervisor，然后重试。',
    ),
    ConnectionFailureKind.protocolIncompatible => (
      title: '协议版本不兼容。',
      remediation: '请安装版本一致的 Operations App 与 Service Supervisor。',
    ),
    ConnectionFailureKind.staleSession => (
      title: 'Supervisor 会话已经过期。',
      remediation: '旧的会话不会被继续使用。请重启 Service Supervisor，然后重试。',
    ),
    ConnectionFailureKind.unauthorized => (
      title: 'Supervisor 会话凭据无效。',
      remediation: '请重启 Service Supervisor 以生成新的当前用户会话凭据，然后重试。',
    ),
    ConnectionFailureKind.unavailable => (
      title: '无法连接本机 Service Supervisor。',
      remediation: '请确认 Service Supervisor 正在当前 Windows Owner 会话中运行，然后重试。',
    ),
    ConnectionFailureKind.invalidResponse => (
      title: 'Supervisor 返回了无效响应。',
      remediation:
          '请检查 Supervisor 日志，并安装版本一致的 Operations App 与 Service Supervisor。',
    ),
  };
}
