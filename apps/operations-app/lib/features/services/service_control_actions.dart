import 'package:forui/forui.dart';
import 'package:material_ui/material_ui.dart';
import 'package:operations_protocol/operations_protocol.dart'
    hide ServiceOperationRequest;

import '../../theme/app_theme.dart';
import 'service_confirmation_dialogs.dart';
import 'service_presentation.dart';

final class StackControlActions extends StatelessWidget {
  const StackControlActions({
    super.key,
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
        .map((service) => serviceName(service.serviceId))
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
            child: FBadge(
              variant: FBadgeVariant.secondary,
              child: Row(
                mainAxisSize: MainAxisSize.min,
                children: <Widget>[
                  const Icon(FLucideIcons.refreshCw, size: 14),
                  const SizedBox(width: 6),
                  Text(
                    activeServices.isEmpty
                        ? '活动操作：当前 Stack 正在进行'
                        : '活动操作：${activeServices.join('、')}',
                  ),
                ],
              ),
            ),
          ),
        FButton(
          key: const Key('stack-start-all'),
          variant: FButtonVariant.secondary,
          size: FButtonSizeVariant.sm,
          mainAxisSize: MainAxisSize.min,
          onPress: busy
              ? null
              : () async {
                  final confirmed = await showFDialog<bool>(
                    context: context,
                    builder: (context, style, animation) =>
                        StackConfirmationDialog(
                          snapshot: snapshot,
                          action: OperationAction.startAll,
                          animation: animation,
                        ),
                  );
                  if (confirmed == true) {
                    await onOperation(OperationAction.startAll);
                  }
                },
          prefix: const Icon(FLucideIcons.play),
          child: const Text('全部启动'),
        ),
        FButton(
          key: const Key('stack-stop-all'),
          variant: FButtonVariant.outline,
          size: FButtonSizeVariant.sm,
          mainAxisSize: MainAxisSize.min,
          onPress: busy
              ? null
              : () async {
                  final confirmed = await showFDialog<bool>(
                    context: context,
                    builder: (context, style, animation) =>
                        StackConfirmationDialog(
                          snapshot: snapshot,
                          action: OperationAction.stopAll,
                          animation: animation,
                        ),
                  );
                  if (confirmed == true) {
                    await onOperation(OperationAction.stopAll);
                  }
                },
          prefix: const Icon(FLucideIcons.circleStop),
          child: const Text('全部停止'),
        ),
      ],
    );
  }
}

final class RootControlActions extends StatelessWidget {
  const RootControlActions({
    super.key,
    required this.service,
    required this.onOperation,
  });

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
    final startMode =
        service.lifecycleState == LifecycleState.stopped ||
        service.lifecycleState == LifecycleState.failed;
    final canTogglePower = startMode ? canStart : canStop;

    return Wrap(
      spacing: 7,
      runSpacing: 7,
      children: <Widget>[
        FButton(
          key: Key(
            startMode
                ? 'operation-start-$serviceWire'
                : 'operation-stop-$serviceWire',
          ),
          variant: FButtonVariant.secondary,
          size: FButtonSizeVariant.sm,
          mainAxisSize: MainAxisSize.min,
          onPress: canTogglePower
              ? () async {
                  if (startMode) {
                    await onOperation(service.serviceId, OperationAction.start);
                  } else {
                    await _confirmAndRun(
                      context,
                      action: OperationAction.stop,
                      confirmation: serviceWire,
                    );
                  }
                }
              : null,
          prefix: Icon(startMode ? FLucideIcons.play : FLucideIcons.circleStop),
          child: Text(startMode ? '启动' : '停止'),
        ),
        FButton(
          key: Key('operation-restart-$serviceWire'),
          variant: FButtonVariant.outline,
          size: FButtonSizeVariant.sm,
          mainAxisSize: MainAxisSize.min,
          onPress: canRestart
              ? () async {
                  await _confirmAndRun(
                    context,
                    action: OperationAction.restart,
                    confirmation: serviceWire,
                  );
                }
              : null,
          prefix: const Icon(FLucideIcons.rotateCcw),
          child: const Text('重启'),
        ),
        FButton(
          key: Key('operation-force-stop-$serviceWire'),
          variant: FButtonVariant.destructive,
          size: FButtonSizeVariant.sm,
          mainAxisSize: MainAxisSize.min,
          onPress: canForce
              ? () async {
                  final confirmed = await showFDialog<bool>(
                    context: context,
                    builder: (context, style, animation) =>
                        ForceStopDialog(service: service, animation: animation),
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
          prefix: const Icon(FLucideIcons.power),
          child: const Text('强制停止'),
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
    final displayName = serviceName(service.serviceId);
    final hostAgent = service.serviceId == ServiceId.hostAgent;
    final confirmed = await showFDialog<bool>(
      context: context,
      builder: (context, style, animation) => FDialog(
        animation: animation,
        builder: (context, style) => Padding(
          padding: const EdgeInsets.all(24),
          child: Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: <Widget>[
              Text(
                isRestart ? '重新启动 $displayName？' : '停止 $displayName？',
                style: style.titleTextStyle,
              ),
              const SizedBox(height: 8),
              Text(
                hostAgent
                    ? isRestart
                          ? '本机助手将先执行优雅停止，再等待新实例健康。'
                                '其 Codex 引擎进程树会停止，'
                                '网关连接会中断，'
                                '正在进行的 Codex 任务会失败。'
                          : '停止本机助手会立即请求优雅关闭。'
                                '其 Codex 引擎进程树会停止，'
                                '网关连接会中断，'
                                '正在进行的 Codex 任务会失败。'
                    : isRestart
                    ? '网关将先执行优雅停止，再等待新实例健康。'
                          '此过程中本机助手的网关连接会中断，'
                          '并可能中断正在进行的 Codex 任务。'
                    : '停止网关会立即请求优雅关闭。'
                          '这会中断本机助手的网关连接，'
                          '并可能中断正在进行的 Codex 任务。',
                style: style.bodyTextStyle,
              ),
              const SizedBox(height: 20),
              Row(
                mainAxisAlignment: MainAxisAlignment.end,
                children: <Widget>[
                  FButton(
                    variant: FButtonVariant.outline,
                    mainAxisSize: MainAxisSize.min,
                    onPress: () => Navigator.of(context).pop(false),
                    child: const Text('取消'),
                  ),
                  const SizedBox(width: 8),
                  FButton(
                    key: const Key('confirm-operation'),
                    mainAxisSize: MainAxisSize.min,
                    onPress: () => Navigator.of(context).pop(true),
                    child: Text(isRestart ? '确认重新启动' : '确认停止'),
                  ),
                ],
              ),
            ],
          ),
        ),
      ),
    );
    if (confirmed == true && context.mounted) {
      await onOperation(service.serviceId, action, confirmation: confirmation);
    }
  }
}

final class AppServerControlActions extends StatelessWidget {
  const AppServerControlActions({
    super.key,
    required this.service,
    required this.onOperation,
    this.compact = false,
  });

  final ServiceObservation service;
  final ServiceOperationRequest onOperation;
  final bool compact;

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
          child: FButton(
            key: const Key('operation-restart-codex-app-server'),
            variant: FButtonVariant.outline,
            size: FButtonSizeVariant.sm,
            mainAxisSize: MainAxisSize.min,
            onPress: canRestart
                ? () async {
                    final confirmed = await showFDialog<bool>(
                      context: context,
                      builder: (context, style, animation) => FDialog(
                        animation: animation,
                        builder: (context, style) => Padding(
                          padding: const EdgeInsets.all(24),
                          child: Column(
                            mainAxisSize: MainAxisSize.min,
                            crossAxisAlignment: CrossAxisAlignment.stretch,
                            children: <Widget>[
                              Text(
                                '重新启动 Codex 引擎？',
                                style: style.titleTextStyle,
                              ),
                              const SizedBox(height: 8),
                              Text(
                                '本机助手将关闭 stdin 请求 app-server 优雅退出，并等待 15 秒。'
                                '正在进行的 Codex 任务会中断。'
                                '超时不会强制停止，也不会按 PID 控制；'
                                '旧 generation 会保留，请重新启动或强制停止本机助手。',
                                style: style.bodyTextStyle,
                              ),
                              const SizedBox(height: 20),
                              Row(
                                mainAxisAlignment: MainAxisAlignment.end,
                                children: <Widget>[
                                  FButton(
                                    variant: FButtonVariant.outline,
                                    mainAxisSize: MainAxisSize.min,
                                    onPress: () =>
                                        Navigator.of(context).pop(false),
                                    child: const Text('取消'),
                                  ),
                                  const SizedBox(width: 8),
                                  FButton(
                                    key: const Key('confirm-operation'),
                                    mainAxisSize: MainAxisSize.min,
                                    onPress: () =>
                                        Navigator.of(context).pop(true),
                                    child: const Text('确认重新启动'),
                                  ),
                                ],
                              ),
                            ],
                          ),
                        ),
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
            prefix: const Icon(FLucideIcons.rotateCcw),
            child: const Text('重启 Codex 引擎'),
          ),
        ),
        if (!compact) ...<Widget>[
          const SizedBox(height: 12),
          AppServerUnsupportedHelp(service: service),
        ],
      ],
    );
  }
}

final class AppServerUnsupportedHelp extends StatelessWidget {
  const AppServerUnsupportedHelp({super.key, required this.service});

  final ServiceObservation service;

  @override
  Widget build(BuildContext context) {
    final stalled = service.lifecycleState == LifecycleState.stopTimedOut;
    return FAlert(
      key: const Key('app-server-unsupported-help'),
      icon: const Icon(FLucideIcons.info),
      title: Text(
        stalled
            ? 'Codex 引擎由本机助手独占；直接启动、停止或强制停止不可用。'
                  '优雅停止已超时，旧 generation 仍在运行，请重新启动或强制停止本机助手。'
            : 'Codex 引擎由本机助手独占；直接启动、停止或强制停止不可用。'
                  '仅支持确认后重新启动，超时也不会由 Supervisor 按 PID 强制终止。',
      ),
    );
  }
}

final class StackSummaryChip extends StatelessWidget {
  const StackSummaryChip({super.key, required this.summary});

  final StackSummary summary;

  @override
  Widget build(BuildContext context) {
    final theme = FTheme.of(context);
    final statusColors = theme.statusColors;
    final (label, color, icon) = switch (summary) {
      StackSummary.healthy => (
        '整体正常',
        statusColors.running,
        FLucideIcons.circleCheck,
      ),
      StackSummary.unhealthy => (
        '整体异常',
        statusColors.stopped,
        FLucideIcons.circleAlert,
      ),
      StackSummary.stopped => (
        '整体已停止',
        statusColors.unknown,
        FLucideIcons.circleStop,
      ),
      StackSummary.degraded => (
        '有服务需处理',
        statusColors.degraded,
        FLucideIcons.triangleAlert,
      ),
      StackSummary.unknown => (
        '状态待确认',
        statusColors.degraded,
        FLucideIcons.circleQuestionMark,
      ),
    };
    return FBadge(
      variant: FBadgeVariant.outline,
      child: Row(
        mainAxisSize: MainAxisSize.min,
        children: <Widget>[
          Icon(icon, color: color, size: 15),
          const SizedBox(width: 6),
          Text(label),
        ],
      ),
    );
  }
}
