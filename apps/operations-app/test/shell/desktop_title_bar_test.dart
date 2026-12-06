import 'package:flutter_svg/flutter_svg.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:forui/forui.dart';
import 'package:gpt_remote_operations/shell/desktop_title_bar.dart';
import 'package:gpt_remote_operations/shell/window_controller.dart';
import 'package:gpt_remote_operations/theme/app_theme.dart';
import 'package:material_ui/material_ui.dart';

void main() {
  testWidgets('custom title bar exposes window controls and a single title', (
    tester,
  ) async {
    final controller = _RecordingWindowController();
    await tester.pumpWidget(_titleBar(controller));

    expect(find.byKey(const Key('custom-title-bar')), findsOneWidget);
    expect(find.text('GPT 远程控制'), findsOneWidget);
    expect(
      tester.widget(find.byKey(const Key('title-bar-brand-icon'))),
      isA<SvgPicture>(),
    );

    await tester.tap(find.byKey(const Key('title-bar-minimize')));
    await tester.tap(find.byKey(const Key('title-bar-maximize')));
    await tester.tap(find.byKey(const Key('title-bar-close')));
    await tester.pumpAndSettle();

    expect(controller.calls, <String>['minimize', 'toggleMaximize', 'close']);
  });

  testWidgets('title bar elements share the vertical center line', (
    tester,
  ) async {
    await tester.pumpWidget(_titleBar(_RecordingWindowController()));
    final centerY = tester
        .getRect(find.byKey(const Key('custom-title-bar')))
        .center
        .dy;
    for (final key in <String>[
      'title-bar-brand-icon',
      'title-bar-title',
      'title-bar-minimize',
      'title-bar-maximize',
      'title-bar-close',
    ]) {
      expect(
        tester.getRect(find.byKey(Key(key))).center.dy,
        closeTo(centerY, 0.5),
        reason: '$key should be vertically centered',
      );
    }
  });
  testWidgets('title bar drag and double click use native window actions', (
    tester,
  ) async {
    final controller = _RecordingWindowController();
    await tester.pumpWidget(_titleBar(controller));
    final dragRegion = find.byKey(const Key('title-bar-drag-region'));

    await tester.drag(dragRegion, const Offset(24, 0));
    await tester.pump();
    expect(controller.calls, <String>['beginDrag']);

    controller.calls.clear();
    await tester.tap(dragRegion);
    await tester.pump(const Duration(milliseconds: 80));
    await tester.tap(dragRegion);
    await tester.pump(const Duration(milliseconds: 350));
    expect(controller.calls, <String>['toggleMaximize']);
  });

  testWidgets('closing mode blocks duplicate close button taps', (
    tester,
  ) async {
    final controller = _RecordingWindowController();
    await tester.pumpWidget(
      MaterialApp(
        localizationsDelegates: const <LocalizationsDelegate<dynamic>>[
          FLocalizations.delegate,
          ...GlobalMaterialLocalizations.delegates,
        ],
        theme: AppTheme.build(Brightness.light),
        home: FTheme(
          data: AppTheme.buildForui(Brightness.light),
          child: Scaffold(
            body: DesktopTitleBar(controller: controller, closing: true),
          ),
        ),
      ),
    );

    await tester.tap(find.byKey(const Key('title-bar-close')));
    await tester.pumpAndSettle();
    expect(controller.calls, isEmpty);
  });
}

Widget _titleBar(_RecordingWindowController controller) {
  return MaterialApp(
    localizationsDelegates: const <LocalizationsDelegate<dynamic>>[
      FLocalizations.delegate,
      ...GlobalMaterialLocalizations.delegates,
    ],
    theme: AppTheme.build(Brightness.light),
    home: FTheme(
      data: AppTheme.buildForui(Brightness.light),
      child: Scaffold(body: DesktopTitleBar(controller: controller)),
    ),
  );
}

final class _RecordingWindowController implements AppWindowController {
  final List<String> calls = <String>[];

  @override
  Future<void> beginDrag() async => calls.add('beginDrag');

  @override
  Future<void> close() async => calls.add('close');

  @override
  Future<void> minimize() async => calls.add('minimize');

  @override
  Future<void> openWebUi({required int port}) async =>
      calls.add('openWebUi:$port');

  @override
  Future<void> toggleMaximize() async => calls.add('toggleMaximize');

  @override
  void setCloseRequestHandler(WindowCloseRequestHandler? handler) {}
}
