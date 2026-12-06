import 'package:forui/forui.dart';
import 'package:material_ui/material_ui.dart';

enum WorkspacePage { services, logsAndAudit, settings }

enum LogsTab { events, audit, logs }

enum SettingsTab { serviceConfiguration, globalSettings, networkReadiness }

final class WorkspaceNavigation extends StatelessWidget {
  const WorkspaceNavigation({
    super.key,
    required this.current,
    required this.onSelected,
  });

  final WorkspacePage current;
  final ValueChanged<WorkspacePage> onSelected;

  @override
  Widget build(BuildContext context) {
    final theme = FTheme.of(context);
    return FSidebar(
      style: .delta(
        constraints: const BoxConstraints.tightFor(width: 192),
        headerPadding: .value(const EdgeInsets.fromLTRB(12, 14, 12, 6)),
        contentPadding: .value(
          const EdgeInsets.symmetric(horizontal: 12, vertical: 8),
        ),
      ),
      header: Center(
        child: Padding(
          padding: const EdgeInsets.symmetric(vertical: 6),
          child: Text(
            '运行控制',
            textAlign: TextAlign.center,
            style: theme.typography.body.md.copyWith(
              color: theme.colors.foreground,
              fontWeight: FontWeight.w700,
            ),
          ),
        ),
      ),
      children: <Widget>[
        FSidebarItem(
          key: const Key('workspace-nav-services'),
          icon: const Icon(FLucideIcons.server),
          label: const Text('服务'),
          selected: current == WorkspacePage.services,
          onPress: () => onSelected(WorkspacePage.services),
        ),
        FSidebarItem(
          key: const Key('workspace-nav-logs'),
          icon: const Icon(FLucideIcons.scrollText),
          label: const Text('日志与审计'),
          selected: current == WorkspacePage.logsAndAudit,
          onPress: () => onSelected(WorkspacePage.logsAndAudit),
        ),
        FSidebarItem(
          key: const Key('workspace-nav-settings'),
          icon: const Icon(FLucideIcons.slidersHorizontal),
          label: const Text('设置'),
          selected: current == WorkspacePage.settings,
          onPress: () => onSelected(WorkspacePage.settings),
        ),
      ],
    );
  }
}
