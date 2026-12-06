import 'package:flutter_test/flutter_test.dart';
import 'package:forui/forui.dart';
import 'package:gpt_remote_operations/notifications/app_notifications.dart';
import 'package:gpt_remote_operations/theme/app_theme.dart';
import 'package:material_ui/material_ui.dart';

void main() {
  testWidgets('renders closable notifications in the bottom-right corner', (
    tester,
  ) async {
    final center = AppNotificationCenter();
    addTearDown(center.dispose);
    await tester.pumpWidget(
      MaterialApp(
        theme: AppTheme.build(Brightness.light),
        builder: (context, child) => FTheme(
          data: AppTheme.buildForui(Brightness.light),
          child: child ?? const SizedBox.shrink(),
        ),
        home: Scaffold(
          body: Stack(
            children: <Widget>[
              const SizedBox.expand(),
              Positioned(
                right: 18,
                bottom: 18,
                child: AppNotificationStack(center: center),
              ),
            ],
          ),
        ),
      ),
    );

    center.show(message: '操作成功', tone: AppNotificationTone.success);
    await tester.pumpAndSettle();

    final toast = find.byKey(const Key('app-notification-toast'));
    expect(toast, findsOneWidget);
    final rect = tester.getRect(toast);
    expect(rect.right, closeTo(782, 0.1));
    expect(rect.bottom, closeTo(582, 0.1));
    final contentRow = tester.widget<Row>(
      find.byKey(const Key('app-notification-content')),
    );
    expect(contentRow.crossAxisAlignment, CrossAxisAlignment.center);
    final iconCenter = tester.getCenter(find.byIcon(FLucideIcons.circleCheck));
    final textCenter = tester.getCenter(find.text('操作成功'));
    expect((iconCenter.dy - textCenter.dy).abs(), lessThan(0.1));

    await tester.tap(find.byKey(const Key('dismiss-app-notification')));
    await tester.pumpAndSettle();
    expect(toast, findsNothing);
  });

  testWidgets('action dismisses the notification before running its callback', (
    tester,
  ) async {
    final center = AppNotificationCenter();
    addTearDown(center.dispose);
    var invoked = false;
    await tester.pumpWidget(
      MaterialApp(
        theme: AppTheme.build(Brightness.light),
        builder: (context, child) => FTheme(
          data: AppTheme.buildForui(Brightness.light),
          child: child ?? const SizedBox.shrink(),
        ),
        home: Scaffold(body: AppNotificationStack(center: center)),
      ),
    );

    center.show(
      message: '操作未提交',
      tone: AppNotificationTone.error,
      action: AppNotificationAction(
        label: '重试',
        onPressed: () => invoked = true,
      ),
    );
    await tester.pumpAndSettle();

    await tester.tap(find.byKey(const Key('app-notification-action')));
    await tester.pumpAndSettle();

    expect(invoked, isTrue);
    expect(find.byKey(const Key('app-notification-toast')), findsNothing);
  });
}
