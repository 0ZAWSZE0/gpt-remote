import 'package:material_ui/material_ui.dart';
import 'package:operations_protocol/operations_protocol.dart';

import '../../session/supervisor_connector.dart';
import '../../session/supervisor_observation_client.dart';
import 'service_tree_controller.dart';

final class OperationsOverviewPage extends StatefulWidget {
  const OperationsOverviewPage({
    super.key,
    required this.session,
    required this.observationClientFactory,
  });

  final ConnectedSupervisorSession session;
  final SupervisorObservationClientFactory observationClientFactory;

  @override
  State<OperationsOverviewPage> createState() => _OperationsOverviewPageState();
}

final class _OperationsOverviewPageState extends State<OperationsOverviewPage> {
  late final ServiceTreeController _controller;

  @override
  void initState() {
    super.initState();
    _controller =
        ServiceTreeController(
            session: widget.session,
            clientFactory: widget.observationClientFactory,
          )
          ..addListener(_onChanged)
          ..start();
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
    final snapshot = _controller.snapshot;
    if (snapshot == null) {
      if (_controller.phase == ServiceTreePhase.failed) {
        return _ObservationFailure(
          message: _controller.error ?? '无法读取服务树。',
          onRetry: _controller.retry,
        );
      }
      return const Center(
        child: Column(
          mainAxisSize: MainAxisSize.min,
          children: <Widget>[
            CircularProgressIndicator(),
            SizedBox(height: 16),
            Text('正在加载服务树…'),
          ],
        ),
      );
    }

    return Column(
      children: <Widget>[
        if (_controller.phase == ServiceTreePhase.failed)
          _StreamFailureBanner(onRetry: _controller.retry),
        Expanded(child: ServiceOverview(snapshot: snapshot)),
      ],
    );
  }
}

final class _ObservationFailure extends StatelessWidget {
  const _ObservationFailure({required this.message, required this.onRetry});

  final String message;
  final VoidCallback onRetry;

  @override
  Widget build(BuildContext context) {
    return Center(
      child: ConstrainedBox(
        constraints: const BoxConstraints(maxWidth: 560),
        child: Card(
          child: Padding(
            padding: const EdgeInsets.all(24),
            child: Column(
              mainAxisSize: MainAxisSize.min,
              children: <Widget>[
                Icon(
                  Icons.cloud_off_outlined,
                  size: 40,
                  color: Theme.of(context).colorScheme.error,
                ),
                const SizedBox(height: 12),
                Text(
                  '服务树观察流不可用',
                  style: Theme.of(context).textTheme.titleLarge,
                ),
                const SizedBox(height: 8),
                SelectableText(message, textAlign: TextAlign.center),
                const SizedBox(height: 20),
                FilledButton.icon(
                  onPressed: onRetry,
                  icon: const Icon(Icons.refresh),
                  label: const Text('重新订阅'),
                ),
              ],
            ),
          ),
        ),
      ),
    );
  }
}

final class _StreamFailureBanner extends StatelessWidget {
  const _StreamFailureBanner({required this.onRetry});

  final VoidCallback onRetry;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    return Container(
      width: double.infinity,
      color: scheme.errorContainer,
      padding: const EdgeInsets.symmetric(horizontal: 20, vertical: 12),
      child: Row(
        children: <Widget>[
          Icon(Icons.portable_wifi_off, color: scheme.onErrorContainer),
          const SizedBox(width: 12),
          Expanded(
            child: Text(
              '实时更新已中断，当前显示最后一次快照。',
              style: TextStyle(color: scheme.onErrorContainer),
            ),
          ),
          TextButton(onPressed: onRetry, child: const Text('重新订阅')),
        ],
      ),
    );
  }
}

final class ServiceOverview extends StatelessWidget {
  const ServiceOverview({super.key, required this.snapshot});

  final ServiceTreeSnapshot snapshot;

  @override
  Widget build(BuildContext context) {
    final roots =
        snapshot.services
            .where((service) => service.parentServiceId == null)
            .toList(growable: false)
          ..sort(_compareServices);
    return SingleChildScrollView(
      padding: const EdgeInsets.all(32),
      child: Center(
        child: ConstrainedBox(
          constraints: const BoxConstraints(maxWidth: 1180),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: <Widget>[
              Row(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: <Widget>[
                  Expanded(
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: <Widget>[
                        Text(
                          '服务树',
                          style: Theme.of(context).textTheme.headlineMedium,
                        ),
                        const SizedBox(height: 6),
                        Text(
                          '独立观察进程生命周期与健康探测证据；只读模式。',
                          style: Theme.of(context).textTheme.bodyLarge
                              ?.copyWith(
                                color: Theme.of(context)
                                    .colorScheme
                                    .onSurfaceVariant,
                              ),
                        ),
                      ],
                    ),
                  ),
                  _StackSummaryChip(summary: snapshot.summary),
                ],
              ),
              const SizedBox(height: 24),
              if (roots.isEmpty)
                const Card(
                  child: Padding(
                    padding: EdgeInsets.all(24),
                    child: Text('尚未注册 Managed Service。'),
                  ),
                )
              else
                for (final root in roots)
                  _ServiceNode(
                    service: root,
                    allServices: snapshot.services,
                    depth: 0,
                  ),
            ],
          ),
        ),
      ),
    );
  }
}

final class _ServiceNode extends StatelessWidget {
  const _ServiceNode({
    required this.service,
    required this.allServices,
    required this.depth,
  });

  final ServiceObservation service;
  final List<ServiceObservation> allServices;
  final int depth;

  @override
  Widget build(BuildContext context) {
    final children =
        allServices
            .where(
              (candidate) => candidate.parentServiceId == service.serviceId,
            )
            .toList(growable: false)
          ..sort(_compareServices);
    final presentation = _ServicePresentation.forObservation(service);
    return Padding(
      padding: EdgeInsets.only(left: depth * 32.0, bottom: 12),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: <Widget>[
          _ServiceCard(
            service: service,
            presentation: presentation,
            depth: depth,
          ),
          for (final child in children)
            Padding(
              padding: const EdgeInsets.only(left: 20, top: 8),
              child: _ServiceNode(
                service: child,
                allServices: allServices,
                depth: depth + 1,
              ),
            ),
        ],
      ),
    );
  }
}

final class _ServiceCard extends StatelessWidget {
  const _ServiceCard({
    required this.service,
    required this.presentation,
    required this.depth,
  });

  final ServiceObservation service;
  final _ServicePresentation presentation;
  final int depth;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final serviceName = _serviceName(service.serviceId);
    final semantics = <String>[
      serviceName,
      '生命周期状态：${service.lifecycleState.wireValue}',
      '健康状态：${service.healthState.wireValue}',
      '期望状态：${service.desiredState.wireValue}',
      if (service.gatewayConnectivity != null)
        'Gateway 连接：${service.gatewayConnectivity!.wireValue}',
      if (service.initializationState != null)
        '初始化状态：${service.initializationState!.wireValue}',
      if (service.failureCategory != null)
        '失败分类：${service.failureCategory!.wireValue}',
      if (service.instanceKind != null) '实例：${service.instanceKind!.wireValue}',
    ].join('，');

    return Semantics(
      container: true,
      excludeSemantics: true,
      label: semantics,
      child: Card(
        elevation: 0,
        color: scheme.surfaceContainerLow,
        shape: RoundedRectangleBorder(
          borderRadius: BorderRadius.circular(18),
          side: BorderSide(color: presentation.color.withValues(alpha: 0.45)),
        ),
        child: Padding(
          padding: const EdgeInsets.all(20),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: <Widget>[
              Row(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: <Widget>[
                  if (depth > 0) ...<Widget>[
                    Padding(
                      padding: const EdgeInsets.only(top: 8),
                      child: Icon(
                        Icons.subdirectory_arrow_right,
                        size: 20,
                        color: scheme.onSurfaceVariant,
                      ),
                    ),
                    const SizedBox(width: 10),
                  ],
                  Tooltip(
                    message: presentation.label,
                    child: Icon(
                      presentation.icon,
                      key: Key(
                        'health-indicator-${service.serviceId.wireValue}',
                      ),
                      color: presentation.color,
                      size: 34,
                    ),
                  ),
                  const SizedBox(width: 14),
                  Expanded(
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: <Widget>[
                        Text(
                          serviceName,
                          style: Theme.of(context).textTheme.titleLarge,
                        ),
                        const SizedBox(height: 4),
                        Text(
                          presentation.label,
                          style: Theme.of(context).textTheme.bodyMedium
                              ?.copyWith(
                                color: presentation.color,
                                fontWeight: FontWeight.w600,
                              ),
                        ),
                      ],
                    ),
                  ),
                  const Chip(
                    avatar: Icon(Icons.visibility_outlined, size: 16),
                    label: Text('只读观察'),
                  ),
                ],
              ),
              const SizedBox(height: 18),
              Wrap(
                spacing: 12,
                runSpacing: 12,
                children: <Widget>[
                  _StateTile(
                    label: '运行状态',
                    value: service.lifecycleState.wireValue,
                  ),
                  _StateTile(
                    label: '健康状态',
                    value: service.healthState.wireValue,
                    accent: presentation.color,
                  ),
                  _StateTile(
                    label: '期望状态',
                    value: service.desiredState.wireValue,
                  ),
                  if (service.gatewayConnectivity != null)
                    _StateTile(
                      label: 'Gateway 连接',
                      value: service.gatewayConnectivity!.wireValue,
                      accent: _connectivityColor(
                        Theme.of(context),
                        service.gatewayConnectivity!,
                      ),
                    ),
                  if (service.initializationState != null)
                    _StateTile(
                      label: '初始化状态',
                      value: service.initializationState!.wireValue,
                    ),
                  _StateTile(
                    label: '实例',
                    value: service.instanceKind?.wireValue ?? 'none',
                  ),
                ],
              ),
              const SizedBox(height: 16),
              _EvidenceRow(service: service),
            ],
          ),
        ),
      ),
    );
  }
}

final class _StateTile extends StatelessWidget {
  const _StateTile({required this.label, required this.value, this.accent});

  final String label;
  final String value;
  final Color? accent;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    return Container(
      constraints: const BoxConstraints(minWidth: 150),
      padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 10),
      decoration: BoxDecoration(
        color: scheme.surfaceContainerHighest.withValues(alpha: 0.55),
        borderRadius: BorderRadius.circular(12),
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: <Widget>[
          Text(
            label,
            style: Theme.of(context).textTheme.labelMedium
                ?.copyWith(color: scheme.onSurfaceVariant),
          ),
          const SizedBox(height: 3),
          Text(
            value,
            style: Theme.of(context).textTheme.bodyLarge
                ?.copyWith(color: accent, fontWeight: FontWeight.w600),
          ),
        ],
      ),
    );
  }
}

final class _EvidenceRow extends StatelessWidget {
  const _EvidenceRow({required this.service});

  final ServiceObservation service;

  @override
  Widget build(BuildContext context) {
    final evidence = service.healthEvidence;
    final failure = service.failureCategory?.wireValue ?? 'none';
    final evidenceText = evidence == null
        ? '尚未收到健康探测结果'
        : '最近探测 ${evidence.checkedAt} · '
              '连续成功 ${evidence.consecutiveSuccesses} · '
              '连续失败 ${evidence.consecutiveFailures}';
    return LayoutBuilder(
      builder: (context, constraints) {
        final evidenceWidget = Text(
          evidenceText,
          style: Theme.of(context).textTheme.bodySmall
              ?.copyWith(color: Theme.of(context).colorScheme.onSurfaceVariant),
        );
        final failureWidget = Text(
          '失败分类：$failure',
          style: Theme.of(context).textTheme.bodySmall,
        );
        if (constraints.maxWidth < 620) {
          return Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: <Widget>[
              evidenceWidget,
              const SizedBox(height: 6),
              failureWidget,
            ],
          );
        }
        return Row(
          children: <Widget>[
            Expanded(child: evidenceWidget),
            const SizedBox(width: 16),
            failureWidget,
          ],
        );
      },
    );
  }
}

final class _StackSummaryChip extends StatelessWidget {
  const _StackSummaryChip({required this.summary});

  final StackSummary summary;

  @override
  Widget build(BuildContext context) {
    final (label, color, icon) = switch (summary) {
      StackSummary.healthy => (
        '整体健康',
        const Color(0xFF16784A),
        Icons.check_circle_outline,
      ),
      StackSummary.unhealthy => (
        '整体异常',
        Theme.of(context).colorScheme.error,
        Icons.error_outline,
      ),
      StackSummary.stopped => (
        '整体已停止',
        const Color(0xFF5F6368),
        Icons.stop_circle_outlined,
      ),
      StackSummary.degraded => (
        '部分降级',
        const Color(0xFF9A6700),
        Icons.warning_amber,
      ),
      StackSummary.unknown => (
        '证据未知',
        const Color(0xFF9A6700),
        Icons.help_outline,
      ),
    };
    return Chip(
      avatar: Icon(icon, color: color, size: 18),
      label: Text('$label · ${summary.wireValue}'),
      side: BorderSide(color: color.withValues(alpha: 0.5)),
    );
  }
}

enum _ServicePresentation {
  healthy,
  unhealthy,
  stopped,
  unknown;

  factory _ServicePresentation.forObservation(ServiceObservation service) {
    if (service.lifecycleState == LifecycleState.stopped &&
        service.desiredState == DesiredState.stopped) {
      return _ServicePresentation.stopped;
    }
    if (service.lifecycleState == LifecycleState.failed ||
        service.healthState == HealthState.unhealthy) {
      return _ServicePresentation.unhealthy;
    }
    if (service.healthState == HealthState.unknown) {
      return _ServicePresentation.unknown;
    }
    return _ServicePresentation.healthy;
  }

  String get label => switch (this) {
    _ServicePresentation.healthy => '健康',
    _ServicePresentation.unhealthy => '不健康',
    _ServicePresentation.stopped => '已停止',
    _ServicePresentation.unknown => '状态未知',
  };

  IconData get icon => switch (this) {
    _ServicePresentation.healthy => Icons.check_circle_outline,
    _ServicePresentation.unhealthy => Icons.error,
    _ServicePresentation.stopped => Icons.stop_circle_outlined,
    _ServicePresentation.unknown => Icons.help_outline,
  };

  Color get color => switch (this) {
    _ServicePresentation.healthy => const Color(0xFF16784A),
    _ServicePresentation.unhealthy => const Color(0xFFB3261E),
    _ServicePresentation.stopped => const Color(0xFF5F6368),
    _ServicePresentation.unknown => const Color(0xFF9A6700),
  };
}

Color _connectivityColor(ThemeData theme, GatewayConnectivity connectivity) {
  return switch (connectivity) {
    GatewayConnectivity.connected => const Color(0xFF16784A),
    GatewayConnectivity.disconnected => theme.colorScheme.error,
    GatewayConnectivity.unknown => const Color(0xFF9A6700),
  };
}

String _serviceName(ServiceId serviceId) => switch (serviceId) {
  ServiceId.gateway => 'Gateway',
  ServiceId.hostAgent => 'Host Agent',
  ServiceId.codexAppServer => 'Codex app-server',
};

int _compareServices(ServiceObservation left, ServiceObservation right) {
  int rank(ServiceId id) => switch (id) {
    ServiceId.gateway => 0,
    ServiceId.hostAgent => 1,
    ServiceId.codexAppServer => 2,
  };
  return rank(left.serviceId).compareTo(rank(right.serviceId));
}
