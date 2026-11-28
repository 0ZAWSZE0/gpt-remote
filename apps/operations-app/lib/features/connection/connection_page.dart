import 'dart:io';

import 'package:material_ui/material_ui.dart';

import '../../session/supervisor_configuration_client.dart';
import '../../session/supervisor_connector.dart';
import '../../session/supervisor_log_opener.dart';
import '../../session/recovery_launcher.dart';
import '../../session/recovery_status_store.dart';
import '../../session/supervisor_observation_client.dart';
import '../../session/supervisor_operation_client.dart';
import '../services/operations_overview.dart';
import 'connection_controller.dart';

final class ConnectionPage extends StatefulWidget {
  const ConnectionPage({
    super.key,
    required this.connector,
    required this.observationClientFactory,
    required this.operationClientFactory,
    required this.recoveryLauncher,
    required this.supervisorLogOpener,
    this.recoveryStatusReader,
    this.configurationClientFactory = createLoopbackConfigurationClient,
  });

  final SupervisorConnector connector;
  final SupervisorObservationClientFactory observationClientFactory;
  final SupervisorOperationClientFactory operationClientFactory;
  final SupervisorRecoveryLauncher recoveryLauncher;
  final SupervisorLogOpener supervisorLogOpener;
  final SupervisorRecoveryStatusReader? recoveryStatusReader;
  final SupervisorConfigurationClientFactory configurationClientFactory;

  @override
  State<ConnectionPage> createState() => _ConnectionPageState();
}

final class _ConnectionPageState extends State<ConnectionPage> {
  late final SupervisorConnectionController _controller;
  late final SupervisorRecoveryStatusReader? _recoveryStatusReader;
  bool _recoveryInProgress = false;
  String? _recoveryMessage;
  bool _openingSupervisorLog = false;
  String? _supervisorLogError;

  @override
  void initState() {
    super.initState();
    _recoveryStatusReader =
        widget.recoveryStatusReader ??
        (RecoveryStatusStore.forCurrentUserIfAvailable());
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
    super.dispose();
  }

  Future<void> _startSupervisor() async {
    await _launchRecovery(SupervisorRecoveryAction.start);
  }

  Future<void> _restartSupervisor() async {
    final confirmed = await showDialog<bool>(
      context: context,
      builder: (context) => AlertDialog(
        title: const Text('重启 Service Supervisor？'),
        content: const Text(
          '恢复入口会先请求当前 Supervisor 优雅退出，再通过当前用户登录任务启动新会话。'
          '正在执行的 Turn 可能中断；无法退出的 Supervisor 不会被隐式强制结束。',
        ),
        actions: [
          TextButton(
            onPressed: () => Navigator.of(context).pop(false),
            child: const Text('取消'),
          ),
          FilledButton(
            key: const Key('confirm-restart-supervisor'),
            onPressed: () => Navigator.of(context).pop(true),
            child: const Text('确认重启'),
          ),
        ],
      ),
    );
    if (confirmed == true) {
      await _launchRecovery(SupervisorRecoveryAction.restart);
    }
  }

  Future<void> _openSupervisorLog() async {
    if (_openingSupervisorLog) return;
    setState(() {
      _openingSupervisorLog = true;
      _supervisorLogError = null;
    });
    try {
      await widget.supervisorLogOpener.open();
    } on SupervisorLogOpenException catch (error) {
      if (mounted) {
        setState(() => _supervisorLogError = '${error.code}：${error.message}');
      }
    } on Object catch (error) {
      if (mounted) {
        setState(() => _supervisorLogError = 'Supervisor 日志打开失败：$error');
      }
    } finally {
      if (mounted) setState(() => _openingSupervisorLog = false);
    }
  }

  Future<void> _launchRecovery(SupervisorRecoveryAction action) async {
    if (_recoveryInProgress) return;
    setState(() {
      _recoveryInProgress = true;
      _recoveryMessage = action == SupervisorRecoveryAction.start
          ? '已请求启动 Service Supervisor，正在等待新会话…'
          : '已请求重启 Service Supervisor，正在等待旧会话退出和新会话就绪…';
    });
    final startedAt = DateTime.now();
    try {
      await widget.recoveryLauncher.launch(action);
      for (var attempt = 0; attempt < 8; attempt++) {
        await Future<void>.delayed(const Duration(milliseconds: 250));
        if (!mounted) return;
        final status = await _readFreshStatus(action, startedAt);
        if (status?.isFailure == true) {
          setState(() {
            _recoveryMessage = '恢复失败：${status!.message}';
          });
          return;
        }
        await _controller.refresh();
        if (_controller.connected != null) return;
      }
      if (mounted) {
        setState(() {
          _recoveryMessage = '恢复入口已启动，但 Supervisor 尚未就绪。请检查登录任务和恢复状态后重试。';
        });
      }
    } on SupervisorRecoveryLaunchException catch (error) {
      if (mounted) {
        setState(() {
          _recoveryMessage = '恢复入口不可用：${error.message}';
        });
      }
    } catch (error) {
      if (mounted) {
        setState(() {
          _recoveryMessage = '恢复入口启动失败：$error';
        });
      }
    } finally {
      if (mounted) {
        setState(() => _recoveryInProgress = false);
      }
    }
  }

  Future<SupervisorRecoveryStatus?> _readFreshStatus(
    SupervisorRecoveryAction action,
    DateTime startedAt,
  ) async {
    final reader = _recoveryStatusReader;
    if (reader == null) return null;
    final SupervisorRecoveryStatus? status;
    try {
      status = await reader.read().timeout(
        const Duration(milliseconds: 100),
        onTimeout: () => null,
      );
    } on FileSystemException {
      return null;
    }
    if (status == null ||
        status.action != action.wireName ||
        status.updatedAt.isBefore(
          startedAt.subtract(const Duration(seconds: 1)),
        )) {
      return null;
    }
    return status;
  }

  @override
  Widget build(BuildContext context) {
    final connected = _controller.connected;
    return Scaffold(
      appBar: AppBar(
        title: const Text('GPT Remote Operations'),
        centerTitle: false,
      ),
      body: SafeArea(
        child: connected != null
            ? OperationsOverviewPage(
                session: connected,
                observationClientFactory: widget.observationClientFactory,
                operationClientFactory: widget.operationClientFactory,
                configurationClientFactory: widget.configurationClientFactory,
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
                              style: Theme.of(context).textTheme.headlineMedium,
                            ),
                            const SizedBox(height: 8),
                            Text(
                              '检查当前 Windows Owner 会话中的本机 Service Supervisor。',
                              style: Theme.of(context).textTheme.bodyLarge
                                  ?.copyWith(
                                    color: Theme.of(context)
                                        .colorScheme
                                        .onSurfaceVariant,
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
                              supervisorLogError: _supervisorLogError,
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
    required this.supervisorLogError,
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
  final String? supervisorLogError;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final isConnected = phase == SupervisorConnectionPhase.connected;
    final isConnecting = phase == SupervisorConnectionPhase.connecting;
    final statusLabel = switch (phase) {
      SupervisorConnectionPhase.connecting => '正在连接',
      SupervisorConnectionPhase.connected => '已连接',
      SupervisorConnectionPhase.disconnected => '未连接',
    };
    final accent = isConnected
        ? const Color(0xFF16784A)
        : isConnecting
        ? scheme.primary
        : scheme.error;

    return Card(
      elevation: 0,
      color: scheme.surfaceContainerLow,
      shape: RoundedRectangleBorder(
        borderRadius: BorderRadius.circular(20),
        side: BorderSide(color: scheme.outlineVariant),
      ),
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
                          ? Icons.check_circle_outline
                          : isConnecting
                          ? Icons.sync
                          : Icons.error_outline,
                      color: accent,
                      size: 36,
                    ),
                    const SizedBox(width: 14),
                    Text(
                      statusLabel,
                      style: Theme.of(context).textTheme.headlineSmall
                          ?.copyWith(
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
                supervisorLogError: supervisorLogError,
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
    return const Row(
      children: [
        SizedBox.square(
          dimension: 20,
          child: CircularProgressIndicator(strokeWidth: 2.5),
        ),
        SizedBox(width: 12),
        Text('正在读取会话文件并完成本机鉴权…'),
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
    required this.supervisorLogError,
  });

  final ConnectionFailure failure;
  final Future<void> Function() onRetry;
  final Future<void> Function() onStartSupervisor;
  final Future<void> Function() onRestartSupervisor;
  final Future<void> Function() onOpenSupervisorLog;
  final bool recoveryInProgress;
  final String? recoveryMessage;
  final bool openingSupervisorLog;
  final String? supervisorLogError;

  @override
  Widget build(BuildContext context) {
    final message = _failureMessage(failure.kind);
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Text(message.title, style: Theme.of(context).textTheme.titleLarge),
        const SizedBox(height: 8),
        Text(message.remediation),
        if (recoveryMessage != null) ...[
          const SizedBox(height: 14),
          _RecoveryMessage(
            message: recoveryMessage!,
            inProgress: recoveryInProgress,
          ),
        ],
        const SizedBox(height: 20),
        Text('会话文件', style: Theme.of(context).textTheme.labelLarge),
        const SizedBox(height: 6),
        SelectableText(
          failure.descriptorPath,
          style: Theme.of(context).textTheme.bodySmall
              ?.copyWith(color: Theme.of(context).colorScheme.onSurfaceVariant),
        ),
        if (supervisorLogError != null) ...[
          const SizedBox(height: 10),
          Text(
            supervisorLogError!,
            key: const Key('supervisor-log-error'),
            style: TextStyle(color: Theme.of(context).colorScheme.error),
          ),
        ],
        const SizedBox(height: 20),
        Wrap(
          alignment: WrapAlignment.end,
          spacing: 12,
          runSpacing: 12,
          children: [
            OutlinedButton.icon(
              key: const Key('open-supervisor-log'),
              onPressed: openingSupervisorLog ? null : onOpenSupervisorLog,
              icon: openingSupervisorLog
                  ? const SizedBox.square(
                      dimension: 16,
                      child: CircularProgressIndicator(strokeWidth: 2),
                    )
                  : const Icon(Icons.description_outlined),
              label: const Text('打开 Supervisor 日志'),
            ),
            OutlinedButton.icon(
              key: const Key('restart-supervisor'),
              onPressed: recoveryInProgress ? null : onRestartSupervisor,
              icon: const Icon(Icons.restart_alt),
              label: const Text('重启 Supervisor'),
            ),
            if (failure.kind == ConnectionFailureKind.descriptorMissing ||
                failure.kind == ConnectionFailureKind.unavailable)
              FilledButton.icon(
                key: const Key('start-supervisor'),
                onPressed: recoveryInProgress ? null : onStartSupervisor,
                icon: const Icon(Icons.play_arrow),
                label: const Text('启动 Supervisor'),
              ),
            TextButton.icon(
              key: const Key('retry-connection'),
              onPressed: recoveryInProgress ? null : onRetry,
              icon: const Icon(Icons.refresh),
              label: const Text('重试'),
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
      child: Container(
        padding: const EdgeInsets.all(12),
        decoration: BoxDecoration(
          color: Theme.of(context).colorScheme.secondaryContainer,
          borderRadius: BorderRadius.circular(12),
        ),
        child: Row(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            if (inProgress) ...[
              const SizedBox.square(
                dimension: 18,
                child: CircularProgressIndicator(strokeWidth: 2),
              ),
              const SizedBox(width: 10),
            ] else ...[
              const Icon(Icons.info_outline, size: 20),
              const SizedBox(width: 10),
            ],
            Expanded(child: Text(message)),
          ],
        ),
      ),
    );
  }
}

final class _LoopbackNotice extends StatelessWidget {
  const _LoopbackNotice();

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    return Container(
      padding: const EdgeInsets.all(16),
      decoration: BoxDecoration(
        color: scheme.secondaryContainer.withValues(alpha: 0.45),
        borderRadius: BorderRadius.circular(16),
      ),
      child: Row(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Icon(Icons.lan_outlined, color: scheme.onSecondaryContainer),
          const SizedBox(width: 12),
          const Expanded(
            child: Text(
              '本应用只连接 127.0.0.1，不经过 LAN 或系统代理。'
              'Service Supervisor 不可用时请从 Windows 开始菜单启动它，然后重试。',
            ),
          ),
        ],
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
