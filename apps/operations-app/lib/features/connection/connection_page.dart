import 'package:material_ui/material_ui.dart';

import '../../session/supervisor_configuration_client.dart';
import '../../session/supervisor_connector.dart';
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
    this.configurationClientFactory = createLoopbackConfigurationClient,
  });

  final SupervisorConnector connector;
  final SupervisorObservationClientFactory observationClientFactory;
  final SupervisorOperationClientFactory operationClientFactory;
  final SupervisorConfigurationClientFactory configurationClientFactory;

  @override
  State<ConnectionPage> createState() => _ConnectionPageState();
}

final class _ConnectionPageState extends State<ConnectionPage> {
  late final SupervisorConnectionController _controller;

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
    super.dispose();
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
  });

  final SupervisorConnectionPhase phase;
  final DisconnectedSupervisorSession? disconnected;
  final Future<void> Function() onRetry;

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
  const _DisconnectedContent({required this.failure, required this.onRetry});

  final ConnectionFailure failure;
  final Future<void> Function() onRetry;

  @override
  Widget build(BuildContext context) {
    final message = _failureMessage(failure.kind);
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Text(message.title, style: Theme.of(context).textTheme.titleLarge),
        const SizedBox(height: 8),
        Text(message.remediation),
        const SizedBox(height: 20),
        Text('会话文件', style: Theme.of(context).textTheme.labelLarge),
        const SizedBox(height: 6),
        SelectableText(
          failure.descriptorPath,
          style: Theme.of(context).textTheme.bodySmall
              ?.copyWith(color: Theme.of(context).colorScheme.onSurfaceVariant),
        ),
        const SizedBox(height: 20),
        Align(
          alignment: Alignment.centerRight,
          child: FilledButton.icon(
            key: const Key('retry-connection'),
            onPressed: onRetry,
            icon: const Icon(Icons.refresh),
            label: const Text('重试'),
          ),
        ),
      ],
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
