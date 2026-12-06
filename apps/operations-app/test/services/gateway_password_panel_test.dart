import 'dart:math';

import 'package:flutter_test/flutter_test.dart';
import 'package:forui/forui.dart';
import 'package:gpt_remote_operations/features/services/service_configuration_panel.dart';
import 'package:gpt_remote_operations/theme/app_theme.dart';
import 'package:material_ui/material_ui.dart';
import 'package:operations_protocol/operations_protocol.dart';

void main() {
  test('generates a 24-character password with every character class', () {
    final password = generateStrongPassword(random: Random(7));
    expect(password.length, 24);
    expect(password, matches(RegExp(r'[A-Z]')));
    expect(password, matches(RegExp(r'[a-z]')));
    expect(password, matches(RegExp(r'[0-9]')));
    expect(password, matches(RegExp(r'[^A-Za-z0-9]')));
  });

  testWidgets('initial setup auto-generates a revealable password', (
    tester,
  ) async {
    String? savedNew;
    await tester.pumpWidget(
      _card(
        password: const GatewayPasswordStatus(
          configured: false,
          password: null,
        ),
        onSave: ({required newPassword}) async {
          savedNew = newPassword;
        },
      ),
    );

    expect(find.byKey(const Key('gateway-password-card')), findsOneWidget);
    expect(find.byKey(const Key('gateway-current-password')), findsNothing);
    expect(find.byKey(const Key('gateway-confirm-password')), findsNothing);
    expect(find.byKey(const Key('gateway-new-password')), findsOneWidget);
    expect(find.byKey(const Key('reset-gateway-password')), findsOneWidget);

    final passwordField = find.byKey(const Key('gateway-new-password'));
    final editable = _passwordEditor(tester, passwordField);
    final generated = editable.controller.text;
    expect(generated.length, 24);
    expect(editable.obscureText, isTrue);

    await tester.tap(
      find.byKey(const Key('toggle-gateway-password-visibility')),
    );
    await tester.pump();
    expect(_passwordEditor(tester, passwordField).obscureText, isFalse);

    final save = find.byKey(const Key('save-gateway-password'));
    await tester.ensureVisible(save);
    await tester.tap(save);
    await tester.pumpAndSettle();
    expect(savedNew, generated);
  });

  testWidgets('legacy configured password offers a generated replacement', (
    tester,
  ) async {
    await tester.pumpWidget(
      _card(
        password: const GatewayPasswordStatus(configured: true, password: null),
        onSave: ({required newPassword}) async {},
      ),
    );

    final passwordField = find.byKey(const Key('gateway-new-password'));
    final editable = _passwordEditor(tester, passwordField);
    expect(editable.controller.text.length, 24);
    expect(find.byKey(const Key('reset-gateway-password')), findsOneWidget);
  });

  testWidgets(
    'configured password change uses the same single password field',
    (tester) async {
      String? savedNew;
      await tester.pumpWidget(
        _card(
          password: const GatewayPasswordStatus(
            configured: true,
            password: 'current-password',
          ),
          onSave: ({required newPassword}) async {
            savedNew = newPassword;
          },
        ),
      );

      expect(find.byKey(const Key('gateway-current-password')), findsNothing);
      expect(find.byKey(const Key('gateway-confirm-password')), findsNothing);
      final passwordField = find.byKey(const Key('gateway-new-password'));
      expect(passwordField, findsOneWidget);
      expect(find.text('保存'), findsOneWidget);
      final editable = _passwordEditor(tester, passwordField);
      expect(editable.controller.text, 'current-password');
      expect(editable.obscureText, isTrue);

      await tester.enterText(passwordField, 'new-password');
      final save = find.byKey(const Key('save-gateway-password'));
      await tester.ensureVisible(save);
      await tester.tap(save);
      await tester.pumpAndSettle();
      expect(savedNew, 'new-password');
    },
  );

  testWidgets('reset password generates a new strong password', (tester) async {
    String? savedNew;
    await tester.pumpWidget(
      _card(
        password: const GatewayPasswordStatus(
          configured: true,
          password: 'current-password',
        ),
        onSave: ({required newPassword}) async {
          savedNew = newPassword;
        },
      ),
    );
    final passwordField = find.byKey(const Key('gateway-new-password'));
    final before = _passwordEditor(tester, passwordField).controller.text;

    await tester.tap(find.byKey(const Key('reset-gateway-password')));
    await tester.pump();
    final generated = _passwordEditor(tester, passwordField).controller.text;

    expect(generated, isNot(before));
    expect(generated.length, 24);
    expect(generated, matches(RegExp(r'[A-Z]')));
    expect(generated, matches(RegExp(r'[a-z]')));
    expect(generated, matches(RegExp(r'[0-9]')));
    expect(generated, matches(RegExp(r'[^A-Za-z0-9]')));
    expect(_passwordEditor(tester, passwordField).obscureText, isTrue);

    await tester.tap(find.byKey(const Key('save-gateway-password')));
    await tester.pumpAndSettle();
    expect(savedNew, generated);
  });

  testWidgets('password controls stay in one compact row', (tester) async {
    tester.view.physicalSize = const Size(1024, 720);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.resetPhysicalSize);
    addTearDown(tester.view.resetDevicePixelRatio);
    await tester.pumpWidget(
      _card(
        password: const GatewayPasswordStatus(
          configured: true,
          password: 'current-password',
        ),
        onSave: ({required newPassword}) async {},
      ),
    );

    final card = tester.getRect(find.byKey(const Key('gateway-password-card')));
    final centers = <double>[
      tester.getRect(find.byKey(const Key('gateway-new-password'))).center.dy,
      tester.getRect(find.byKey(const Key('reset-gateway-password'))).center.dy,
      tester.getRect(find.byKey(const Key('save-gateway-password'))).center.dy,
    ];
    expect(card.height, lessThan(90));
    for (final center in centers) {
      expect(center, closeTo(card.center.dy, 1));
    }
  });
}

EditableText _passwordEditor(WidgetTester tester, Finder field) {
  return tester.widget<EditableText>(
    find.descendant(of: field, matching: find.byType(EditableText)),
  );
}

Widget _card({
  required GatewayPasswordStatus password,
  required SaveGatewayPassword onSave,
}) {
  return MaterialApp(
    theme: AppTheme.build(Brightness.light),
    builder: (context, child) => FTheme(
      data: AppTheme.buildForui(Brightness.light),
      child: child ?? const SizedBox.shrink(),
    ),
    home: Scaffold(
      body: Padding(
        padding: const EdgeInsets.all(16),
        child: GatewayPasswordCard(
          state: password,
          saving: false,
          onSave: onSave,
        ),
      ),
    ),
  );
}
