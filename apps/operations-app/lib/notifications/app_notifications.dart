import 'package:forui/forui.dart';
import 'package:material_ui/material_ui.dart';

import '../theme/app_theme.dart';

enum AppNotificationTone { success, error, warning, info }

final class AppNotificationAction {
  const AppNotificationAction({required this.label, required this.onPressed});

  final String label;
  final VoidCallback onPressed;
}

final class AppNotificationMessage {
  const AppNotificationMessage({
    required this.id,
    required this.message,
    required this.tone,
    this.action,
    this.onDismiss,
  });

  final int id;
  final String message;
  final AppNotificationTone tone;
  final AppNotificationAction? action;
  final VoidCallback? onDismiss;
}

final class AppNotificationCenter extends ChangeNotifier {
  final List<AppNotificationMessage> _messages = <AppNotificationMessage>[];
  int _nextId = 0;

  List<AppNotificationMessage> get messages =>
      List<AppNotificationMessage>.unmodifiable(_messages);

  void show({
    required String message,
    required AppNotificationTone tone,
    AppNotificationAction? action,
    VoidCallback? onDismiss,
  }) {
    if (message.trim().isEmpty) return;
    final duplicate = _messages.any(
      (candidate) => candidate.message == message && candidate.tone == tone,
    );
    if (duplicate) return;
    final id = _nextId++;
    final wrappedAction = action == null
        ? null
        : AppNotificationAction(
            label: action.label,
            onPressed: () {
              dismiss(id);
              action.onPressed();
            },
          );
    _messages.add(
      AppNotificationMessage(
        id: id,
        message: message,
        tone: tone,
        action: wrappedAction,
        onDismiss: onDismiss,
      ),
    );
    if (_messages.length > 4) {
      _messages.removeRange(0, _messages.length - 4);
    }
    notifyListeners();
  }

  void dismiss(int id) {
    final index = _messages.indexWhere((message) => message.id == id);
    if (index == -1) return;
    final removed = _messages.removeAt(index);
    removed.onDismiss?.call();
    notifyListeners();
  }
}

final class AppNotificationScope extends InheritedWidget {
  const AppNotificationScope({
    super.key,
    required this.center,
    required super.child,
  });

  final AppNotificationCenter center;

  static AppNotificationCenter? maybeOf(BuildContext context) => context
      .dependOnInheritedWidgetOfExactType<AppNotificationScope>()
      ?.center;

  @override
  bool updateShouldNotify(AppNotificationScope oldWidget) =>
      center != oldWidget.center;
}

final class AppNotificationHost extends StatefulWidget {
  const AppNotificationHost({
    super.key,
    this.center,
    required this.child,
    this.persistentNotices = const <Widget>[],
  });

  final AppNotificationCenter? center;
  final Widget child;
  final List<Widget> persistentNotices;

  @override
  State<AppNotificationHost> createState() => _AppNotificationHostState();
}

final class _AppNotificationHostState extends State<AppNotificationHost> {
  late final AppNotificationCenter _center;
  late final bool _ownsCenter;

  @override
  void initState() {
    super.initState();
    _ownsCenter = widget.center == null;
    _center = widget.center ?? AppNotificationCenter();
  }

  @override
  void dispose() {
    if (_ownsCenter) _center.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    return AppNotificationScope(
      center: _center,
      child: Stack(
        fit: StackFit.expand,
        children: <Widget>[
          widget.child,
          Positioned(
            right: 18,
            bottom: 18,
            child: SizedBox(
              key: const Key('bottom-right-notification-area'),
              width: 400,
              child: ConstrainedBox(
                constraints: const BoxConstraints(maxHeight: 660),
                child: SingleChildScrollView(
                  child: Column(
                    mainAxisSize: MainAxisSize.min,
                    crossAxisAlignment: CrossAxisAlignment.end,
                    children: <Widget>[
                      for (final notice in widget.persistentNotices)
                        Padding(
                          padding: const EdgeInsets.only(bottom: 8),
                          child: notice,
                        ),
                      AppNotificationStack(center: _center),
                    ],
                  ),
                ),
              ),
            ),
          ),
        ],
      ),
    );
  }
}

final class AppNotificationStack extends StatelessWidget {
  const AppNotificationStack({super.key, required this.center});

  final AppNotificationCenter center;

  @override
  Widget build(BuildContext context) {
    return ListenableBuilder(
      listenable: center,
      builder: (context, _) {
        final messages = center.messages;
        if (messages.isEmpty) return const SizedBox.shrink();
        final visible = messages.length <= 4
            ? messages
            : messages.sublist(messages.length - 4);
        return Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.end,
          children: <Widget>[
            for (var index = 0; index < visible.length; index++) ...<Widget>[
              if (index > 0) const SizedBox(height: 8),
              _AppNotificationToast(
                message: visible[index],
                onDismiss: () => center.dismiss(visible[index].id),
              ),
            ],
          ],
        );
      },
    );
  }
}

final class _AppNotificationToast extends StatelessWidget {
  const _AppNotificationToast({required this.message, required this.onDismiss});

  final AppNotificationMessage message;
  final VoidCallback onDismiss;

  @override
  Widget build(BuildContext context) {
    final theme = FTheme.of(context);
    final statusColors = theme.statusColors;
    final accent = switch (message.tone) {
      AppNotificationTone.success => statusColors.running,
      AppNotificationTone.error => statusColors.stopped,
      AppNotificationTone.warning => statusColors.degraded,
      AppNotificationTone.info => statusColors.info,
    };
    final icon = switch (message.tone) {
      AppNotificationTone.success => FLucideIcons.circleCheck,
      AppNotificationTone.error => FLucideIcons.circleAlert,
      AppNotificationTone.warning => FLucideIcons.triangleAlert,
      AppNotificationTone.info => FLucideIcons.info,
    };
    return Semantics(
      container: true,
      liveRegion: true,
      label: '通知',
      child: FCard(
        key: const Key('app-notification-toast'),
        style: .delta(
          decoration: .value(
            BoxDecoration(
              color: theme.colors.card,
              borderRadius: theme.style.borderRadius.md,
              border: Border.all(color: accent.withValues(alpha: 0.7)),
              boxShadow: <BoxShadow>[
                BoxShadow(
                  color: theme.colors.foreground.withValues(alpha: 0.12),
                  blurRadius: 12,
                  offset: const Offset(0, 4),
                ),
              ],
            ),
          ),
        ),
        child: ConstrainedBox(
          constraints: const BoxConstraints(
            minWidth: 280,
            maxWidth: 380,
            minHeight: 52,
          ),
          child: Padding(
            padding: const EdgeInsets.fromLTRB(14, 6, 6, 6),
            child: Row(
              key: const Key('app-notification-content'),
              crossAxisAlignment: CrossAxisAlignment.center,
              children: <Widget>[
                Icon(icon, size: 20, color: accent),
                const SizedBox(width: 9),
                Expanded(
                  child: Text(
                    message.message,
                    maxLines: 4,
                    overflow: TextOverflow.ellipsis,
                    style: theme.typography.body.sm.copyWith(
                      color: theme.colors.foreground,
                    ),
                  ),
                ),
                if (message.action case final action?) ...<Widget>[
                  FButton(
                    key: const Key('app-notification-action'),
                    variant: FButtonVariant.ghost,
                    size: FButtonSizeVariant.sm,
                    mainAxisSize: MainAxisSize.min,
                    onPress: action.onPressed,
                    child: Text(action.label),
                  ),
                ],
                FButton.icon(
                  key: const Key('dismiss-app-notification'),
                  variant: FButtonVariant.ghost,
                  size: FButtonSizeVariant.sm,
                  semanticsLabel: '关闭通知',
                  semanticsTooltip: '关闭通知',
                  onPress: onDismiss,
                  child: Icon(
                    FLucideIcons.x,
                    size: 16,
                    color: theme.colors.mutedForeground,
                  ),
                ),
              ],
            ),
          ),
        ),
      ),
    );
  }
}
