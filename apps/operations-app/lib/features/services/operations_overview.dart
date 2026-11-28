import 'dart:async';

import 'package:material_ui/material_ui.dart';
import 'package:operations_protocol/operations_protocol.dart';

import '../../session/supervisor_configuration_client.dart';
import '../../session/supervisor_connector.dart';
import '../../session/supervisor_observation_client.dart';
import '../../session/supervisor_operation_client.dart';
import 'service_configuration_panel.dart';
import 'service_event_audit_panel.dart';
import 'service_log_panel.dart';
import 'service_tree_controller.dart';

typedef ServiceOperationRequest = Future<void> Function(
  ServiceId serviceId,
  OperationAction action, {
  String? confirmation,
});
typedef StackOperationRequest = Future<void> Function(OperationAction action);
typedef StackOperationChoiceRequest = Future<void> Function(StackChoice choice);

final class OperationsOverviewPage extends StatefulWidget {
  const OperationsOverviewPage({
    super.key,
    required this.session,
    required this.observationClientFactory,
    required this.operationClientFactory,
    this.configurationClientFactory = createLoopbackConfigurationClient,
  });

  final ConnectedSupervisorSession session;
  final SupervisorObservationClientFactory observationClientFactory;
  final SupervisorOperationClientFactory operationClientFactory;
  final SupervisorConfigurationClientFactory configurationClientFactory;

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
            operationClientFactory: widget.operationClientFactory,
            configurationClientFactory: widget.configurationClientFactory,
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

    ConfigurationWorkspace configurationWorkspace({
      required ServiceId focusedServiceId,
      required bool showGlobalSettings,
    }) {
      return ConfigurationWorkspace(
        focusedServiceId: focusedServiceId,
        showGlobalSettings: showGlobalSettings,
        gatewayConfiguration: _controller.configuration(ServiceId.gateway),
        hostAgentConfiguration: _controller.configuration(ServiceId.hostAgent),
        globalSettings: _controller.globalSettings,
        networkReadiness: _controller.networkReadiness,
        checkingNetwork: _controller.checkingNetwork,
        networkError: _controller.networkError,
        saving: _controller.savingConfiguration,
        error: _controller.configurationError,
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

    return Column(
      children: <Widget>[
        if (_controller.phase == ServiceTreePhase.failed)
          _StreamFailureBanner(onRetry: _controller.retry),
        if (_controller.replayGap) const _ReplayGapBanner(),
        for (final operation in _controller.activeOperations)
          _OperationStatusBanner(
            operation: operation,
            choosing: _controller.choosing,
            onChoice: _controller.chooseStack,
            cancelling: _controller.isCancellingOperation(operation.id),
            onCancel: _controller.cancelOperation,
          ),
        if (_controller.lastOperation case final operation?)
          _OperationResultBanner(operation: operation),
        if (_controller.controlError case final error?)
          _ControlErrorBanner(
            message: error,
            onRetry: _controller.canRetrySubmission
                ? _controller.retryLastSubmission
                : null,
          ),
        Expanded(
          child: ServiceOverview(
            snapshot: snapshot,
            handshake: widget.session.handshake,
            onOperation: _controller.submitOperation,
            onStackOperation: _controller.submitStackOperation,
            stackBusy: _controller.activeOperations.isNotEmpty,
            gatewayConfigurationWorkspace: configurationWorkspace(
              focusedServiceId: ServiceId.gateway,
              showGlobalSettings: false,
            ),
            hostAgentConfigurationWorkspace: configurationWorkspace(
              focusedServiceId: ServiceId.hostAgent,
              showGlobalSettings: true,
            ),
            loadEvents: _controller.serviceEvents,
            loadAudit: _controller.auditEntries,
            loadLogs: _controller.logs,
            logEvents: _controller.logEvents,
          ),
        ),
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

final class _ReplayGapBanner extends StatelessWidget {
  const _ReplayGapBanner();

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    return Container(
      key: const Key('stream-replay-gap'),
      width: double.infinity,
      color: scheme.tertiaryContainer,
      padding: const EdgeInsets.symmetric(horizontal: 20, vertical: 10),
      child: Row(
        children: <Widget>[
          Icon(Icons.update_disabled, color: scheme.onTertiaryContainer),
          const SizedBox(width: 12),
          Expanded(
            child: Text(
              '部分持久事件已按保留策略清理；快照是当前状态，但事件回放存在缺口。',
              style: TextStyle(color: scheme.onTertiaryContainer),
            ),
          ),
        ],
      ),
    );
  }
}

final class _OperationStatusBanner extends StatelessWidget {
  const _OperationStatusBanner({
    required this.operation,
    required this.choosing,
    required this.onChoice,
    required this.cancelling,
    required this.onCancel,
  });

  final ServiceOperation operation;
  final bool choosing;
  final StackOperationChoiceRequest onChoice;
  final bool cancelling;
  final Future<void> Function(String operationId) onCancel;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final stack = operation.stack;
    final foreground = scheme.onPrimaryContainer;
    return Container(
      key: Key('operation-progress-${operation.id}'),
      width: double.infinity,
      color: scheme.primaryContainer,
      padding: const EdgeInsets.symmetric(horizontal: 20, vertical: 14),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: <Widget>[
          Row(
            children: <Widget>[
              SizedBox(
                width: 20,
                height: 20,
                child: CircularProgressIndicator(
                  value: operation.progress,
                  strokeWidth: 2,
                  color: foreground,
                ),
              ),
              const SizedBox(width: 12),
              Expanded(
                child: Text(
                  '操作 ${operation.status.wireValue} · '
                  '${_actionLabel(operation.action)} · '
                  '${operation.message ?? operation.id}',
                  style: TextStyle(
                    color: foreground,
                    fontWeight: FontWeight.w600,
                  ),
                ),
              ),
              Text(
                '${(operation.progress * 100).round()}%',
                style: TextStyle(
                  color: foreground,
                  fontWeight: FontWeight.w600,
                ),
              ),
              if (operation.status == OperationStatus.queued ||
                  operation.status == OperationStatus.running) ...<Widget>[
                const SizedBox(width: 12),
                Tooltip(
                  message: '仅在尚未进入不可逆进程变更时可取消；进程变更后取消请求会被拒绝。',
                  child: OutlinedButton.icon(
                    key: const Key('cancel-operation'),
                    onPressed: cancelling
                        ? null
                        : () => unawaited(onCancel(operation.id)),
                    icon: cancelling
                        ? const SizedBox.square(
                            dimension: 16,
                            child: CircularProgressIndicator(strokeWidth: 2),
                          )
                        : const Icon(Icons.cancel_outlined),
                    label: const Text('尝试取消'),
                  ),
                ),
              ],
            ],
          ),
          if (operation.status == OperationStatus.queued ||
              operation.status == OperationStatus.running) ...<Widget>[
            const SizedBox(height: 6),
            Text(
              '取消仅在尚未进入不可逆进程变更时生效；进程变更后取消请求会被拒绝。',
              key: const Key('operation-cancel-guidance'),
              style: TextStyle(color: foreground),
            ),
          ],
          if (stack != null) ...<Widget>[
            const SizedBox(height: 12),
            Text(
              '受影响服务：Gateway、Host Agent → Codex app-server',
              key: const Key('stack-affected-services'),
              style: TextStyle(color: foreground),
            ),
            if (operation.action == OperationAction.stopAll) ...<Widget>[
              const SizedBox(height: 6),
              Text(
                '正在进行的 Codex Turn 会随 Host Agent 停止而中断。',
                key: const Key('stack-turn-risk'),
                style: TextStyle(
                  color: foreground,
                  fontWeight: FontWeight.w600,
                ),
              ),
            ],
            const SizedBox(height: 10),
            _StackStepList(steps: stack.steps, foreground: foreground),
            if (operation.status == OperationStatus.waitingForUserChoice &&
                stack.choice != null) ...<Widget>[
              const SizedBox(height: 12),
              _StackChoicePanel(
                prompt: stack.choice!,
                choosing: choosing,
                onChoice: onChoice,
              ),
            ],
          ],
        ],
      ),
    );
  }
}

final class _StackStepList extends StatelessWidget {
  const _StackStepList({required this.steps, required this.foreground});

  final List<StackStep> steps;
  final Color foreground;

  @override
  Widget build(BuildContext context) {
    return Column(
      key: const Key('stack-step-list'),
      children: <Widget>[
        for (final step in steps)
          Padding(
            key: Key('stack-step-${step.stepId}'),
            padding: const EdgeInsets.symmetric(vertical: 3),
            child: Row(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: <Widget>[
                Icon(_stackStepIcon(step.status), size: 18, color: foreground),
                const SizedBox(width: 8),
                Expanded(
                  child: Text(
                    '${_serviceName(step.serviceId)} · '
                    '${_stackStepLabel(step.status)}'
                    '${step.forced ? ' · 已强制停止' : ''}'
                    '${step.message == null ? '' : ' · ${step.message}'}',
                    style: TextStyle(color: foreground),
                  ),
                ),
              ],
            ),
          ),
      ],
    );
  }
}

final class _StackChoicePanel extends StatelessWidget {
  const _StackChoicePanel({
    required this.prompt,
    required this.choosing,
    required this.onChoice,
  });

  final StackChoicePrompt prompt;
  final bool choosing;
  final StackOperationChoiceRequest onChoice;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    return Card(
      key: const Key('stack-choice-panel'),
      elevation: 0,
      color: scheme.surfaceContainerHighest,
      child: Padding(
        padding: const EdgeInsets.all(14),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: <Widget>[
            Text(
              'Host Agent 未在 15 秒内停止。Gateway 尚未停止，操作会继续保持活动状态直到你作出选择。',
              style: TextStyle(
                color: scheme.onSurface,
                fontWeight: FontWeight.w600,
              ),
            ),
            const SizedBox(height: 12),
            Wrap(
              spacing: 10,
              runSpacing: 10,
              children: <Widget>[
                FilledButton.icon(
                  key: const Key('stack-choice-force-stop'),
                  onPressed: choosing
                      ? null
                      : () async {
                          final confirmed = await showDialog<bool>(
                            context: context,
                            builder: (context) => const _StackForceStopDialog(),
                          );
                          if (confirmed == true && context.mounted) {
                            await onChoice(StackChoice.forceStop);
                          }
                        },
                  icon: const Icon(Icons.power_settings_new),
                  label: const Text('Force stop Host Agent 并继续'),
                  style: FilledButton.styleFrom(
                    backgroundColor: scheme.error,
                    foregroundColor: scheme.onError,
                  ),
                ),
                OutlinedButton.icon(
                  key: const Key('stack-choice-continue'),
                  onPressed: choosing
                      ? null
                      : () async {
                          final confirmed = await showDialog<bool>(
                            context: context,
                            builder: (context) => AlertDialog(
                              title: const Text('不停止 Gateway？'),
                              content: const Text(
                                'Host Agent 仍会保持运行，Gateway 不会被停止。'
                                '本次 Stop all 将以 stop-timed-out 结束，'
                                '之后需要单独的 Force Stop 才能清理 Host Agent。',
                              ),
                              actions: <Widget>[
                                TextButton(
                                  onPressed: () =>
                                      Navigator.of(context).pop(false),
                                  child: const Text('返回'),
                                ),
                                FilledButton(
                                  key: const Key('confirm-stack-continue'),
                                  onPressed: () =>
                                      Navigator.of(context).pop(true),
                                  child: const Text('继续且不停止 Gateway'),
                                ),
                              ],
                            ),
                          );
                          if (confirmed == true && context.mounted) {
                            await onChoice(StackChoice.continueWithoutGateway);
                          }
                        },
                  icon: const Icon(Icons.call_split),
                  label: const Text('不停止 Gateway'),
                ),
              ],
            ),
          ],
        ),
      ),
    );
  }
}

final class _StackForceStopDialog extends StatefulWidget {
  const _StackForceStopDialog();

  @override
  State<_StackForceStopDialog> createState() => _StackForceStopDialogState();
}

final class _StackForceStopDialogState extends State<_StackForceStopDialog> {
  final TextEditingController _controller = TextEditingController();
  static const String _phrase = 'force-stop:host-agent';

  @override
  void dispose() {
    _controller.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    return AlertDialog(
      title: const Text('强制停止 Host Agent？'),
      content: SingleChildScrollView(
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          mainAxisSize: MainAxisSize.min,
          children: <Widget>[
            Text(
              'Host Agent 的 Job Object 会终止其进程树，包括嵌套的 Codex app-server。'
              '正在进行的 Turn 会中断。完成后 Stop all 才会继续停止 Gateway。',
              style: TextStyle(color: scheme.onSurfaceVariant),
            ),
            const SizedBox(height: 12),
            Text('输入 $_phrase 以确认：'),
            const SizedBox(height: 8),
            TextField(
              key: const Key('stack-force-confirmation'),
              controller: _controller,
              autocorrect: false,
              enableSuggestions: false,
              onChanged: (_) => setState(() {}),
              decoration: const InputDecoration(border: OutlineInputBorder()),
            ),
          ],
        ),
      ),
      actions: <Widget>[
        TextButton(
          onPressed: () => Navigator.of(context).pop(false),
          child: const Text('取消'),
        ),
        FilledButton(
          key: const Key('confirm-stack-force-stop'),
          onPressed: _controller.text == _phrase
              ? () => Navigator.of(context).pop(true)
              : null,
          style: FilledButton.styleFrom(
            backgroundColor: scheme.error,
            foregroundColor: scheme.onError,
          ),
          child: const Text('确认强制停止'),
        ),
      ],
    );
  }
}

final class _OperationResultBanner extends StatelessWidget {
  const _OperationResultBanner({required this.operation});

  final ServiceOperation operation;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final failed = operation.status != OperationStatus.succeeded;
    final background = failed
        ? scheme.errorContainer
        : scheme.secondaryContainer;
    final foreground = failed
        ? scheme.onErrorContainer
        : scheme.onSecondaryContainer;
    return Container(
      key: const Key('operation-result-banner'),
      width: double.infinity,
      color: background,
      padding: const EdgeInsets.symmetric(horizontal: 20, vertical: 12),
      child: Row(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: <Widget>[
          Icon(
            failed ? Icons.error_outline : Icons.check_circle_outline,
            color: foreground,
          ),
          const SizedBox(width: 12),
          Expanded(
            child: Text(
              '操作结果：${operation.status.wireValue} · '
              '${operation.message ?? operation.id}',
              style: TextStyle(color: foreground),
            ),
          ),
        ],
      ),
    );
  }
}

final class _ControlErrorBanner extends StatelessWidget {
  const _ControlErrorBanner({required this.message, required this.onRetry});

  final String message;
  final Future<void> Function()? onRetry;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    return Container(
      key: const Key('operation-error-banner'),
      width: double.infinity,
      color: scheme.errorContainer,
      padding: const EdgeInsets.symmetric(horizontal: 20, vertical: 12),
      child: Row(
        children: <Widget>[
          Icon(Icons.block, color: scheme.onErrorContainer),
          const SizedBox(width: 12),
          Expanded(
            child: Text(
              message,
              style: TextStyle(color: scheme.onErrorContainer),
            ),
          ),
          if (onRetry != null)
            TextButton(
              key: const Key('retry-operation'),
              onPressed: onRetry,
              child: const Text('按同一操作 ID 重试'),
            ),
        ],
      ),
    );
  }
}

final class _StackControlActions extends StatelessWidget {
  const _StackControlActions({
    required this.snapshot,
    required this.onOperation,
    required this.externallyBusy,
  });

  final ServiceTreeSnapshot snapshot;
  final StackOperationRequest onOperation;
  final bool externallyBusy;

  @override
  Widget build(BuildContext context) {
    final activeServices = snapshot.services
        .where((service) => service.currentOperationId != null)
        .map((service) => _serviceName(service.serviceId))
        .toList(growable: false);
    final busy = externallyBusy || activeServices.isNotEmpty;
    return Wrap(
      spacing: 10,
      runSpacing: 10,
      crossAxisAlignment: WrapCrossAlignment.center,
      children: <Widget>[
        if (busy)
          Semantics(
            label: activeServices.isEmpty
                ? '活动操作：当前 Stack 正在进行'
                : '活动操作：${activeServices.join('、')}',
            child: Chip(
              avatar: const Icon(Icons.sync, size: 18),
              label: Text(
                activeServices.isEmpty
                    ? '活动操作：当前 Stack 正在进行'
                    : '活动操作：${activeServices.join('、')}',
              ),
            ),
          ),
        FilledButton.tonalIcon(
          key: const Key('stack-start-all'),
          onPressed: busy
              ? null
              : () async {
                  final confirmed = await showDialog<bool>(
                    context: context,
                    builder: (context) => _StackConfirmationDialog(
                      snapshot: snapshot,
                      action: OperationAction.startAll,
                    ),
                  );
                  if (confirmed == true) {
                    await onOperation(OperationAction.startAll);
                  }
                },
          icon: const Icon(Icons.play_circle_outline),
          label: const Text('全部启动'),
        ),
        OutlinedButton.icon(
          key: const Key('stack-stop-all'),
          onPressed: busy
              ? null
              : () async {
                  final confirmed = await showDialog<bool>(
                    context: context,
                    builder: (context) => _StackConfirmationDialog(
                      snapshot: snapshot,
                      action: OperationAction.stopAll,
                    ),
                  );
                  if (confirmed == true) {
                    await onOperation(OperationAction.stopAll);
                  }
                },
          icon: const Icon(Icons.stop_circle_outlined),
          label: const Text('全部停止'),
        ),
      ],
    );
  }
}

final class _StackConfirmationDialog extends StatelessWidget {
  const _StackConfirmationDialog({
    required this.snapshot,
    required this.action,
  });

  final ServiceTreeSnapshot snapshot;
  final OperationAction action;

  @override
  Widget build(BuildContext context) {
    final stopping = action == OperationAction.stopAll;
    final activeOperations = snapshot.services
        .where((service) => service.currentOperationId != null)
        .map(
          (service) =>
              '${_serviceName(service.serviceId)}（${service.currentOperationId}）',
        )
        .toList(growable: false);
    return AlertDialog(
      title: Text(stopping ? '全部停止服务栈？' : '全部启动服务栈？'),
      content: SingleChildScrollView(
        child: Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: <Widget>[
            Text(
              stopping
                  ? '停止顺序：Host Agent → Codex app-server → Gateway。'
                        '只有 Gateway 会在这三步都完成后停止。'
                  : '启动顺序：Gateway → Host Agent → Codex app-server。'
                        'Gateway 未健康时不会启动 Host Agent。',
              key: const Key('stack-confirmation-order'),
            ),
            const SizedBox(height: 10),
            const Text(
              '受影响服务：Gateway、Host Agent、Codex app-server。'
              'Codex app-server 是 Host Agent 的活动子节点。',
              key: Key('stack-confirmation-descendants'),
            ),
            if (stopping) ...<Widget>[
              const SizedBox(height: 10),
              Text(
                '正在进行的 Codex Turn 会中断。若 Host Agent 在 15 秒内未停止，'
                '操作会暂停并要求你选择 Force stop 或不停止 Gateway。',
                key: const Key('stack-confirmation-turn-risk'),
                style: TextStyle(
                  color: Theme.of(context).colorScheme.error,
                  fontWeight: FontWeight.w600,
                ),
              ),
            ],
            if (activeOperations.isNotEmpty) ...<Widget>[
              const SizedBox(height: 10),
              Text(
                '当前活动操作：${activeOperations.join('、')}',
                key: const Key('stack-confirmation-active-operations'),
              ),
            ],
          ],
        ),
      ),
      actions: <Widget>[
        TextButton(
          onPressed: () => Navigator.of(context).pop(false),
          child: const Text('取消'),
        ),
        FilledButton(
          key: Key(
            stopping ? 'confirm-stack-stop-all' : 'confirm-stack-start-all',
          ),
          onPressed: () => Navigator.of(context).pop(true),
          child: Text(stopping ? '确认全部停止' : '确认全部启动'),
        ),
      ],
    );
  }
}

final class _RootControlActions extends StatelessWidget {
  const _RootControlActions({required this.service, required this.onOperation});

  final ServiceObservation service;
  final ServiceOperationRequest onOperation;

  @override
  Widget build(BuildContext context) {
    final serviceWire = service.serviceId.wireValue;
    final busy = service.currentOperationId != null;
    final managed = service.instanceKind == InstanceKind.managed;
    final stopTimedOut = service.lifecycleState == LifecycleState.stopTimedOut;
    final canStart =
        !busy &&
        (service.lifecycleState == LifecycleState.stopped ||
            service.lifecycleState == LifecycleState.failed);
    final canStop = !busy && managed && !stopTimedOut;
    final canRestart =
        !busy &&
        !stopTimedOut &&
        (managed ||
            service.lifecycleState == LifecycleState.stopped ||
            service.lifecycleState == LifecycleState.failed);
    final canForce = !busy && managed;

    return Wrap(
      spacing: 10,
      runSpacing: 10,
      children: <Widget>[
        FilledButton.tonalIcon(
          key: Key('operation-start-$serviceWire'),
          onPressed: canStart
              ? () async {
                  await onOperation(service.serviceId, OperationAction.start);
                }
              : null,
          icon: const Icon(Icons.play_arrow),
          label: const Text('启动'),
        ),
        OutlinedButton.icon(
          key: Key('operation-stop-$serviceWire'),
          onPressed: canStop
              ? () async {
                  await _confirmAndRun(
                    context,
                    action: OperationAction.stop,
                    confirmation: serviceWire,
                  );
                }
              : null,
          icon: const Icon(Icons.stop_circle_outlined),
          label: const Text('停止'),
        ),
        OutlinedButton.icon(
          key: Key('operation-restart-$serviceWire'),
          onPressed: canRestart
              ? () async {
                  await _confirmAndRun(
                    context,
                    action: OperationAction.restart,
                    confirmation: serviceWire,
                  );
                }
              : null,
          icon: const Icon(Icons.restart_alt),
          label: const Text('重新启动'),
        ),
        FilledButton.icon(
          key: Key('operation-force-stop-$serviceWire'),
          onPressed: canForce
              ? () async {
                  final confirmed = await showDialog<bool>(
                    context: context,
                    builder: (context) => _ForceStopDialog(service: service),
                  );
                  if (confirmed == true) {
                    await onOperation(
                      service.serviceId,
                      OperationAction.forceStop,
                      confirmation: 'force-stop:$serviceWire',
                    );
                  }
                }
              : null,
          icon: const Icon(Icons.power_settings_new),
          label: const Text('强制停止'),
          style: FilledButton.styleFrom(
            backgroundColor: Theme.of(context).colorScheme.error,
            foregroundColor: Theme.of(context).colorScheme.onError,
          ),
        ),
      ],
    );
  }

  Future<void> _confirmAndRun(
    BuildContext context, {
    required OperationAction action,
    required String confirmation,
  }) async {
    final isRestart = action == OperationAction.restart;
    final serviceName = _serviceName(service.serviceId);
    final hostAgent = service.serviceId == ServiceId.hostAgent;
    final confirmed = await showDialog<bool>(
      context: context,
      builder: (context) {
        return AlertDialog(
          title: Text(isRestart ? '重新启动 $serviceName？' : '停止 $serviceName？'),
          content: Text(
            hostAgent
                ? isRestart
                      ? 'Host Agent 将先执行优雅停止，再等待新实例健康。'
                            '其 Codex app-server 进程树会停止，'
                            'Gateway Connectivity 会中断，'
                            '正在进行的 Codex Turn 会失败。'
                      : '停止 Host Agent 会立即请求优雅关闭。'
                            '其 Codex app-server 进程树会停止，'
                            'Gateway Connectivity 会中断，'
                            '正在进行的 Codex Turn 会失败。'
                : isRestart
                ? 'Gateway 将先执行优雅停止，再等待新实例健康。'
                      '此过程中 Host Agent 的 Gateway Connectivity 会中断，'
                      '并可能中断正在进行的 Codex Turn。'
                : '停止 Gateway 会立即请求优雅关闭。'
                      '这会中断 Host Agent 的 Gateway Connectivity，'
                      '并可能中断正在进行的 Codex Turn。',
          ),
          actions: <Widget>[
            TextButton(
              onPressed: () => Navigator.of(context).pop(false),
              child: const Text('取消'),
            ),
            FilledButton(
              key: const Key('confirm-operation'),
              onPressed: () => Navigator.of(context).pop(true),
              child: Text(isRestart ? '确认重新启动' : '确认停止'),
            ),
          ],
        );
      },
    );
    if (confirmed == true && context.mounted) {
      await onOperation(service.serviceId, action, confirmation: confirmation);
    }
  }
}

final class _AppServerControlActions extends StatelessWidget {
  const _AppServerControlActions({
    required this.service,
    required this.onOperation,
  });

  final ServiceObservation service;
  final ServiceOperationRequest onOperation;

  @override
  Widget build(BuildContext context) {
    final busy = service.currentOperationId != null;
    final stopTimedOut = service.lifecycleState == LifecycleState.stopTimedOut;
    final canRestart =
        !busy &&
        !stopTimedOut &&
        (service.lifecycleState == LifecycleState.failed ||
            service.lifecycleState == LifecycleState.stopped ||
            service.healthState != HealthState.healthy);

    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: <Widget>[
        Align(
          alignment: Alignment.centerLeft,
          child: OutlinedButton.icon(
            key: const Key('operation-restart-codex-app-server'),
            onPressed: canRestart
                ? () async {
                    final confirmed = await showDialog<bool>(
                      context: context,
                      builder: (context) => AlertDialog(
                        title: const Text('重新启动 Codex app-server？'),
                        content: const Text(
                          'Host Agent 将关闭 stdin 请求 app-server 优雅退出，并等待 15 秒。'
                          '正在进行的 Codex Turn 会中断。'
                          '超时不会强制停止，也不会按 PID 控制；'
                          '旧 generation 会保留，请重新启动或强制停止 Host Agent。',
                        ),
                        actions: <Widget>[
                          TextButton(
                            onPressed: () => Navigator.of(context).pop(false),
                            child: const Text('取消'),
                          ),
                          FilledButton(
                            key: const Key('confirm-operation'),
                            onPressed: () => Navigator.of(context).pop(true),
                            child: const Text('确认重新启动'),
                          ),
                        ],
                      ),
                    );
                    if (confirmed == true && context.mounted) {
                      await onOperation(
                        ServiceId.codexAppServer,
                        OperationAction.restart,
                        confirmation: 'codex-app-server',
                      );
                    }
                  }
                : null,
            icon: const Icon(Icons.restart_alt),
            label: const Text('重新启动 app-server'),
          ),
        ),
        const SizedBox(height: 12),
        _AppServerUnsupportedHelp(service: service),
      ],
    );
  }
}

final class _AppServerUnsupportedHelp extends StatelessWidget {
  const _AppServerUnsupportedHelp({required this.service});

  final ServiceObservation service;

  @override
  Widget build(BuildContext context) {
    final stalled = service.lifecycleState == LifecycleState.stopTimedOut;
    return Container(
      key: const Key('app-server-unsupported-help'),
      padding: const EdgeInsets.all(14),
      decoration: BoxDecoration(
        color: Theme.of(context).colorScheme.surfaceContainerHighest
            .withValues(alpha: 0.55),
        borderRadius: BorderRadius.circular(12),
      ),
      child: Text(
        stalled
            ? 'Codex app-server 由 Host Agent 独占；直接启动、停止或强制停止不可用。'
                  '优雅停止已超时，旧 generation 仍在运行，请重新启动或强制停止 Host Agent。'
            : 'Codex app-server 由 Host Agent 独占；直接启动、停止或强制停止不可用。'
                  '仅支持确认后重新启动，超时也不会由 Supervisor 按 PID 强制终止。',
        style: Theme.of(context).textTheme.bodySmall,
      ),
    );
  }
}

final class _ForceStopDialog extends StatefulWidget {
  const _ForceStopDialog({required this.service});

  final ServiceObservation service;

  @override
  State<_ForceStopDialog> createState() => _ForceStopDialogState();
}

final class _ForceStopDialogState extends State<_ForceStopDialog> {
  final TextEditingController _controller = TextEditingController();

  String get _phrase => 'force-stop:${widget.service.serviceId.wireValue}';

  bool get _confirmed => _controller.text == _phrase;

  @override
  void dispose() {
    _controller.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final serviceName = _serviceName(widget.service.serviceId);
    final hostAgent = widget.service.serviceId == ServiceId.hostAgent;
    return AlertDialog(
      title: Text('强制停止 $serviceName？'),
      content: SingleChildScrollView(
        child: Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: <Widget>[
            Text(
              hostAgent
                  ? '强制停止不会等待优雅停止，会立即终止 Host Agent 及其 Codex app-server 进程树。'
                        'Gateway Connectivity 将立即中断，正在进行的 Codex Turn 会失败。'
                  : '强制停止不会等待优雅停止，会立即终止 Gateway 及其托管进程树。'
                        'Host Agent 的 Gateway Connectivity 将立即中断，'
                        '正在进行的 Codex Turn 也可能失败。',
              style: TextStyle(color: scheme.error),
            ),
            const SizedBox(height: 16),
            Text('请输入 $_phrase 以确认：'),
            const SizedBox(height: 8),
            TextField(
              key: const Key('force-stop-confirmation'),
              controller: _controller,
              autofocus: true,
              onChanged: (_) => setState(() {}),
              decoration: InputDecoration(
                border: const OutlineInputBorder(),
                hintText: _phrase,
              ),
            ),
          ],
        ),
      ),
      actions: <Widget>[
        TextButton(
          onPressed: () => Navigator.of(context).pop(false),
          child: const Text('取消'),
        ),
        FilledButton(
          key: const Key('confirm-force-stop'),
          onPressed: _confirmed ? () => Navigator.of(context).pop(true) : null,
          style: FilledButton.styleFrom(
            backgroundColor: scheme.error,
            foregroundColor: scheme.onError,
          ),
          child: const Text('强制停止'),
        ),
      ],
    );
  }
}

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
                          '独立观察进程生命周期与健康探测证据；控制仅作用于已声明服务。',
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
              if (onStackOperation != null) ...<Widget>[
                const SizedBox(height: 14),
                _StackControlActions(
                  snapshot: snapshot,
                  onOperation: onStackOperation!,
                  externallyBusy: stackBusy,
                ),
              ],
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
          ..sort(_compareServices);
    final presentation = _ServicePresentation.forObservation(service);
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
  final _ServicePresentation presentation;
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
    final scheme = Theme.of(context).colorScheme;
    final service = widget.service;
    final presentation = widget.presentation;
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

    final hasControls = widget.onOperation != null;
    return Semantics(
      container: true,
      excludeSemantics: false,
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
                  if (widget.depth > 0) ...<Widget>[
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
                  if (hasControls)
                    Chip(
                      avatar: Icon(
                        service.serviceId == ServiceId.codexAppServer
                            ? Icons.restart_alt
                            : Icons.tune,
                        size: 16,
                      ),
                      label: Text(
                        service.serviceId == ServiceId.codexAppServer
                            ? '仅重启'
                            : '安全控制',
                      ),
                    )
                  else
                    const Chip(
                      avatar: Icon(Icons.visibility_outlined, size: 16),
                      label: Text('只读观察'),
                    ),
                ],
              ),
              const SizedBox(height: 18),
              DefaultTabController(
                length: _ServiceDetailTab.values.length,
                child: TabBar(
                  key: Key('service-tabs-${service.serviceId.wireValue}'),
                  isScrollable: true,
                  tabAlignment: TabAlignment.start,
                  dividerColor: scheme.outlineVariant,
                  onTap: (index) {
                    setState(() => _tab = _ServiceDetailTab.values[index]);
                  },
                  tabs: <Widget>[
                    Tab(
                      key: Key(
                        'service-tab-overview-${service.serviceId.wireValue}',
                      ),
                      icon: const Icon(Icons.dashboard_outlined),
                      text: '概览',
                    ),
                    Tab(
                      key: Key(
                        'service-tab-events-${service.serviceId.wireValue}',
                      ),
                      icon: const Icon(Icons.timeline),
                      text: '事件',
                    ),
                    Tab(
                      key: Key(
                        'service-tab-logs-${service.serviceId.wireValue}',
                      ),
                      icon: const Icon(Icons.receipt_long_outlined),
                      text: '日志',
                    ),
                    Tab(
                      key: Key(
                        'service-tab-configuration-${service.serviceId.wireValue}',
                      ),
                      icon: const Icon(Icons.settings_outlined),
                      text: '配置',
                    ),
                  ],
                ),
              ),
              const SizedBox(height: 18),
              _serviceTabBody(context, presentation, hasControls),
            ],
          ),
        ),
      ),
    );
  }

  Widget _serviceTabBody(
    BuildContext context,
    _ServicePresentation presentation,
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
              _StateTile(
                label: '运行状态',
                value: service.lifecycleState.wireValue,
              ),
              _StateTile(
                label: '健康状态',
                value: service.healthState.wireValue,
                accent: presentation.color,
              ),
              _StateTile(label: '期望状态', value: service.desiredState.wireValue),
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
          if (service.instanceKind == InstanceKind.unmanaged) ...<Widget>[
            const SizedBox(height: 14),
            _UnmanagedGuidance(service: service),
          ],
          if (hasControls) ...<Widget>[
            const SizedBox(height: 18),
            if (service.serviceId == ServiceId.codexAppServer)
              _AppServerControlActions(
                service: service,
                onOperation: widget.onOperation!,
              )
            else
              _RootControlActions(
                service: service,
                onOperation: widget.onOperation!,
              ),
          ],
          const SizedBox(height: 18),
          _ServiceAbout(service: service, handshake: widget.handshake),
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
              const _ServiceTabUnavailable(message: 'Gateway 配置当前不可用。'),
        ServiceId.hostAgent =>
          widget.hostAgentConfigurationWorkspace ??
              const _ServiceTabUnavailable(message: 'Host Agent 配置当前不可用。'),
        ServiceId.codexAppServer => const _ServiceTabUnavailable(
          key: Key('app-server-configuration-guidance'),
          message:
              'Codex app-server 没有独立 Service Configuration。'
              '请在其拥有者 Host Agent 的“配置”标签中修改 Codex CLI 路径，并通过重启生效。',
        ),
      },
    };
  }
}

final class _ServiceTabUnavailable extends StatelessWidget {
  const _ServiceTabUnavailable({super.key, required this.message});

  final String message;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    return Container(
      padding: const EdgeInsets.all(14),
      decoration: BoxDecoration(
        color: scheme.surfaceContainerHighest,
        borderRadius: BorderRadius.circular(12),
      ),
      child: Text(message, style: TextStyle(color: scheme.onSurfaceVariant)),
    );
  }
}

final class _ServiceAbout extends StatelessWidget {
  const _ServiceAbout({required this.service, required this.handshake});

  final ServiceObservation service;
  final SessionHandshake? handshake;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final version = handshake?.supervisorVersion ?? 'unavailable';
    final protocolVersion =
        handshake?.protocolVersion ?? operationsProtocolVersion;
    final protocolMajor = handshake?.protocolMajor ?? operationsProtocolMajor;
    return Container(
      key: Key('service-about-${service.serviceId.wireValue}'),
      padding: const EdgeInsets.all(14),
      decoration: BoxDecoration(
        color: scheme.surfaceContainerHighest.withValues(alpha: 0.55),
        borderRadius: BorderRadius.circular(12),
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: <Widget>[
          Text('关于', style: Theme.of(context).textTheme.titleMedium),
          const SizedBox(height: 6),
          Text(
            '${_serviceName(service.serviceId)} · ${_serviceDescription(service.serviceId)}',
          ),
          const SizedBox(height: 8),
          Text('Supervisor 版本：$version'),
          Text('组件版本（Suite）：$version'),
          Text('Operations Protocol：$protocolVersion (major $protocolMajor)'),
          Text('服务标识：${service.serviceId.wireValue}'),
          if (service.instanceId case final instanceId?)
            Text('实例 ID：$instanceId'),
        ],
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

final class _UnmanagedGuidance extends StatelessWidget {
  const _UnmanagedGuidance({required this.service});

  final ServiceObservation service;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final appServer = service.serviceId == ServiceId.codexAppServer;
    final instruction = appServer
        ? '该 Codex app-server 不是由 Service Supervisor 控制的 Managed Instance。'
              '请通过其拥有者 Host Agent 手动停止或重启，并刷新确认状态。'
              'Supervisor 不会按 PID 强制结束、收养或控制外部进程。'
        : '该进程不是由 Service Supervisor 启动。请手动停止该外部实例，刷新并确认它已退出，'
              '然后点击“启动”，由 Supervisor 以 Managed Instance 重新启动。'
              'Supervisor 不会按 PID 强制结束、收养或控制外部进程。';
    return Container(
      key: Key('unmanaged-guidance-${service.serviceId.wireValue}'),
      padding: const EdgeInsets.all(12),
      decoration: BoxDecoration(
        color: scheme.tertiaryContainer,
        borderRadius: BorderRadius.circular(10),
      ),
      child: Row(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: <Widget>[
          Icon(Icons.info_outline, color: scheme.onTertiaryContainer),
          const SizedBox(width: 10),
          Expanded(
            child: Text(
              instruction,
              style: TextStyle(color: scheme.onTertiaryContainer),
            ),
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
  unmanaged,
  unknown;

  factory _ServicePresentation.forObservation(ServiceObservation service) {
    if (service.lifecycleState == LifecycleState.stopped &&
        service.desiredState == DesiredState.stopped) {
      return _ServicePresentation.stopped;
    }
    if (service.instanceKind == InstanceKind.unmanaged) {
      return _ServicePresentation.unmanaged;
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
    _ServicePresentation.unmanaged => '外部实例',
    _ServicePresentation.unknown => '状态未知',
  };

  IconData get icon => switch (this) {
    _ServicePresentation.healthy => Icons.check_circle_outline,
    _ServicePresentation.unhealthy => Icons.error,
    _ServicePresentation.stopped => Icons.stop_circle_outlined,
    _ServicePresentation.unmanaged => Icons.link_off,
    _ServicePresentation.unknown => Icons.help_outline,
  };

  Color get color => switch (this) {
    _ServicePresentation.healthy => const Color(0xFF16784A),
    _ServicePresentation.unhealthy => const Color(0xFFB3261E),
    _ServicePresentation.stopped => const Color(0xFF5F6368),
    _ServicePresentation.unmanaged => const Color(0xFF9A6700),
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

String _serviceDescription(ServiceId serviceId) => switch (serviceId) {
  ServiceId.gateway => '本机 Web Control Plane 与 Host Agent 连接入口。',
  ServiceId.hostAgent => '维护 Gateway 连接，并由 Host Agent 独占管理 Codex app-server。',
  ServiceId.codexAppServer =>
    '执行 Codex Turn、由 Host Agent 控制生命周期的嵌套 Managed Service。',
};

int _compareServices(ServiceObservation left, ServiceObservation right) {
  int rank(ServiceId id) => switch (id) {
    ServiceId.gateway => 0,
    ServiceId.hostAgent => 1,
    ServiceId.codexAppServer => 2,
  };
  return rank(left.serviceId).compareTo(rank(right.serviceId));
}

IconData _stackStepIcon(StackStepStatus status) => switch (status) {
  StackStepStatus.pending => Icons.schedule,
  StackStepStatus.running => Icons.sync,
  StackStepStatus.succeeded => Icons.check_circle_outline,
  StackStepStatus.failed => Icons.error_outline,
  StackStepStatus.skipped => Icons.skip_next,
  StackStepStatus.stopTimedOut => Icons.timer_off_outlined,
  StackStepStatus.cancelled => Icons.cancel_outlined,
};

String _stackStepLabel(StackStepStatus status) => switch (status) {
  StackStepStatus.pending => '等待',
  StackStepStatus.running => '进行中',
  StackStepStatus.succeeded => '已完成',
  StackStepStatus.failed => '失败',
  StackStepStatus.skipped => '已跳过',
  StackStepStatus.stopTimedOut => '停止超时',
  StackStepStatus.cancelled => '已取消',
};

String _actionLabel(OperationAction action) => switch (action) {
  OperationAction.inspect => '检查',
  OperationAction.start => '启动',
  OperationAction.stop => '停止',
  OperationAction.restart => '重新启动',
  OperationAction.forceStop => '强制停止',
  OperationAction.rollback => '回滚',
  OperationAction.startAll => '全部启动',
  OperationAction.stopAll => '全部停止',
};
