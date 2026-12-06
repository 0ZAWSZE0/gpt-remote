import 'package:forui/forui.dart';
import 'package:material_ui/material_ui.dart';
import 'package:operations_protocol/operations_protocol.dart'
    hide ServiceOperationRequest;

import '../../theme/app_theme.dart';
import 'service_control_actions.dart';
import 'service_event_audit_panel.dart';
import 'service_log_panel.dart';
import 'service_presentation.dart';

final class ServiceOverview extends StatelessWidget {
  const ServiceOverview({
    super.key,
    required this.snapshot,
    this.handshake,
    this.onOperation,
    this.onStackOperation,
    this.stackBusy = false,
    this.gatewayConfigurationWorkspace,
    this.hostAgentConfigurationWorkspace,
    this.loadEvents,
    this.loadAudit,
    this.loadLogs,
    this.logEvents,
  });

  final ServiceTreeSnapshot snapshot;
  final SessionHandshake? handshake;
  final ServiceOperationRequest? onOperation;
  final StackOperationRequest? onStackOperation;
  final bool stackBusy;
  final Widget? gatewayConfigurationWorkspace;
  final Widget? hostAgentConfigurationWorkspace;
  final ServiceEventsLoader? loadEvents;
  final AuditEntriesLoader? loadAudit;
  final ServiceLogsLoader? loadLogs;
  final Stream<LogExcerpt>? logEvents;

  @override
  Widget build(BuildContext context) {
    final theme = FTheme.of(context);
    final roots =
        snapshot.services
            .where((service) => service.parentServiceId == null)
            .toList(growable: false)
          ..sort(compareServices);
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
                          style: theme.typography.display.xl.copyWith(
                            color: theme.colors.foreground,
                            fontWeight: FontWeight.w700,
                          ),
                        ),
                        const SizedBox(height: 6),
                        Text(
                          '独立观察进程生命周期与健康探测证据；控制仅作用于已声明服务。',
                          style: theme.typography.body.md.copyWith(
                            color: theme.colors.mutedForeground,
                          ),
                        ),
                      ],
                    ),
                  ),
                  StackSummaryChip(summary: snapshot.summary),
                ],
              ),
              if (onStackOperation != null) ...<Widget>[
                const SizedBox(height: 14),
                StackControlActions(
                  snapshot: snapshot,
                  onOperation: onStackOperation!,
                  externallyBusy: stackBusy,
                ),
              ],
              const SizedBox(height: 24),
              if (roots.isEmpty)
                const FCard(
                  child: Padding(
                    padding: EdgeInsets.all(8),
                    child: Text('尚未注册 Managed Service。'),
                  ),
                )
              else
                for (final root in roots)
                  _ServiceNode(
                    service: root,
                    allServices: snapshot.services,
                    depth: 0,
                    handshake: handshake,
                    onOperation: onOperation,
                    gatewayConfigurationWorkspace:
                        gatewayConfigurationWorkspace,
                    hostAgentConfigurationWorkspace:
                        hostAgentConfigurationWorkspace,
                    loadEvents: loadEvents,
                    loadAudit: loadAudit,
                    loadLogs: loadLogs,
                    logEvents: logEvents,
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
    required this.handshake,
    required this.onOperation,
    required this.gatewayConfigurationWorkspace,
    required this.hostAgentConfigurationWorkspace,
    required this.loadEvents,
    required this.loadAudit,
    required this.loadLogs,
    required this.logEvents,
  });

  final ServiceObservation service;
  final List<ServiceObservation> allServices;
  final int depth;
  final SessionHandshake? handshake;
  final ServiceOperationRequest? onOperation;
  final Widget? gatewayConfigurationWorkspace;
  final Widget? hostAgentConfigurationWorkspace;
  final ServiceEventsLoader? loadEvents;
  final AuditEntriesLoader? loadAudit;
  final ServiceLogsLoader? loadLogs;
  final Stream<LogExcerpt>? logEvents;

  @override
  Widget build(BuildContext context) {
    final children =
        allServices
            .where(
              (candidate) => candidate.parentServiceId == service.serviceId,
            )
            .toList(growable: false)
          ..sort(compareServices);
    final presentation = ServicePresentation.forObservation(service);
    return Padding(
      padding: EdgeInsets.only(left: depth * 32.0, bottom: 12),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: <Widget>[
          _ServiceCard(
            key: ValueKey('service-card-${service.serviceId.wireValue}'),
            service: service,
            presentation: presentation,
            depth: depth,
            handshake: handshake,
            onOperation: onOperation,
            gatewayConfigurationWorkspace: gatewayConfigurationWorkspace,
            hostAgentConfigurationWorkspace: hostAgentConfigurationWorkspace,
            loadEvents: loadEvents,
            loadAudit: loadAudit,
            loadLogs: loadLogs,
            logEvents: logEvents,
          ),
          for (final child in children)
            Padding(
              padding: const EdgeInsets.only(left: 20, top: 8),
              child: _ServiceNode(
                service: child,
                allServices: allServices,
                depth: depth + 1,
                handshake: handshake,
                onOperation: onOperation,
                gatewayConfigurationWorkspace: gatewayConfigurationWorkspace,
                hostAgentConfigurationWorkspace:
                    hostAgentConfigurationWorkspace,
                loadEvents: loadEvents,
                loadAudit: loadAudit,
                loadLogs: loadLogs,
                logEvents: logEvents,
              ),
            ),
        ],
      ),
    );
  }
}

enum _ServiceDetailTab { overview, events, logs, configuration }

final class _ServiceCard extends StatefulWidget {
  const _ServiceCard({
    super.key,
    required this.service,
    required this.presentation,
    required this.depth,
    required this.handshake,
    required this.onOperation,
    required this.gatewayConfigurationWorkspace,
    required this.hostAgentConfigurationWorkspace,
    required this.loadEvents,
    required this.loadAudit,
    required this.loadLogs,
    required this.logEvents,
  });

  final ServiceObservation service;
  final ServicePresentation presentation;
  final int depth;
  final SessionHandshake? handshake;
  final ServiceOperationRequest? onOperation;
  final Widget? gatewayConfigurationWorkspace;
  final Widget? hostAgentConfigurationWorkspace;
  final ServiceEventsLoader? loadEvents;
  final AuditEntriesLoader? loadAudit;
  final ServiceLogsLoader? loadLogs;
  final Stream<LogExcerpt>? logEvents;

  @override
  State<_ServiceCard> createState() => _ServiceCardState();
}

final class _ServiceCardState extends State<_ServiceCard> {
  _ServiceDetailTab _tab = _ServiceDetailTab.overview;

  @override
  Widget build(BuildContext context) {
    final theme = FTheme.of(context);
    final service = widget.service;
    final presentation = widget.presentation;
    final statusColor = presentation.color(context);
    final displayName = serviceName(service.serviceId);
    final semantics = <String>[
      displayName,
      '生命周期状态：${service.lifecycleState.wireValue}',
      '健康状态：${service.healthState.wireValue}',
      '期望状态：${service.desiredState.wireValue}',
      if (service.gatewayConnectivity != null)
        '网关连接：${service.gatewayConnectivity!.wireValue}',
      if (service.initializationState != null)
        '初始化状态：${service.initializationState!.wireValue}',
      if (service.failureCategory != null)
        '失败分类：${service.failureCategory!.wireValue}',
      if (service.instanceKind != null) '实例：${service.instanceKind!.wireValue}',
    ].join('，');

    final hasControls = widget.onOperation != null;
    final wire = service.serviceId.wireValue;
    return Semantics(
      container: true,
      explicitChildNodes: true,
      excludeSemantics: false,
      label: semantics,
      child: FCard(
        child: Padding(
          padding: const EdgeInsets.all(20),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: <Widget>[
              Row(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: <Widget>[
                  if (widget.depth > 0) ...<Widget>[
                    Padding(
                      padding: const EdgeInsets.only(top: 8),
                      child: Icon(
                        FLucideIcons.cornerDownRight,
                        size: 20,
                        color: theme.colors.mutedForeground,
                      ),
                    ),
                    const SizedBox(width: 10),
                  ],
                  FTooltip(
                    tipBuilder: (context, _) => Text(presentation.label),
                    child: Icon(
                      presentation.icon,
                      key: Key('health-indicator-$wire'),
                      color: statusColor,
                      size: 30,
                    ),
                  ),
                  const SizedBox(width: 14),
                  Expanded(
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: <Widget>[
                        Text(
                          displayName,
                          style: theme.typography.display.lg.copyWith(
                            color: theme.colors.foreground,
                            fontWeight: FontWeight.w600,
                          ),
                        ),
                        const SizedBox(height: 4),
                        Text(
                          presentation.label,
                          style: theme.typography.body.md.copyWith(
                            color: statusColor,
                            fontWeight: FontWeight.w600,
                          ),
                        ),
                      ],
                    ),
                  ),
                  if (hasControls)
                    FBadge(
                      variant: FBadgeVariant.secondary,
                      child: Row(
                        mainAxisSize: MainAxisSize.min,
                        children: <Widget>[
                          Icon(
                            service.serviceId == ServiceId.codexAppServer
                                ? FLucideIcons.rotateCcw
                                : FLucideIcons.slidersHorizontal,
                            size: 14,
                          ),
                          const SizedBox(width: 6),
                          Text(
                            service.serviceId == ServiceId.codexAppServer
                                ? '仅重启'
                                : '安全控制',
                          ),
                        ],
                      ),
                    )
                  else
                    FBadge(
                      variant: FBadgeVariant.outline,
                      child: const Row(
                        mainAxisSize: MainAxisSize.min,
                        children: <Widget>[
                          Icon(FLucideIcons.eye, size: 14),
                          SizedBox(width: 6),
                          Text('只读观察'),
                        ],
                      ),
                    ),
                ],
              ),
              const SizedBox(height: 16),
              Wrap(
                key: Key('service-tabs-$wire'),
                spacing: 8,
                runSpacing: 8,
                children: <Widget>[
                  _ServiceTabButton(
                    key: Key('service-tab-overview-$wire'),
                    icon: FLucideIcons.layoutDashboard,
                    label: '概览',
                    selected: _tab == _ServiceDetailTab.overview,
                    onPress: () =>
                        setState(() => _tab = _ServiceDetailTab.overview),
                  ),
                  _ServiceTabButton(
                    key: Key('service-tab-events-$wire'),
                    icon: FLucideIcons.activity,
                    label: '事件',
                    selected: _tab == _ServiceDetailTab.events,
                    onPress: () =>
                        setState(() => _tab = _ServiceDetailTab.events),
                  ),
                  _ServiceTabButton(
                    key: Key('service-tab-logs-$wire'),
                    icon: FLucideIcons.scrollText,
                    label: '日志',
                    selected: _tab == _ServiceDetailTab.logs,
                    onPress: () =>
                        setState(() => _tab = _ServiceDetailTab.logs),
                  ),
                  _ServiceTabButton(
                    key: Key('service-tab-configuration-$wire'),
                    icon: FLucideIcons.settings,
                    label: '配置',
                    selected: _tab == _ServiceDetailTab.configuration,
                    onPress: () =>
                        setState(() => _tab = _ServiceDetailTab.configuration),
                  ),
                ],
              ),
              const SizedBox(height: 12),
              FDivider(),
              const SizedBox(height: 12),
              _serviceTabBody(context, presentation, hasControls),
            ],
          ),
        ),
      ),
    );
  }

  Widget _serviceTabBody(
    BuildContext context,
    ServicePresentation presentation,
    bool hasControls,
  ) {
    final service = widget.service;
    return switch (_tab) {
      _ServiceDetailTab.overview => Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: <Widget>[
          Wrap(
            spacing: 12,
            runSpacing: 12,
            children: <Widget>[
              StateTile(label: '运行状态', value: service.lifecycleState.wireValue),
              StateTile(
                label: '健康状态',
                value: service.healthState.wireValue,
                accent: presentation.color(context),
              ),
              StateTile(label: '期望状态', value: service.desiredState.wireValue),
              if (service.gatewayConnectivity != null)
                StateTile(
                  label: '网关连接',
                  value: service.gatewayConnectivity!.wireValue,
                  accent: connectivityColor(
                    FTheme.of(context),
                    service.gatewayConnectivity!,
                  ),
                ),
              if (service.initializationState != null)
                StateTile(
                  label: '初始化状态',
                  value: service.initializationState!.wireValue,
                ),
              StateTile(
                label: '实例',
                value: service.instanceKind?.wireValue ?? 'none',
              ),
            ],
          ),
          const SizedBox(height: 16),
          EvidenceRow(service: service),
          if (service.instanceKind == InstanceKind.unmanaged) ...<Widget>[
            const SizedBox(height: 14),
            UnmanagedGuidance(service: service),
          ],
          if (hasControls) ...<Widget>[
            const SizedBox(height: 18),
            if (service.serviceId == ServiceId.codexAppServer)
              AppServerControlActions(
                service: service,
                onOperation: widget.onOperation!,
              )
            else
              RootControlActions(
                service: service,
                onOperation: widget.onOperation!,
              ),
          ],
          const SizedBox(height: 18),
          ServiceAbout(service: service, handshake: widget.handshake),
        ],
      ),
      _ServiceDetailTab.events =>
        widget.loadEvents == null && widget.loadAudit == null
            ? const _ServiceTabUnavailable(
                message: '当前视图未提供 Service Event 或 Audit Entry 读取接口。',
              )
            : ServiceEventAuditPanel(
                serviceId: service.serviceId,
                loadEvents: widget.loadEvents,
                loadAudit: widget.loadAudit,
                initiallyExpanded: true,
              ),
      _ServiceDetailTab.logs =>
        widget.loadLogs == null || widget.logEvents == null
            ? const _ServiceTabUnavailable(message: '当前视图未提供 Log Excerpt 读取接口。')
            : ServiceLogPanel(
                serviceId: service.serviceId,
                loadLogs: widget.loadLogs!,
                events: widget.logEvents!,
                initiallyExpanded: true,
              ),
      _ServiceDetailTab.configuration => switch (service.serviceId) {
        ServiceId.gateway =>
          widget.gatewayConfigurationWorkspace ??
              const _ServiceTabUnavailable(message: '网关配置当前不可用。'),
        ServiceId.hostAgent =>
          widget.hostAgentConfigurationWorkspace ??
              const _ServiceTabUnavailable(message: '本机助手配置当前不可用。'),
        ServiceId.codexAppServer => const _ServiceTabUnavailable(
          key: Key('app-server-configuration-guidance'),
          message:
              'Codex 引擎没有独立 Service Configuration。'
              '请在其拥有者本机助手的“配置”标签中修改 Codex CLI 路径，并通过重启生效。',
        ),
      },
    };
  }
}

final class _ServiceTabButton extends StatelessWidget {
  const _ServiceTabButton({
    super.key,
    required this.icon,
    required this.label,
    required this.selected,
    required this.onPress,
  });

  final IconData icon;
  final String label;
  final bool selected;
  final VoidCallback onPress;

  @override
  Widget build(BuildContext context) {
    return FButton(
      variant: selected ? FButtonVariant.secondary : FButtonVariant.ghost,
      size: FButtonSizeVariant.sm,
      mainAxisSize: MainAxisSize.min,
      onPress: onPress,
      prefix: Icon(icon),
      child: Text(label),
    );
  }
}

final class _ServiceTabUnavailable extends StatelessWidget {
  const _ServiceTabUnavailable({super.key, required this.message});

  final String message;

  @override
  Widget build(BuildContext context) {
    final theme = FTheme.of(context);
    return FCard(
      child: Padding(
        padding: const EdgeInsets.all(14),
        child: Text(
          message,
          style: theme.typography.body.sm.copyWith(
            color: theme.colors.mutedForeground,
          ),
        ),
      ),
    );
  }
}

final class ServiceAbout extends StatelessWidget {
  const ServiceAbout({
    super.key,
    required this.service,
    required this.handshake,
  });

  final ServiceObservation service;
  final SessionHandshake? handshake;

  @override
  Widget build(BuildContext context) {
    final theme = FTheme.of(context);
    final version = handshake?.supervisorVersion ?? 'unavailable';
    final protocolVersion =
        handshake?.protocolVersion ?? operationsProtocolVersion;
    final protocolMajor = handshake?.protocolMajor ?? operationsProtocolMajor;
    return FCard(
      key: Key('service-about-${service.serviceId.wireValue}'),
      child: Padding(
        padding: const EdgeInsets.all(14),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: <Widget>[
            Text(
              '关于',
              style: theme.typography.body.md.copyWith(
                color: theme.colors.foreground,
                fontWeight: FontWeight.w600,
              ),
            ),
            const SizedBox(height: 6),
            Text(
              '${serviceName(service.serviceId)} · ${serviceDescription(service.serviceId)}',
              style: theme.typography.body.sm.copyWith(
                color: theme.colors.foreground,
              ),
            ),
            const SizedBox(height: 8),
            Text('Supervisor 版本：$version', style: theme.typography.body.sm),
            Text('组件版本（Suite）：$version', style: theme.typography.body.sm),
            Text(
              'Operations Protocol：$protocolVersion (major $protocolMajor)',
              style: theme.typography.body.sm,
            ),
            Text(
              '服务标识：${service.serviceId.wireValue}',
              style: theme.typography.body.sm,
            ),
            if (service.instanceId case final instanceId?)
              Text('实例 ID：$instanceId', style: theme.typography.body.sm),
          ],
        ),
      ),
    );
  }
}

final class StateTile extends StatelessWidget {
  const StateTile({
    super.key,
    required this.label,
    required this.value,
    this.accent,
  });

  final String label;
  final String value;
  final Color? accent;

  @override
  Widget build(BuildContext context) {
    final theme = FTheme.of(context);
    return ConstrainedBox(
      constraints: const BoxConstraints(minWidth: 150),
      child: FCard(
        child: Padding(
          padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 10),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: <Widget>[
              Text(
                label,
                style: theme.typography.body.xs.copyWith(
                  color: theme.colors.mutedForeground,
                ),
              ),
              const SizedBox(height: 3),
              Text(
                value,
                style: theme.typography.body.md.copyWith(
                  color: accent ?? theme.colors.foreground,
                  fontWeight: FontWeight.w600,
                ),
              ),
            ],
          ),
        ),
      ),
    );
  }
}

final class UnmanagedGuidance extends StatelessWidget {
  const UnmanagedGuidance({super.key, required this.service});

  final ServiceObservation service;

  @override
  Widget build(BuildContext context) {
    final theme = FTheme.of(context);
    final appServer = service.serviceId == ServiceId.codexAppServer;
    final instruction = appServer
        ? '该 Codex 引擎不是由 Service Supervisor 控制的托管实例。'
              '请通过其拥有者本机助手手动停止或重启，并刷新确认状态。'
              'Supervisor 不会按 PID 强制结束、收养或控制外部进程。'
        : '该进程不是由 Service Supervisor 启动。请手动停止该外部实例，刷新并确认它已退出，'
              '然后点击“启动”，由 Supervisor 以托管实例重新启动。'
              'Supervisor 不会按 PID 强制结束、收养或控制外部进程。';
    return FAlert(
      key: Key('unmanaged-guidance-${service.serviceId.wireValue}'),
      icon: Icon(FLucideIcons.info, color: theme.statusColors.degraded),
      title: Text(instruction),
    );
  }
}

final class EvidenceRow extends StatelessWidget {
  const EvidenceRow({super.key, required this.service});

  final ServiceObservation service;

  @override
  Widget build(BuildContext context) {
    final theme = FTheme.of(context);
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
          style: theme.typography.body.xs.copyWith(
            color: theme.colors.mutedForeground,
          ),
        );
        final failureWidget = Text(
          '失败分类：$failure',
          style: theme.typography.body.xs.copyWith(
            color: theme.colors.foreground,
          ),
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
