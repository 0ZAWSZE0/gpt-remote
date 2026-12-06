import 'package:flutter_test/flutter_test.dart';
import 'package:forui/forui.dart';
import 'package:gpt_remote_operations/features/services/service_access_panels.dart';
import 'package:gpt_remote_operations/notifications/app_notifications.dart';
import 'package:gpt_remote_operations/theme/app_theme.dart';
import 'package:material_ui/material_ui.dart';

void main() {
  testWidgets('shows local and LAN addresses and opens the configured port', (
    tester,
  ) async {
    int? openedPort;
    await tester.pumpWidget(
      _card(
        enabled: true,
        lanAddress: '192.168.1.20',
        onOpen: (port) async {
          openedPort = port;
        },
      ),
    );

    expect(find.byKey(const Key('web-ui-entry-card')), findsOneWidget);
    expect(find.text('网页入口'), findsOneWidget);
    expect(find.text('可访问'), findsOneWidget);
    expect(
      tester
          .widget<SelectableText>(find.byKey(const Key('web-ui-local-address')))
          .data,
      'http://127.0.0.1:9123/',
    );
    expect(
      tester
          .widget<SelectableText>(find.byKey(const Key('web-ui-lan-address')))
          .data,
      'http://192.168.1.20:9123/',
    );

    await tester.tap(find.byKey(const Key('open-web-ui')));
    await tester.pumpAndSettle();

    expect(openedPort, 9123);
  });

  testWidgets('waits for a healthy Gateway before enabling the button', (
    tester,
  ) async {
    await tester.pumpWidget(_card(enabled: false));

    expect(find.text('等待网关'), findsOneWidget);
    expect(find.text('网关启动并正常后即可打开网页。'), findsOneWidget);
    expect(
      tester.widget<FButton>(find.byKey(const Key('open-web-ui'))).onPress,
      isNull,
    );
  });

  testWidgets('keeps the address visible when launching fails', (tester) async {
    await tester.pumpWidget(
      _card(
        enabled: true,
        onOpen: (_) async {
          throw StateError('browser unavailable');
        },
      ),
    );

    await tester.tap(find.byKey(const Key('open-web-ui')));
    await tester.pumpAndSettle();

    expect(find.byKey(const Key('app-notification-toast')), findsOneWidget);
    expect(find.text('无法自动打开浏览器，请复制上方地址到浏览器打开。'), findsOneWidget);
    expect(find.byKey(const Key('web-ui-local-address')), findsOneWidget);
  });

  testWidgets('opens LAN QR code dialog from button to the left of open', (
    tester,
  ) async {
    await tester.pumpWidget(_card(enabled: true, lanAddress: '192.168.1.20'));

    final qrRect = tester.getRect(find.byKey(const Key('show-web-ui-qr')));
    final openRect = tester.getRect(find.byKey(const Key('open-web-ui')));
    expect(qrRect.right, lessThan(openRect.left));

    await tester.tap(find.byKey(const Key('show-web-ui-qr')));
    await tester.pumpAndSettle();

    expect(find.byKey(const Key('web-ui-qr-dialog')), findsOneWidget);
    expect(find.byKey(const Key('web-ui-qr-image')), findsOneWidget);
    expect(
      tester
          .widget<SelectableText>(find.byKey(const Key('web-ui-qr-url')))
          .data,
      'http://192.168.1.20:9123/',
    );

    await tester.tap(find.byKey(const Key('close-web-ui-qr-dialog')));
    await tester.pumpAndSettle();
    expect(find.byKey(const Key('web-ui-qr-dialog')), findsNothing);
  });

  testWidgets('resolves local LAN IPs when lanAddress is omitted', (
    tester,
  ) async {
    await tester.pumpWidget(
      _card(
        enabled: true,
        lanAddressesResolver: () async => <String>['192.168.50.8', '10.0.0.5'],
      ),
    );

    await tester.tap(find.byKey(const Key('show-web-ui-qr')));
    await tester.pumpAndSettle();

    expect(
      tester
          .widget<SelectableText>(find.byKey(const Key('web-ui-qr-url')))
          .data,
      'http://192.168.50.8:9123/',
    );

    await tester.tap(find.text('10.0.0.5'));
    await tester.pumpAndSettle();
    expect(
      tester
          .widget<SelectableText>(find.byKey(const Key('web-ui-qr-url')))
          .data,
      'http://10.0.0.5:9123/',
    );
  });
}

Widget _card({
  required bool enabled,
  String? lanAddress,
  Future<void> Function(int port)? onOpen,
  LanAddressesResolver? lanAddressesResolver,
}) {
  return MaterialApp(
    theme: AppTheme.build(Brightness.light),
    localizationsDelegates: const <LocalizationsDelegate<dynamic>>[
      FLocalizations.delegate,
    ],
    builder: (context, child) => FTheme(
      data: AppTheme.buildForui(Brightness.light),
      child: child ?? const SizedBox.shrink(),
    ),
    home: AppNotificationHost(
      child: Scaffold(
        body: Padding(
          padding: const EdgeInsets.all(16),
          child: WebUiEntryCard(
            port: 9123,
            lanAddress: lanAddress,
            enabled: enabled,
            onOpen: onOpen ?? (_) async {},
            lanAddressesResolver:
                lanAddressesResolver ?? () async => const <String>[],
          ),
        ),
      ),
    ),
  );
}
