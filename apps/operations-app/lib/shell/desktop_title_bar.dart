import 'dart:async';

import 'package:flutter_svg/flutter_svg.dart';
import 'package:forui/forui.dart';
import 'package:material_ui/material_ui.dart';

import 'window_controller.dart';

final class DesktopTitleBar extends StatelessWidget {
  const DesktopTitleBar({
    super.key,
    this.controller = const MethodChannelAppWindowController(),
    this.closing = false,
  });

  static const double height = 42;

  final AppWindowController controller;
  final bool closing;

  @override
  Widget build(BuildContext context) {
    final theme = FTheme.of(context);
    final colors = theme.colors;
    return DecoratedBox(
      key: const Key('custom-title-bar'),
      decoration: BoxDecoration(
        color: colors.secondary,
        border: Border(bottom: BorderSide(color: colors.border)),
      ),
      child: SizedBox(
        height: height,
        child: Row(
          children: <Widget>[
            Expanded(
              child: GestureDetector(
                key: const Key('title-bar-drag-region'),
                behavior: HitTestBehavior.opaque,
                onPanStart: (_) => unawaited(controller.beginDrag()),
                onDoubleTap: () => unawaited(controller.toggleMaximize()),
                child: Padding(
                  padding: const EdgeInsets.only(left: 14, right: 12),
                  child: Row(
                    children: <Widget>[
                      SvgPicture.asset(
                        'assets/icons/chatgpt.svg',
                        key: const Key('title-bar-brand-icon'),
                        width: 19,
                        height: 19,
                        colorFilter: ColorFilter.mode(
                          colors.primary,
                          BlendMode.srcIn,
                        ),
                      ),
                      const SizedBox(width: 9),
                      Text(
                        'GPT 远程控制',
                        key: const Key('title-bar-title'),
                        style: theme.typography.body.sm.copyWith(
                          color: colors.foreground,
                          fontWeight: FontWeight.w700,
                          letterSpacing: 0.1,
                        ),
                      ),
                    ],
                  ),
                ),
              ),
            ),
            Padding(
              padding: const EdgeInsets.only(right: 6),
              child: Row(
                mainAxisSize: MainAxisSize.min,
                children: <Widget>[
                  _TitleBarButton(
                    key: const Key('title-bar-minimize'),
                    tooltip: '最小化',
                    icon: FLucideIcons.minus,
                    onPressed: () => unawaited(controller.minimize()),
                  ),
                  const SizedBox(width: 2),
                  _TitleBarButton(
                    key: const Key('title-bar-maximize'),
                    tooltip: '最大化或还原',
                    icon: FLucideIcons.square,
                    onPressed: () => unawaited(controller.toggleMaximize()),
                  ),
                  const SizedBox(width: 2),
                  _TitleBarButton(
                    key: const Key('title-bar-close'),
                    tooltip: '关闭',
                    icon: FLucideIcons.x,
                    onPressed: () {
                      if (!closing) {
                        unawaited(controller.close());
                      }
                    },
                  ),
                ],
              ),
            ),
          ],
        ),
      ),
    );
  }
}

final class _TitleBarButton extends StatelessWidget {
  const _TitleBarButton({
    super.key,
    required this.tooltip,
    required this.icon,
    required this.onPressed,
  });

  final String tooltip;
  final IconData icon;
  final VoidCallback onPressed;

  @override
  Widget build(BuildContext context) {
    final colors = FTheme.of(context).colors;
    return FButton.icon(
      variant: FButtonVariant.ghost,
      size: FButtonSizeVariant.sm,
      semanticsLabel: tooltip,
      semanticsTooltip: tooltip,
      onPress: onPressed,
      child: Icon(icon, size: 15, color: colors.mutedForeground),
    );
  }
}
