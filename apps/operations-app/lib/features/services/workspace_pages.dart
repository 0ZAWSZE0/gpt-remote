import 'package:forui/forui.dart';
import 'package:material_ui/material_ui.dart';
import 'package:operations_protocol/operations_protocol.dart'
    hide ServiceOperationRequest;

import 'service_access_panels.dart';
import 'service_configuration_panel.dart';
import 'service_control_actions.dart';
import 'service_event_audit_panel.dart';
import 'service_log_panel.dart';
import 'service_overview_tree.dart';
import 'service_presentation.dart';
import 'service_summary_graph.dart';
import 'workspace_navigation.dart';

final class CompactServicesPage extends StatelessWidget {
  const CompactServicesPage({
    super.key,
    required this.snapshot,
    required this.services,
    required this.onOperation,
    required this.onStackOperation,
    required this.stackBusy,
    required this.onOpenService,
    required this.gatewayPassword,
    required this.gatewayPasswordError,
    required this.savingPassword,
    required this.onSaveGatewayPassword,
    required this.onRetryGatewayPassword,
    required this.gatewayPort,
    required this.gatewayReady,
    required this.onOpenWebUi,
    required this.hostAgentNeedsPairing,
    required this.pairingHostAgent,
    required this.onConnectHostAgent,
    this.lanAddress,
  });

  final ServiceTreeSnapshot snapshot;
  final List<ServiceObservation> services;
  final ServiceOperationRequest onOperation;
  final StackOperationRequest onStackOperation;
  final bool stackBusy;
  final ValueChanged<ServiceId> onOpenService;
  final GatewayPasswordStatus? gatewayPassword;
  final String? gatewayPasswordError;
  final bool savingPassword;
  final SaveGatewayPassword onSaveGatewayPassword;
  final Future<void> Function() onRetryGatewayPassword;
  final int gatewayPort;
  final String? lanAddress;
  final bool gatewayReady;
  final Future<void> Function(int port) onOpenWebUi;
  final bool hostAgentNeedsPairing;
  final bool pairingHostAgent;
  final VoidCallback onConnectHostAgent;

  @override
  Widget build(BuildContext context) {
    final theme = FTheme.of(context);
    return SingleChildScrollView(
      key: const Key('services-page'),
      padding: const EdgeInsets.symmetric(horizontal: 18, vertical: 14),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: <Widget>[
          LayoutBuilder(
            builder: (context, constraints) {
              final title = Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: <Widget>[
                  Text(
                    '服务',
                    style: theme.typography.display.lg.copyWith(
                      color: theme.colors.foreground,
                      fontWeight: FontWeight.w700,
                    ),
                  ),
                  const SizedBox(height: 3),
                  Text(
                    '查看运行状态；启动后从这里打开网页。',
                    style: theme.typography.body.sm.copyWith(
                      color: theme.colors.mutedForeground,
                    ),
                  ),
                ],
              );
              final actions = Wrap(
                spacing: 10,
                runSpacing: 10,
                crossAxisAlignment: WrapCrossAlignment.center,
                children: <Widget>[
                  StackSummaryChip(summary: snapshot.summary),
                  StackControlActions(
                    snapshot: snapshot,
                    onOperation: onStackOperation,
                    externallyBusy: stackBusy,
                  ),
                ],
              );
              if (constraints.maxWidth >= 900) {
                return Row(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: <Widget>[
                    Expanded(child: title),
                    const SizedBox(width: 18),
                    Flexible(
                      child: Align(
                        alignment: Alignment.topRight,
                        child: actions,
                      ),
                    ),
                  ],
                );
              }
              return Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: <Widget>[title, const SizedBox(height: 14), actions],
              );
            },
          ),
          const SizedBox(height: 16),
          if (hostAgentNeedsPairing) ...<Widget>[
            HostAgentConnectionFixCard(
              gatewayReady: gatewayReady,
              connecting: pairingHostAgent,
              onConnect: onConnectHostAgent,
            ),
            const SizedBox(height: 16),
          ],
          if (services.isEmpty)
            const Center(
              child: Padding(
                padding: EdgeInsets.all(32),
                child: Text('没有可管理的服务。'),
              ),
            )
          else
            ServiceSummaryChain(
              services: services,
              onOperation: onOperation,
              onOpenService: onOpenService,
            ),
          const SizedBox(height: 12),
          WebUiEntryCard(
            port: gatewayPort,
            lanAddress: lanAddress,
            enabled: gatewayReady,
            onOpen: onOpenWebUi,
          ),
          const SizedBox(height: 12),
          if (gatewayPassword case final password?)
            GatewayPasswordCard(
              state: password,
              saving: savingPassword,
              onSave: onSaveGatewayPassword,
            )
          else if (gatewayPasswordError case final error?)
            FCard(
              key: const Key('gateway-password-error'),
              child: Padding(
                padding: const EdgeInsets.all(16),
                child: Row(
                  children: <Widget>[
                    Icon(
                      FLucideIcons.circleAlert,
                      size: 18,
                      color: theme.colors.destructive,
                    ),
                    const SizedBox(width: 10),
                    Expanded(
                      child: Column(
                        crossAxisAlignment: CrossAxisAlignment.start,
                        children: <Widget>[
                          Text(
                            '网页登录密码加载失败',
                            style: theme.typography.body.md.copyWith(
                              color: theme.colors.foreground,
                              fontWeight: FontWeight.w700,
                            ),
                          ),
                          const SizedBox(height: 2),
                          Text(
                            error,
                            maxLines: 2,
                            overflow: TextOverflow.ellipsis,
                            style: theme.typography.body.sm.copyWith(
                              color: theme.colors.mutedForeground,
                            ),
                          ),
                        ],
                      ),
                    ),
                    const SizedBox(width: 12),
                    FButton(
                      key: const Key('retry-gateway-password'),
                      variant: FButtonVariant.outline,
                      mainAxisSize: MainAxisSize.min,
                      onPress: onRetryGatewayPassword,
                      child: const Text('重试'),
                    ),
                  ],
                ),
              ),
            )
          else
            FCard(
              child: Padding(
                padding: const EdgeInsets.all(16),
                child: Row(
                  children: <Widget>[
                    const FCircularProgress(
                      size: FCircularProgressSizeVariant.sm,
                    ),
                    const SizedBox(width: 10),
                    Text(
                      '网页登录密码加载中…',
                      style: theme.typography.body.md.copyWith(
                        color: theme.colors.foreground,
                      ),
                    ),
                  ],
                ),
              ),
            ),
        ],
      ),
    );
  }
}

final class LogsAndAuditPage extends StatelessWidget {
  const LogsAndAuditPage({
    super.key,
    required this.services,
    required this.selectedServiceId,
    required this.selectedService,
    required this.selectedTab,
    required this.handshake,
    required this.onServiceSelected,
    required this.onTabSelected,
    required this.loadEvents,
    required this.loadAudit,
    required this.loadLogs,
    required this.logEvents,
  });

  final List<ServiceObservation> services;
  final ServiceId selectedServiceId;
  final ServiceObservation? selectedService;
  final LogsTab selectedTab;
  final SessionHandshake? handshake;
  final ValueChanged<ServiceId> onServiceSelected;
  final ValueChanged<LogsTab> onTabSelected;
  final ServiceEventsLoader loadEvents;
  final AuditEntriesLoader loadAudit;
  final ServiceLogsLoader loadLogs;
  final Stream<LogExcerpt> logEvents;

  @override
  Widget build(BuildContext context) {
    final theme = FTheme.of(context);
    final service = selectedService;
    return SingleChildScrollView(
      key: const Key('logs-and-audit-page'),
      padding: const EdgeInsets.all(24),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: <Widget>[
          LayoutBuilder(
            builder: (context, constraints) {
              final selector = FSelect<ServiceId>.rich(
                key: const Key('logs-service-selector'),
                control: FSelectControl<ServiceId>.lifted(
                  value: selectedServiceId,
                  onChange: (value) {
                    if (value != null) onServiceSelected(value);
                  },
                ),
                format: serviceName,
                prefixBuilder: service == null
                    ? null
                    : (context, _, _) => Padding(
                        padding: const EdgeInsetsDirectional.only(start: 12),
                        child: ServiceStatusPoint(
                          serviceId: service.serviceId,
                          presentation:
                              ServiceStatusPresentation.forObservation(service),
                        ),
                      ),
                children: <FSelectItemMixin>[
                  for (final item in services)
                    FSelectItem<ServiceId>(
                      value: item.serviceId,
                      prefix: ServiceStatusPoint(
                        serviceId: item.serviceId,
                        presentation: ServiceStatusPresentation.forObservation(
                          item,
                        ),
                      ),
                      title: Text(serviceName(item.serviceId)),
                    ),
                ],
              );
              final title = Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: <Widget>[
                  Text(
                    '日志与审计',
                    style: theme.typography.display.xl.copyWith(
                      color: theme.colors.foreground,
                      fontWeight: FontWeight.w700,
                    ),
                  ),
                  const SizedBox(height: 6),
                  Text(
                    '查看选中服务的运行证据、事件、审计记录和脱敏日志。',
                    style: theme.typography.body.sm.copyWith(
                      color: theme.colors.mutedForeground,
                    ),
                  ),
                ],
              );
              if (constraints.maxWidth >= 760) {
                return Row(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: <Widget>[
                    Expanded(child: title),
                    const SizedBox(width: 20),
                    SizedBox(width: 280, child: selector),
                  ],
                );
              }
              return Column(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: <Widget>[title, const SizedBox(height: 14), selector],
              );
            },
          ),
          const SizedBox(height: 18),
          if (service != null) ...<Widget>[
            _ServiceRuntimeDetails(service: service, handshake: handshake),
            const SizedBox(height: 18),
            FTabs(
              key: const Key('logs-tab-selector'),
              control: FTabControl.lifted(
                index: selectedTab.index,
                onChange: (index) => onTabSelected(LogsTab.values[index]),
              ),
              children: <FTabEntry>[
                _buildWorkspaceTab(FLucideIcons.activity, '事件'),
                _buildWorkspaceTab(FLucideIcons.shieldCheck, '审计'),
                _buildWorkspaceTab(FLucideIcons.scrollText, '日志摘录'),
              ],
            ),
            const SizedBox(height: 14),
            switch (selectedTab) {
              LogsTab.events => ServiceEventAuditPanel(
                key: ValueKey<String>(
                  'logs-events-${service.serviceId.wireValue}',
                ),
                serviceId: service.serviceId,
                loadEvents: loadEvents,
                loadAudit: loadAudit,
                initialTab: ServiceEventAuditTab.events,
                showTabSelector: false,
                embedded: true,
              ),
              LogsTab.audit => ServiceEventAuditPanel(
                key: ValueKey<String>(
                  'logs-audit-${service.serviceId.wireValue}',
                ),
                serviceId: service.serviceId,
                loadEvents: loadEvents,
                loadAudit: loadAudit,
                initialTab: ServiceEventAuditTab.audit,
                showTabSelector: false,
                embedded: true,
              ),
              LogsTab.logs => ServiceLogPanel(
                key: ValueKey<String>(
                  'logs-excerpts-${service.serviceId.wireValue}',
                ),
                serviceId: service.serviceId,
                loadLogs: loadLogs,
                events: logEvents,
                embedded: true,
              ),
            },
          ] else
            const Center(
              child: Padding(
                padding: EdgeInsets.all(32),
                child: Text('没有可选择的服务。'),
              ),
            ),
        ],
      ),
    );
  }
}

final class _ServiceRuntimeDetails extends StatelessWidget {
  const _ServiceRuntimeDetails({
    required this.service,
    required this.handshake,
  });

  final ServiceObservation service;
  final SessionHandshake? handshake;

  @override
  Widget build(BuildContext context) {
    final theme = FTheme.of(context);
    final presentation = ServiceStatusPresentation.forObservation(service);
    final evidence = service.healthEvidence;
    return FCard(
      key: Key('service-runtime-details-${service.serviceId.wireValue}'),
      child: Padding(
        padding: const EdgeInsets.all(16),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: <Widget>[
            Row(
              children: <Widget>[
                Expanded(
                  child: Text(
                    serviceName(service.serviceId),
                    style: theme.typography.display.lg.copyWith(
                      color: theme.colors.foreground,
                      fontWeight: FontWeight.w600,
                    ),
                  ),
                ),
                ServiceStatusPoint(
                  serviceId: service.serviceId,
                  presentation: presentation,
                ),
              ],
            ),
            const SizedBox(height: 12),
            Wrap(
              spacing: 8,
              runSpacing: 8,
              children: <Widget>[
                ServiceInfoPill(
                  label: '运行',
                  value: service.lifecycleState.wireValue,
                ),
                ServiceInfoPill(
                  label: '健康',
                  value: service.healthState.wireValue,
                ),
                ServiceInfoPill(
                  label: '期望',
                  value: service.desiredState.wireValue,
                ),
                if (service.gatewayConnectivity != null)
                  ServiceInfoPill(
                    label: '网关',
                    value: service.gatewayConnectivity!.wireValue,
                  ),
                ServiceInfoPill(
                  label: '实例',
                  value: service.instanceKind?.wireValue ?? 'none',
                ),
              ],
            ),
            if (evidence != null) ...<Widget>[
              const SizedBox(height: 12),
              Text(
                '最近探测 ${evidence.checkedAt} · 连续成功 ${evidence.consecutiveSuccesses} · '
                '连续失败 ${evidence.consecutiveFailures}',
                style: theme.typography.body.sm.copyWith(
                  color: theme.colors.foreground,
                ),
              ),
            ],
            if (service.instanceId != null) ...<Widget>[
              const SizedBox(height: 6),
              Text(
                '实例 ID：${service.instanceId}',
                style: theme.typography.body.sm.copyWith(
                  color: theme.colors.foreground,
                ),
              ),
            ],
            if (service.failureCategory != null) ...<Widget>[
              const SizedBox(height: 8),
              Text(
                '失败分类：${service.failureCategory!.wireValue}',
                key: Key(
                  'runtime-failure-category-${service.serviceId.wireValue}',
                ),
                style: theme.typography.body.xs.copyWith(
                  color: theme.colors.destructive,
                  fontWeight: FontWeight.w600,
                ),
              ),
            ],
            const SizedBox(height: 8),
            ServiceAbout(service: service, handshake: handshake),
          ],
        ),
      ),
    );
  }
}

final class SettingsWorkspacePage extends StatelessWidget {
  const SettingsWorkspacePage({
    super.key,
    required this.selectedTab,
    required this.onTabSelected,
    required this.content,
  });

  final SettingsTab selectedTab;
  final ValueChanged<SettingsTab> onTabSelected;
  final Widget content;

  @override
  Widget build(BuildContext context) {
    final theme = FTheme.of(context);
    return SingleChildScrollView(
      key: const Key('settings-page'),
      padding: const EdgeInsets.all(24),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: <Widget>[
          Text(
            '设置',
            style: theme.typography.display.xl.copyWith(
              color: theme.colors.foreground,
              fontWeight: FontWeight.w700,
            ),
          ),
          const SizedBox(height: 6),
          Text(
            '管理服务配置、回滚、全局运行设置与只读网络检查。',
            style: theme.typography.body.sm.copyWith(
              color: theme.colors.mutedForeground,
            ),
          ),
          const SizedBox(height: 18),
          FTabs(
            key: const Key('settings-tab-selector'),
            control: FTabControl.lifted(
              index: selectedTab.index,
              onChange: (index) => onTabSelected(SettingsTab.values[index]),
            ),
            children: <FTabEntry>[
              _buildWorkspaceTab(FLucideIcons.slidersHorizontal, '服务配置'),
              _buildWorkspaceTab(FLucideIcons.settings, '全局设置'),
              _buildWorkspaceTab(FLucideIcons.network, '网络检查'),
            ],
          ),
          const SizedBox(height: 18),
          content,
        ],
      ),
    );
  }
}

FTabEntry _buildWorkspaceTab(IconData icon, String label) => FTabEntry(
  label: Row(
    mainAxisSize: MainAxisSize.min,
    children: <Widget>[
      Icon(icon, size: 15),
      const SizedBox(width: 6),
      Text(label),
    ],
  ),
  child: const SizedBox.shrink(),
);
