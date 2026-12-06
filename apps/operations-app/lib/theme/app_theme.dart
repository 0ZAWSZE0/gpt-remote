import 'package:forui/forui.dart';
import 'package:material_ui/material_ui.dart';

@immutable
final class AppStatusColors extends ThemeExtension<AppStatusColors> {
  const AppStatusColors({
    required this.running,
    required this.degraded,
    required this.stopped,
    required this.unknown,
    required this.info,
  });

  factory AppStatusColors.fromColors(FColors colors, Brightness brightness) {
    final isDark = brightness == Brightness.dark;
    return AppStatusColors(
      running: isDark ? const Color(0xFF4ADE80) : const Color(0xFF16A34A),
      degraded: isDark ? const Color(0xFFFBBF24) : const Color(0xFFD97706),
      stopped: colors.destructive,
      unknown: colors.mutedForeground,
      info: isDark ? const Color(0xFF60A5FA) : const Color(0xFF2563EB),
    );
  }

  final Color running;
  final Color degraded;
  final Color stopped;
  final Color unknown;
  final Color info;

  @override
  AppStatusColors copyWith({
    Color? running,
    Color? degraded,
    Color? stopped,
    Color? unknown,
    Color? info,
  }) => AppStatusColors(
    running: running ?? this.running,
    degraded: degraded ?? this.degraded,
    stopped: stopped ?? this.stopped,
    unknown: unknown ?? this.unknown,
    info: info ?? this.info,
  );

  @override
  AppStatusColors lerp(covariant AppStatusColors? other, double t) {
    if (other == null) {
      return this;
    }
    return AppStatusColors(
      running: Color.lerp(running, other.running, t)!,
      degraded: Color.lerp(degraded, other.degraded, t)!,
      stopped: Color.lerp(stopped, other.stopped, t)!,
      unknown: Color.lerp(unknown, other.unknown, t)!,
      info: Color.lerp(info, other.info, t)!,
    );
  }
}

extension AppThemeStatusColors on FThemeData {
  AppStatusColors get statusColors => extension<AppStatusColors>();
}

abstract final class AppTheme {
  static const String fontFamily = 'NotoSansSC';

  static FThemeData buildForui(Brightness brightness) {
    final base = brightness == Brightness.dark
        ? FTheme.neutral.dark.desktop
        : FTheme.neutral.light.desktop;
    final typeface = FTypeface.inherit(
      colors: base.colors,
      touch: false,
      fontFamily: fontFamily,
    );
    return FThemeData(
      touch: false,
      debugLabel: base.debugLabel,
      colors: base.colors,
      typography: FTypography(display: typeface, body: typeface),
      extensions: <ThemeExtension<dynamic>>[
        AppStatusColors.fromColors(base.colors, brightness),
      ],
    );
  }

  static ThemeData build(Brightness brightness) =>
      buildForui(brightness).toApproximateMaterialTheme();
}
