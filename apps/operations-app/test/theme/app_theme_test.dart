import 'package:flutter_test/flutter_test.dart';
import 'package:forui/forui.dart';
import 'package:gpt_remote_operations/theme/app_theme.dart';
import 'package:material_ui/material_ui.dart';

void main() {
  for (final brightness in Brightness.values) {
    test(
      '${brightness.name} Forui theme uses Neutral desktop preset with NotoSansSC',
      () {
        final fTheme = AppTheme.buildForui(brightness);
        final expectedBase = brightness == Brightness.dark
            ? FTheme.neutral.dark.desktop
            : FTheme.neutral.light.desktop;

        expect(fTheme.colors.brightness, brightness);
        expect(fTheme.colors.background, expectedBase.colors.background);
        expect(fTheme.colors.foreground, expectedBase.colors.foreground);
        expect(fTheme.typography.display.fontFamily, 'NotoSansSC');
        expect(fTheme.typography.body.fontFamily, 'NotoSansSC');
      },
    );

    test(
      '${brightness.name} Forui theme provides centralized semantic status colors',
      () {
        final fTheme = AppTheme.buildForui(brightness);
        final status = fTheme.statusColors;

        expect(status, isA<AppStatusColors>());
        expect(status.stopped, fTheme.colors.destructive);
        expect(
          <Color>{
            status.running,
            status.degraded,
            status.stopped,
            status.unknown,
            status.info,
          }.length,
          5,
        );
      },
    );

    test(
      '${brightness.name} Material theme approximates Forui theme with NotoSansSC',
      () {
        final fTheme = AppTheme.buildForui(brightness);
        final theme = AppTheme.build(brightness);

        expect(theme.brightness, brightness);
        expect(theme.colorScheme.surface, fTheme.colors.background);
        expect(theme.colorScheme.onSurface, fTheme.colors.foreground);
        expect(theme.textTheme.bodyMedium?.fontFamily, 'NotoSansSC');
      },
    );
  }
}
