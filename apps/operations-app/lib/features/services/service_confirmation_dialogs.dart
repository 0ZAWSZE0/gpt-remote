import 'package:forui/forui.dart';
import 'package:material_ui/material_ui.dart';
import 'package:operations_protocol/operations_protocol.dart';

import 'service_presentation.dart';

final class ActiveTurnCloseConfirmationDialog extends StatelessWidget {
  const ActiveTurnCloseConfirmationDialog({
    super.key,
    required this.activeTurnCount,
    this.animation,
  });

  final int activeTurnCount;
  final Animation<double>? animation;

  @override
  Widget build(BuildContext context) {
    final theme = FTheme.of(context);
    return FDialog(
      key: const Key('active-turn-close-dialog'),
      animation: animation,
      builder: (context, style) => Padding(
        padding: const EdgeInsets.all(24),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          mainAxisSize: MainAxisSize.min,
          children: <Widget>[
            Text('确认退出并中断当前 Turn？', style: style.titleTextStyle),
            const SizedBox(height: 8),
            Text(
              '当前有 $activeTurnCount 个 Turn 正在执行。关闭应用将停止所有托管服务并中断正在进行的 Turn。',
              style: style.bodyTextStyle.copyWith(
                color: theme.colors.mutedForeground,
              ),
            ),
            const SizedBox(height: 20),
            Row(
              mainAxisAlignment: MainAxisAlignment.end,
              children: <Widget>[
                FButton(
                  key: const Key('cancel-active-turn-close'),
                  variant: FButtonVariant.outline,
                  mainAxisSize: MainAxisSize.min,
                  onPress: () => Navigator.of(context).pop(false),
                  child: const Text('取消'),
                ),
                const SizedBox(width: 8),
                FButton(
                  key: const Key('confirm-active-turn-close'),
                  variant: FButtonVariant.destructive,
                  mainAxisSize: MainAxisSize.min,
                  onPress: () => Navigator.of(context).pop(true),
                  child: const Text('停止服务并退出'),
                ),
              ],
            ),
          ],
        ),
      ),
    );
  }
}

final class StackForceStopDialog extends StatefulWidget {
  const StackForceStopDialog({super.key, this.animation});

  final Animation<double>? animation;

  @override
  State<StackForceStopDialog> createState() => _StackForceStopDialogState();
}

final class _StackForceStopDialogState extends State<StackForceStopDialog> {
  final TextEditingController _controller = TextEditingController();
  static const String _phrase = 'force-stop:host-agent';

  @override
  void dispose() {
    _controller.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final theme = FTheme.of(context);
    return FDialog(
      animation: widget.animation,
      builder: (context, style) => Padding(
        padding: const EdgeInsets.all(24),
        child: SingleChildScrollView(
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            mainAxisSize: MainAxisSize.min,
            children: <Widget>[
              Text('强制停止本机助手？', style: style.titleTextStyle),
              const SizedBox(height: 8),
              Text(
                '本机助手的 Job Object 会终止其进程树，包括嵌套的 Codex 引擎。'
                '正在进行的 Turn 会中断。完成后全部停止才会继续停止网关。',
                style: style.bodyTextStyle.copyWith(
                  color: theme.colors.mutedForeground,
                ),
              ),
              const SizedBox(height: 12),
              Text(
                '输入 $_phrase 以确认：',
                style: theme.typography.body.sm.copyWith(
                  color: theme.colors.foreground,
                ),
              ),
              const SizedBox(height: 8),
              FTextField(
                key: const Key('stack-force-confirmation'),
                control: FTextFieldControl.managed(
                  controller: _controller,
                  onChange: (_) => setState(() {}),
                ),
                autocorrect: false,
                enableSuggestions: false,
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
                    key: const Key('confirm-stack-force-stop'),
                    variant: FButtonVariant.destructive,
                    mainAxisSize: MainAxisSize.min,
                    onPress: _controller.text == _phrase
                        ? () => Navigator.of(context).pop(true)
                        : null,
                    child: const Text('确认强制停止'),
                  ),
                ],
              ),
            ],
          ),
        ),
      ),
    );
  }
}

final class StackConfirmationDialog extends StatelessWidget {
  const StackConfirmationDialog({
    super.key,
    required this.snapshot,
    required this.action,
    this.animation,
  });

  final ServiceTreeSnapshot snapshot;
  final OperationAction action;
  final Animation<double>? animation;

  @override
  Widget build(BuildContext context) {
    final theme = FTheme.of(context);
    final stopping = action == OperationAction.stopAll;
    final activeOperations = snapshot.services
        .where((service) => service.currentOperationId != null)
        .map(
          (service) =>
              '${serviceName(service.serviceId)}（${service.currentOperationId}）',
        )
        .toList(growable: false);
    return FDialog(
      animation: animation,
      builder: (context, style) => Padding(
        padding: const EdgeInsets.all(24),
        child: SingleChildScrollView(
          child: Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: <Widget>[
              Text(
                stopping ? '全部停止服务栈？' : '全部启动服务栈？',
                style: style.titleTextStyle,
              ),
              const SizedBox(height: 8),
              Text(
                stopping
                    ? '停止顺序：本机助手 → Codex 引擎 → 网关。'
                          '只有网关会在这三步都完成后停止。'
                    : '启动顺序：网关 → 本机助手 → Codex 引擎。'
                          '网关未健康时不会启动本机助手。',
                key: const Key('stack-confirmation-order'),
                style: style.bodyTextStyle,
              ),
              const SizedBox(height: 10),
              Text(
                '受影响服务：网关、本机助手、Codex 引擎。'
                'Codex 引擎是本机助手的活动子节点。',
                key: const Key('stack-confirmation-descendants'),
                style: style.bodyTextStyle,
              ),
              if (stopping) ...<Widget>[
                const SizedBox(height: 10),
                Text(
                  '正在进行的 Codex 任务会中断。若本机助手在 15 秒内未停止，'
                  '操作会暂停并要求你选择强制停止或不停止网关。',
                  key: const Key('stack-confirmation-turn-risk'),
                  style: style.bodyTextStyle.copyWith(
                    color: theme.colors.destructive,
                    fontWeight: FontWeight.w600,
                  ),
                ),
              ],
              if (activeOperations.isNotEmpty) ...<Widget>[
                const SizedBox(height: 10),
                Text(
                  '当前活动操作：${activeOperations.join('、')}',
                  key: const Key('stack-confirmation-active-operations'),
                  style: style.bodyTextStyle,
                ),
              ],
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
                    key: Key(
                      stopping
                          ? 'confirm-stack-stop-all'
                          : 'confirm-stack-start-all',
                    ),
                    mainAxisSize: MainAxisSize.min,
                    onPress: () => Navigator.of(context).pop(true),
                    child: Text(stopping ? '确认全部停止' : '确认全部启动'),
                  ),
                ],
              ),
            ],
          ),
        ),
      ),
    );
  }
}

final class ForceStopDialog extends StatefulWidget {
  const ForceStopDialog({super.key, required this.service, this.animation});

  final ServiceObservation service;
  final Animation<double>? animation;

  @override
  State<ForceStopDialog> createState() => _ForceStopDialogState();
}

final class _ForceStopDialogState extends State<ForceStopDialog> {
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
    final theme = FTheme.of(context);
    final displayName = serviceName(widget.service.serviceId);
    final hostAgent = widget.service.serviceId == ServiceId.hostAgent;
    return FDialog(
      animation: widget.animation,
      builder: (context, style) => Padding(
        padding: const EdgeInsets.all(24),
        child: SingleChildScrollView(
          child: Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: <Widget>[
              Text('强制停止 $displayName？', style: style.titleTextStyle),
              const SizedBox(height: 8),
              Text(
                hostAgent
                    ? '强制停止不会等待优雅停止，会立即终止本机助手及其 Codex 引擎进程树。'
                          '网关连接将立即中断，正在进行的 Codex 任务会失败。'
                    : '强制停止不会等待优雅停止，会立即终止网关及其托管进程树。'
                          '本机助手的网关连接将立即中断，'
                          '正在进行的 Codex 任务也可能失败。',
                style: style.bodyTextStyle.copyWith(
                  color: theme.colors.destructive,
                ),
              ),
              const SizedBox(height: 16),
              Text(
                '请输入 $_phrase 以确认：',
                style: theme.typography.body.sm.copyWith(
                  color: theme.colors.foreground,
                ),
              ),
              const SizedBox(height: 8),
              FTextField(
                key: const Key('force-stop-confirmation'),
                control: FTextFieldControl.managed(
                  controller: _controller,
                  onChange: (_) => setState(() {}),
                ),
                autofocus: true,
                hint: _phrase,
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
                    key: const Key('confirm-force-stop'),
                    variant: FButtonVariant.destructive,
                    mainAxisSize: MainAxisSize.min,
                    onPress: _confirmed
                        ? () => Navigator.of(context).pop(true)
                        : null,
                    child: const Text('强制停止'),
                  ),
                ],
              ),
            ],
          ),
        ),
      ),
    );
  }
}
