import 'dart:io';

import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:forui/forui.dart';
import 'package:gpt_remote_operations/features/services/service_configuration_panel.dart';
import 'package:gpt_remote_operations/theme/app_theme.dart';
import 'package:material_ui/material_ui.dart';
import 'package:operations_protocol/operations_protocol.dart';

import '../support/service_fixtures.dart';

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();

  setUpAll(() async {
    final fontLoader = FontLoader('NotoSansSC')
      ..addFont(rootBundle.load('assets/fonts/NotoSansSC-Regular.ttf'));
    await fontLoader.load();

    final flutterRoot =
        Platform.environment['FLUTTER_ROOT'] ?? r'D:\tools\flutter';
    final iconBytes = await File(
      '$flutterRoot/bin/cache/artifacts/material_fonts/materialicons-regular.otf',
    ).readAsBytes();
    final iconLoader = FontLoader('MaterialIcons')
      ..addFont(Future.value(ByteData.sublistView(iconBytes)));
    await iconLoader.load();
  });

  testWidgets('Network Readiness failure and remediation golden', (
    tester,
  ) async {
    tester.view.physicalSize = const Size(1280, 1000);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.resetPhysicalSize);
    addTearDown(tester.view.resetDevicePixelRatio);

    final state = testNetworkReadinessState(
      stale: true,
      result: testNetworkReadinessReport(
        overall: NetworkReadinessOverall.fail,
        checks: <NetworkReadinessCheck>[
          testNetworkReadinessCheck(
            id: 'target_scope',
            summary:
                '192.168.1.20 is an explicit RFC1918 private IPv4 address.',
          ),
          testNetworkReadinessCheck(
            id: 'privilege',
            status: NetworkReadinessCheckStatus.insufficientPrivileges,
            failureCategory:
                NetworkReadinessFailureCategory.insufficientPrivileges,
            summary: 'Firewall and effective-policy evidence cannot be fully trusted without administrator inspection.',
            nextActions: <NetworkReadinessAction>[
              testNetworkReadinessAction(
                actionId: 'inspect-firewall-elevated',
                text: 'Open a separate elevated PowerShell and rerun the read-only Network Readiness check.',
              ),
            ],
          ),
          testNetworkReadinessCheck(
            id: 'firewall_rule',
            status: NetworkReadinessCheckStatus.fail,
            failureCategory:
                NetworkReadinessFailureCategory.firewallMisconfigured,
            summary: 'The managed Private-profile firewall rule does not match the required shape.',
            nextActions: <NetworkReadinessAction>[
              testNetworkReadinessAction(
                actionId: 'open-firewall-remediation',
                text: 'Review the rule mismatch and apply the packaged Private-profile firewall remediation only from elevated PowerShell.',
                command: r'pnpm firewall:lan',
              ),
            ],
          ),
        ],
      ),
    );

    await tester.pumpWidget(
      MaterialApp(
        locale: const Locale('zh', 'CN'),
        supportedLocales: const <Locale>[Locale('zh', 'CN'), Locale('en')],
        localizationsDelegates: const <LocalizationsDelegate<dynamic>>[
          FLocalizations.delegate,
          ...GlobalMaterialLocalizations.delegates,
        ],
        theme: AppTheme.build(Brightness.light),
        builder: (context, widget) => FTheme(
          data: AppTheme.buildForui(Brightness.light),
          child: widget ?? const SizedBox.shrink(),
        ),
        home: Scaffold(
          body: SingleChildScrollView(
            child: Padding(
              padding: const EdgeInsets.all(32),
              child: NetworkReadinessPanel(
                state: state,
                checking: false,
                lanAddress: '192.168.1.20',
                onCheck: () async {},
              ),
            ),
          ),
        ),
      ),
    );
    await tester.pumpAndSettle();

    await expectLater(
      find.byType(NetworkReadinessPanel),
      matchesGoldenFile('goldens/network-readiness-fail-light-1280x1000.png'),
    );
  });
}
