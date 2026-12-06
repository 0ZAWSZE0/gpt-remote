import 'dart:async';

import 'package:forui/forui.dart';
import 'package:material_ui/material_ui.dart';
import 'package:operations_protocol/operations_protocol.dart';

import '../../notifications/app_notifications.dart';
import '../../theme/app_theme.dart';
import 'service_confirmation_dialogs.dart';
import 'service_presentation.dart';

AppNotificationTone operationNotificationTone(OperationStatus status) {
  return switch (status) {
    OperationStatus.succeeded => AppNotificationTone.success,
    OperationStatus.cancelled => AppNotificationTone.warning,
    OperationStatus.queued ||
    OperationStatus.running ||
    OperationStatus.waitingForUserChoice => AppNotificationTone.info,
    OperationStatus.failed ||
    OperationStatus.stopTimedOut => AppNotificationTone.error,
  };
}

String operationNotificationMessage(ServiceOperation operation) {
  final action = switch (operation.action) {
    OperationAction.start => '启动',
    OperationAction.stop => '停止',
    OperationAction.restart => '重启',
    OperationAction.forceStop => '强制停止',
    OperationAction.inspect => '检查',
    OperationAction.rollback => '回滚',
    OperationAction.startAll => '全部启动',
    OperationAction.stopAll => '全部停止',
  };
  final target = operation.serviceId == null
      ? ''
      : switch (operation.serviceId!) {
          ServiceId.gateway => '网关',
          ServiceId.hostAgent => '本机助手',
          ServiceId.codexAppServer => 'Codex 引擎',
        };
  final subject = operation.serviceId == null ? action : '$action$target';
  return switch (operation.status) {
    OperationStatus.succeeded => '$subject成功',
    OperationStatus.cancelled => '$subject已取消',
    OperationStatus.stopTimedOut => '$subject超时，需要使用强制停止。',
    OperationStatus.failed =>
      '$subject失败${operation.message == null ? '' : ' · ${operation.message}'}',
    OperationStatus.queued => '$subject已排队',
    OperationStatus.running => '$subject进行中',
    OperationStatus.waitingForUserChoice => '$subject等待选择',
  };
}

final class ObservationFailureBanner extends StatelessWidget {
  const ObservationFailureBanner({
    super.key,
    required this.message,
    required this.onRetry,
  });

  final String message;
  final VoidCallback onRetry;

  @override
  Widget build(BuildContext context) {
    final theme = FTheme.of(context);
    return Center(
      child: ConstrainedBox(
        constraints: const BoxConstraints(maxWidth: 560),
        child: FCard(
          child: Padding(
            padding: const EdgeInsets.all(24),
            child: Column(
              mainAxisSize: MainAxisSize.min,
              children: <Widget>[
                Icon(
                  FLucideIcons.cloudOff,
                  size: 40,
                  color: theme.colors.destructive,
                ),
                const SizedBox(height: 12),
                Text(
                  '服务树观察流不可用',
                  style: theme.typography.display.lg.copyWith(
                    color: theme.colors.foreground,
                    fontWeight: FontWeight.w600,
                  ),
                ),
                const SizedBox(height: 8),
                SelectableText(
                  message,
                  textAlign: TextAlign.center,
                  style: theme.typography.body.md.copyWith(
                    color: theme.colors.mutedForeground,
                  ),
                ),
                const SizedBox(height: 20),
                FButton(
                  mainAxisSize: MainAxisSize.min,
                  onPress: onRetry,
                  prefix: const Icon(FLucideIcons.refreshCw),
                  child: const Text('重新订阅'),
                ),
              ],
            ),
          ),
        ),
      ),
    );
  }
}

final class StreamFailureNotice extends StatelessWidget {
  const StreamFailureNotice({super.key, required this.onRetry});

  final VoidCallback onRetry;

  @override
  Widget build(BuildContext context) {
    return FAlert(
      key: const Key('stream-failure-notice'),
      variant: FAlertVariant.destructive,
      icon: const Icon(FLucideIcons.wifiOff),
      title: const Text('实时更新已中断'),
      subtitle: Row(
        children: <Widget>[
          const Expanded(child: Text('当前显示最后一次快照。')),
          const SizedBox(width: 8),
          FButton(
            variant: FButtonVariant.outline,
            size: FButtonSizeVariant.sm,
            mainAxisSize: MainAxisSize.min,
            onPress: onRetry,
            child: const Text('重新订阅'),
          ),
        ],
      ),
    );
  }
}

final class ReplayGapNotice extends StatelessWidget {
  const ReplayGapNotice({super.key});

  @override
  Widget build(BuildContext context) {
    final theme = FTheme.of(context);
    return FAlert(
      key: const Key('stream-replay-gap'),
      icon: Icon(FLucideIcons.history, color: theme.statusColors.degraded),
      title: const Text('事件回放存在缺口'),
      subtitle: const Text('部分历史事件已清理，当前快照仍代表最新状态。'),
    );
  }
}

final class OperationStatusBanner extends StatelessWidget {
  const OperationStatusBanner({
    super.key,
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
    final theme = FTheme.of(context);
    final stack = operation.stack;
    final foreground = theme.colors.foreground;
    final canCancel =
        operation.status == OperationStatus.queued ||
        operation.status == OperationStatus.running;
    return SizedBox(
      width: double.infinity,
      child: FCard(
        key: Key('operation-progress-${operation.id}'),
        child: Padding(
          padding: const EdgeInsets.fromLTRB(14, 12, 14, 12),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: <Widget>[
              Row(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: <Widget>[
                  const Padding(
                    padding: EdgeInsets.only(top: 2),
                    child: FCircularProgress(
                      size: FCircularProgressSizeVariant.sm,
                    ),
                  ),
                  const SizedBox(width: 10),
                  Expanded(
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: <Widget>[
                        Text(
                          operationNotificationMessage(operation),
                          style: theme.typography.body.md.copyWith(
                            color: foreground,
                            fontWeight: FontWeight.w600,
                          ),
                        ),
                        const SizedBox(height: 2),
                        Text(
                          '操作完成后会自动收起',
                          style: theme.typography.body.xs.copyWith(
                            color: theme.colors.mutedForeground,
                          ),
                        ),
                      ],
                    ),
                  ),
                  const SizedBox(width: 8),
                  TweenAnimationBuilder<double>(
                    tween: Tween<double>(
                      end: operation.progress.clamp(0.0, 1.0),
                    ),
                    duration: const Duration(milliseconds: 280),
                    curve: Curves.easeOutCubic,
                    builder: (context, animatedProgress, _) => Text(
                      '${(animatedProgress * 100).round()}%',
                      style: theme.typography.body.md.copyWith(
                        color: theme.colors.primary,
                        fontWeight: FontWeight.w600,
                        fontFeatures: const <FontFeature>[
                          FontFeature.tabularFigures(),
                        ],
                      ),
                    ),
                  ),
                ],
              ),
              const SizedBox(height: 8),
              FDeterminateProgress(value: operation.progress.clamp(0.0, 1.0)),
              if (canCancel) ...<Widget>[
                const SizedBox(height: 8),
                Text(
                  '取消仅在尚未进入不可逆进程变更时生效；进程变更后取消请求会被拒绝。',
                  key: const Key('operation-cancel-guidance'),
                  style: theme.typography.body.xs.copyWith(
                    color: theme.colors.mutedForeground,
                  ),
                ),
                const SizedBox(height: 6),
                Align(
                  alignment: Alignment.centerRight,
                  child: FTooltip(
                    tipBuilder: (context, _) =>
                        const Text('仅在尚未进入不可逆进程变更时可取消；进程变更后取消请求会被拒绝。'),
                    child: FButton(
                      key: const Key('cancel-operation'),
                      variant: FButtonVariant.outline,
                      size: FButtonSizeVariant.sm,
                      mainAxisSize: MainAxisSize.min,
                      onPress: cancelling
                          ? null
                          : () => unawaited(onCancel(operation.id)),
                      prefix: cancelling
                          ? const FCircularProgress(
                              size: FCircularProgressSizeVariant.sm,
                            )
                          : const Icon(FLucideIcons.circleX),
                      child: const Text('尝试取消'),
                    ),
                  ),
                ),
              ],
              if (stack != null) ...<Widget>[
                const SizedBox(height: 10),
                Text(
                  '受影响服务：网关、本机助手 → Codex 引擎',
                  key: const Key('stack-affected-services'),
                  style: theme.typography.body.sm.copyWith(color: foreground),
                ),
                if (operation.action == OperationAction.stopAll) ...<Widget>[
                  const SizedBox(height: 6),
                  Text(
                    '正在进行的 Codex 任务会随本机助手停止而中断。',
                    key: const Key('stack-turn-risk'),
                    style: theme.typography.body.sm.copyWith(
                      color: foreground,
                      fontWeight: FontWeight.w600,
                    ),
                  ),
                ],
                const SizedBox(height: 8),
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
        ),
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
                    '${serviceName(step.serviceId)} · '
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
    final theme = FTheme.of(context);
    return FCard(
      key: const Key('stack-choice-panel'),
      child: Padding(
        padding: const EdgeInsets.all(14),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: <Widget>[
            Text(
              '本机助手未在 15 秒内停止。网关尚未停止，操作会继续保持活动状态直到你作出选择。',
              style: theme.typography.body.md.copyWith(
                color: theme.colors.foreground,
                fontWeight: FontWeight.w600,
              ),
            ),
            const SizedBox(height: 12),
            Wrap(
              spacing: 10,
              runSpacing: 10,
              children: <Widget>[
                FButton(
                  key: const Key('stack-choice-force-stop'),
                  variant: FButtonVariant.destructive,
                  mainAxisSize: MainAxisSize.min,
                  onPress: choosing
                      ? null
                      : () async {
                          final confirmed = await showFDialog<bool>(
                            context: context,
                            builder: (context, style, animation) =>
                                StackForceStopDialog(animation: animation),
                          );
                          if (confirmed == true && context.mounted) {
                            await onChoice(StackChoice.forceStop);
                          }
                        },
                  prefix: const Icon(FLucideIcons.power),
                  child: const Text('强制停止本机助手并继续'),
                ),
                FButton(
                  key: const Key('stack-choice-continue'),
                  variant: FButtonVariant.outline,
                  mainAxisSize: MainAxisSize.min,
                  onPress: choosing
                      ? null
                      : () async {
                          final confirmed = await showFDialog<bool>(
                            context: context,
                            builder: (context, style, animation) => FDialog(
                              animation: animation,
                              builder: (context, style) => Padding(
                                padding: const EdgeInsets.all(24),
                                child: Column(
                                  mainAxisSize: MainAxisSize.min,
                                  crossAxisAlignment:
                                      CrossAxisAlignment.stretch,
                                  children: <Widget>[
                                    Text('不停止网关？', style: style.titleTextStyle),
                                    const SizedBox(height: 8),
                                    Text(
                                      '本机助手仍会保持运行，网关不会被停止。'
                                      '本次全部停止将以 stop-timed-out 结束，'
                                      '之后需要单独的 Force Stop 才能清理本机助手。',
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
                                          child: const Text('返回'),
                                        ),
                                        const SizedBox(width: 8),
                                        FButton(
                                          key: const Key(
                                            'confirm-stack-continue',
                                          ),
                                          mainAxisSize: MainAxisSize.min,
                                          onPress: () =>
                                              Navigator.of(context).pop(true),
                                          child: const Text('继续且不停止网关'),
                                        ),
                                      ],
                                    ),
                                  ],
                                ),
                              ),
                            ),
                          );
                          if (confirmed == true && context.mounted) {
                            await onChoice(StackChoice.continueWithoutGateway);
                          }
                        },
                  prefix: const Icon(FLucideIcons.gitBranch),
                  child: const Text('不停止网关'),
                ),
              ],
            ),
          ],
        ),
      ),
    );
  }
}

IconData _stackStepIcon(StackStepStatus status) => switch (status) {
  StackStepStatus.pending => FLucideIcons.clock,
  StackStepStatus.running => FLucideIcons.refreshCw,
  StackStepStatus.succeeded => FLucideIcons.circleCheck,
  StackStepStatus.failed => FLucideIcons.circleAlert,
  StackStepStatus.skipped => FLucideIcons.skipForward,
  StackStepStatus.stopTimedOut => FLucideIcons.timerOff,
  StackStepStatus.cancelled => FLucideIcons.circleX,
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
