import 'dart:async';

import 'package:forui/forui.dart';
import 'package:material_ui/material_ui.dart';
import 'package:operations_protocol/operations_protocol.dart';

import '../../notifications/app_notifications.dart';
import '../../session/host_agent_pairing_client.dart';
import '../../session/supervisor_configuration_client.dart';
import '../../session/supervisor_connector.dart';
import '../../session/supervisor_observation_client.dart';
import '../../session/supervisor_operation_client.dart';
import '../../shell/window_controller.dart';
import 'service_banners.dart';
import 'service_configuration_panel.dart';
import 'service_presentation.dart';
import 'service_tree_controller.dart';
import 'workspace_navigation.dart';
import 'workspace_pages.dart';

export 'service_access_panels.dart' show WebUiEntryCard;
export 'service_overview_tree.dart' show ServiceOverview;
export 'service_presentation.dart'
    show
        ServiceOperationRequest,
        StackOperationChoiceRequest,
        StackOperationRequest;

final class OperationsOverviewPage extends StatefulWidget {
  const OperationsOverviewPage({
    super.key,
    required this.session,
    required this.observationClientFactory,
    required this.operationClientFactory,
    this.configurationClientFactory = createLoopbackConfigurationClient,
    this.windowController = const MethodChannelAppWindowController(),
    this.hostAgentPairingClient = const LocalHostAgentPairingClient(),
    this.onActiveTurnCountChanged,
  });

  final ConnectedSupervisorSession session;
  final SupervisorObservationClientFactory observationClientFactory;
  final SupervisorOperationClientFactory operationClientFactory;
  final SupervisorConfigurationClientFactory configurationClientFactory;
  final AppWindowController windowController;
  final HostAgentPairingClient hostAgentPairingClient;
  final ValueChanged<int>? onActiveTurnCountChanged;

  @override
  State<OperationsOverviewPage> createState() => _OperationsOverviewPageState();
}

final class _OperationsOverviewPageState extends State<OperationsOverviewPage> {
  late final ServiceTreeController _controller;
  WorkspacePage _page = WorkspacePage.services;
  LogsTab _logsTab = LogsTab.events;
  SettingsTab _settingsTab = SettingsTab.serviceConfiguration;
  ServiceId? _selectedLogServiceId;
  bool _pairingHostAgent = false;
  final AppNotificationCenter _notifications = AppNotificationCenter();
  final Set<String> _notifiedOperationIds = <String>{};
  String? _notifiedControlError;
  String? _notifiedPasswordError;
  String? _notifiedPasswordSuccess;
  String? _notifiedConfigurationError;
  String? _notifiedNetworkError;

  @override
  void initState() {
    super.initState();
    _controller =
        ServiceTreeController(
            session: widget.session,
            clientFactory: widget.observationClientFactory,
            operationClientFactory: widget.operationClientFactory,
            configurationClientFactory: widget.configurationClientFactory,
          )
          ..addListener(_onChanged)
          ..start();
  }

  void _onChanged() {
    if (!mounted) return;
    widget.onActiveTurnCountChanged?.call(_controller.activeTurnCount);
    _publishControllerNotifications();
    setState(() {});
  }

  void _publishControllerNotifications() {
    final operation = _controller.lastOperation;
    if (operation != null && _notifiedOperationIds.add(operation.id)) {
      _notifications.show(
        message: operationNotificationMessage(operation),
        tone: operationNotificationTone(operation.status),
      );
    }

    final controlError = _controller.controlError;
    if (controlError == null) {
      _notifiedControlError = null;
    } else if (controlError != _notifiedControlError) {
      _notifiedControlError = controlError;
      _notifications.show(
        message: '操作未提交 · $controlError',
        tone: AppNotificationTone.error,
        action: _controller.canRetrySubmission
            ? AppNotificationAction(
                label: '重试',
                onPressed: () => unawaited(_controller.retryLastSubmission()),
              )
            : null,
      );
    }

    final passwordError = _controller.passwordError;
    if (passwordError == null) {
      _notifiedPasswordError = null;
    } else if (passwordError != _notifiedPasswordError) {
      _notifiedPasswordError = passwordError;
      _notifications.show(
        message: passwordError,
        tone: AppNotificationTone.error,
        onDismiss: _controller.dismissPasswordNotification,
      );
    }

    final configurationError = _controller.configurationError;
    if (configurationError == null) {
      _notifiedConfigurationError = null;
    } else if (configurationError != _notifiedConfigurationError) {
      _notifiedConfigurationError = configurationError;
      _notifications.show(
        message: '配置保存失败 · $configurationError',
        tone: AppNotificationTone.error,
      );
    }

    final networkError = _controller.networkError;
    if (networkError == null) {
      _notifiedNetworkError = null;
    } else if (networkError != _notifiedNetworkError) {
      _notifiedNetworkError = networkError;
      _notifications.show(
        message: '网络检查失败 · $networkError',
        tone: AppNotificationTone.error,
        action: AppNotificationAction(
          label: '重试',
          onPressed: () => unawaited(_controller.runNetworkReadinessCheck()),
        ),
      );
    }
    final passwordSuccess = _controller.passwordSuccess;
    if (passwordSuccess == null) {
      _notifiedPasswordSuccess = null;
    } else if (passwordSuccess != _notifiedPasswordSuccess) {
      _notifiedPasswordSuccess = passwordSuccess;
      _notifications.show(
        message: passwordSuccess,
        tone: AppNotificationTone.success,
        onDismiss: _controller.dismissPasswordNotification,
      );
    }
  }

  Widget _withNotifications(Widget child) {
    return AppNotificationHost(
      center: _notifications,
      persistentNotices: <Widget>[
        if (_controller.phase == ServiceTreePhase.failed)
          StreamFailureNotice(onRetry: _controller.retry),
        if (_controller.replayGap) const ReplayGapNotice(),
        for (final operation in _controller.activeOperations)
          OperationStatusBanner(
            operation: operation,
            choosing: _controller.choosing,
            onChoice: _controller.chooseStack,
            cancelling: _controller.isCancellingOperation(operation.id),
            onCancel: _controller.cancelOperation,
          ),
      ],
      child: child,
    );
  }

  @override
  void dispose() {
    widget.onActiveTurnCountChanged?.call(0);
    _controller
      ..removeListener(_onChanged)
      ..dispose();
    _notifications.dispose();
    super.dispose();
  }

  void _selectPage(WorkspacePage page) {
    setState(() {
      _page = page;
      if (page == WorkspacePage.logsAndAudit) {
        final services =
            _controller.snapshot?.services ?? const <ServiceObservation>[];
        _selectedLogServiceId ??= defaultLogServiceId(services);
      }
    });
  }

  Future<void> _connectHostAgent() async {
    if (_pairingHostAgent) return;
    final password = _controller.gatewayPassword?.password;
    if (password == null) {
      _notifications.show(
        message: '请先在服务页设置网页登录密码，再连接本机助手。',
        tone: AppNotificationTone.error,
      );
      return;
    }
    final port = gatewayPort(_controller.configuration(ServiceId.gateway));
    setState(() => _pairingHostAgent = true);
    try {
      Future<void> restartHostAgent() => _controller.submitOperation(
        ServiceId.hostAgent,
        OperationAction.restart,
        confirmation: ServiceId.hostAgent.wireValue,
      );

      final pendingEnrollment = await widget.hostAgentPairingClient
          .hasPendingEnrollment();
      if (pendingEnrollment) {
        await widget.hostAgentPairingClient.pair(
          gatewayPort: port,
          password: password,
          waitForNewCode: true,
          restartBeforeWaiting: restartHostAgent,
        );
      } else {
        await restartHostAgent();
      }
      if (!mounted) return;
      _notifications.show(
        message: pendingEnrollment ? '本机助手已连接，正在刷新状态…' : '本机助手已重启，正在重新连接…',
        tone: AppNotificationTone.success,
      );
    } on HostAgentPairingException catch (error) {
      if (mounted) {
        _notifications.show(
          message: error.message,
          tone: AppNotificationTone.error,
        );
      }
    } on SupervisorOperationException {
      if (mounted) {
        _notifications.show(
          message: '重启本机助手失败，请稍后重试。',
          tone: AppNotificationTone.error,
        );
      }
    } on Object {
      if (mounted) {
        _notifications.show(
          message: '连接本机助手失败，请稍后重试。',
          tone: AppNotificationTone.error,
        );
      }
    } finally {
      if (mounted) setState(() => _pairingHostAgent = false);
    }
  }

  void _openLogsFor(ServiceId serviceId) {
    setState(() {
      _selectedLogServiceId = serviceId;
      _logsTab = LogsTab.events;
      _page = WorkspacePage.logsAndAudit;
    });
  }

  ConfigurationWorkspace _settingsWorkspace(SettingsTab tab) {
    return ConfigurationWorkspace(
      focusedServiceId: null,
      showServiceConfiguration: tab == SettingsTab.serviceConfiguration,
      showGlobalSettings: tab == SettingsTab.globalSettings,
      showNetworkReadiness: tab == SettingsTab.networkReadiness,
      showHeader: false,
      gatewayConfiguration: _controller.configuration(ServiceId.gateway),
      hostAgentConfiguration: _controller.configuration(ServiceId.hostAgent),
      globalSettings: _controller.globalSettings,
      networkReadiness: _controller.networkReadiness,
      checkingNetwork: _controller.checkingNetwork,
      saving: _controller.savingConfiguration,
      onSaveGateway: _controller.saveGatewayConfiguration,
      onSaveHostAgent: _controller.saveHostAgentConfiguration,
      onSaveGlobalSettings: _controller.saveGlobalSettings,
      onRunNetworkReadiness: _controller.runNetworkReadinessCheck,
      onRollback: (serviceId) => _controller.submitOperation(
        serviceId,
        OperationAction.rollback,
        confirmation: serviceId.wireValue,
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    final snapshot = _controller.snapshot;
    if (snapshot == null) {
      if (_controller.phase == ServiceTreePhase.failed) {
        return ObservationFailureBanner(
          message: _controller.error ?? '无法读取服务。',
          onRetry: _controller.retry,
        );
      }
      return Center(
        child: Column(
          mainAxisSize: MainAxisSize.min,
          children: <Widget>[
            const FCircularProgress(),
            const SizedBox(height: 16),
            Text(
              '正在加载服务…',
              style: FTheme.of(context).typography.body.md
                  .copyWith(color: FTheme.of(context).colors.mutedForeground),
            ),
          ],
        ),
      );
    }

    final services = snapshot.services.toList(growable: false)
      ..sort(compareServices);
    final selectedLogServiceId =
        _selectedLogServiceId ?? defaultLogServiceId(services);
    final selectedLogService = services
        .where((service) => service.serviceId == selectedLogServiceId)
        .firstOrNull;

    return _withNotifications(
      Row(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: <Widget>[
          WorkspaceNavigation(current: _page, onSelected: _selectPage),
          Expanded(
            child: Column(
              children: <Widget>[
                Expanded(
                  child: switch (_page) {
                    WorkspacePage.services => CompactServicesPage(
                      snapshot: snapshot,
                      services: services,
                      onOperation: _controller.submitOperation,
                      onStackOperation: _controller.submitStackOperation,
                      stackBusy: _controller.activeOperations.isNotEmpty,
                      onOpenService: _openLogsFor,
                      gatewayPassword: _controller.gatewayPassword,
                      gatewayPasswordError: _controller.passwordError,
                      savingPassword: _controller.savingPassword,
                      onSaveGatewayPassword: _controller.saveGatewayPassword,
                      onRetryGatewayPassword: _controller.retryGatewayPassword,
                      gatewayPort: gatewayPort(
                        _controller.configuration(ServiceId.gateway),
                      ),
                      lanAddress:
                          _controller.globalSettings?.settings.lanAddress,
                      gatewayReady: services.any(
                        (service) =>
                            service.serviceId == ServiceId.gateway &&
                            service.lifecycleState == LifecycleState.running &&
                            service.healthState == HealthState.healthy,
                      ),
                      onOpenWebUi: (port) =>
                          widget.windowController.openWebUi(port: port),
                      hostAgentNeedsPairing: services.any(
                        (service) =>
                            service.serviceId == ServiceId.hostAgent &&
                            service.lifecycleState == LifecycleState.running &&
                            service.healthState == HealthState.healthy &&
                            service.gatewayConnectivity != null &&
                            service.gatewayConnectivity !=
                                GatewayConnectivity.connected,
                      ),
                      pairingHostAgent: _pairingHostAgent,
                      onConnectHostAgent: _connectHostAgent,
                    ),
                    WorkspacePage.logsAndAudit => LogsAndAuditPage(
                      services: services,
                      selectedServiceId: selectedLogServiceId,
                      selectedService: selectedLogService,
                      selectedTab: _logsTab,
                      handshake: widget.session.handshake,
                      onServiceSelected: (serviceId) {
                        setState(() => _selectedLogServiceId = serviceId);
                      },
                      onTabSelected: (tab) {
                        setState(() => _logsTab = tab);
                      },
                      loadEvents: _controller.serviceEvents,
                      loadAudit: _controller.auditEntries,
                      loadLogs: _controller.logs,
                      logEvents: _controller.logEvents,
                    ),
                    WorkspacePage.settings => SettingsWorkspacePage(
                      selectedTab: _settingsTab,
                      onTabSelected: (tab) {
                        setState(() => _settingsTab = tab);
                      },
                      content: _settingsWorkspace(_settingsTab),
                    ),
                  },
                ),
              ],
            ),
          ),
        ],
      ),
    );
  }
}
