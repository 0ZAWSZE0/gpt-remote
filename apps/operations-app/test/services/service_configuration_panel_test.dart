import 'package:flutter_test/flutter_test.dart';
import 'package:forui/forui.dart';
import 'package:gpt_remote_operations/features/services/service_configuration_panel.dart';
import 'package:gpt_remote_operations/theme/app_theme.dart';
import 'package:material_ui/material_ui.dart';
import 'package:operations_protocol/operations_protocol.dart';

import '../support/service_fixtures.dart';

Widget _wrapWithApp(Widget child) {
  return MaterialApp(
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
    home: Scaffold(body: SingleChildScrollView(child: child)),
  );
}

void main() {
  testWidgets(
    'shows pending, applied, Last Known Good, failed attempt, and rollback guidance',
    (tester) async {
      GatewayConfiguration? savedGateway;
      GlobalSettings? savedSettings;
      ServiceId? rolledBackService;
      final applied = testConfigurationRevision(
        revisionId: 1,
        gateway: testGatewayConfiguration(port: 8787),
      );
      final pending = testConfigurationRevision(
        revisionId: 2,
        gateway: testGatewayConfiguration(port: 9898),
      );
      final failedAttempt = ConfigurationAttempt(
        id: 'attempt-1',
        revisionId: 2,
        status: ConfigurationAttemptStatus.failed,
        failureCategory: FailureCategory.gatewayInvalidResponse,
        message: 'Health threshold was not reached.',
        startedAt: testStartedAt,
        finishedAt: testStartedAt,
      );

      await tester.pumpWidget(
        _wrapWithApp(
          ConfigurationWorkspace(
            gatewayConfiguration: testConfigurationState(
              pending: pending,
              active: pending,
              applied: applied,
              lastKnownGood: applied,
              restartRequired: false,
              rollbackAvailable: true,
              failedAttempt: failedAttempt,
            ),
            hostAgentConfiguration: testConfigurationState(
              serviceId: ServiceId.hostAgent,
            ),
            globalSettings: testGlobalSettingsState(),
            networkReadiness: testNetworkReadinessState(),
            checkingNetwork: false,
            saving: false,
            onSaveGateway: (configuration) async {
              savedGateway = configuration;
            },
            onSaveHostAgent: (_) async {},
            onSaveGlobalSettings: (settings) async {
              savedSettings = settings;
            },
            onRunNetworkReadiness: () async {},
            onRollback: (serviceId) async {
              rolledBackService = serviceId;
            },
          ),
        ),
      );

      expect(
        find.byKey(const Key('configuration-applied-gateway')),
        findsOneWidget,
      );
      expect(
        find.byKey(const Key('configuration-pending-gateway')),
        findsOneWidget,
      );
      expect(
        find.byKey(const Key('configuration-lkg-gateway')),
        findsOneWidget,
      );
      expect(find.textContaining('gateway_invalid_response'), findsOneWidget);

      await tester.enterText(find.byKey(const Key('gateway-port')), '9999');
      await tester.enterText(
        find.byKey(const Key('gateway-data-directory')),
        r'D:\Services\GatewayData',
      );
      await tester.tap(find.byKey(const Key('save-gateway-configuration')));
      await tester.pumpAndSettle();
      expect(savedGateway?.port, 9999);
      expect(savedGateway?.dataDirectory, r'D:\Services\GatewayData');

      await tester.tap(find.byKey(const Key('rollback-gateway')));
      await tester.pumpAndSettle();
      expect(find.text('回滚并重启 网关？'), findsOneWidget);
      await tester.tap(find.byKey(const Key('confirm-configuration-rollback')));
      await tester.pumpAndSettle();
      expect(rolledBackService, ServiceId.gateway);

      await tester.enterText(
        find.byKey(const Key('health-interval-seconds')),
        '30',
      );
      await tester.enterText(find.byKey(const Key('log-retention-days')), '3');
      await tester.enterText(
        find.byKey(const Key('lan-address')),
        '192.168.1.20',
      );
      await tester.ensureVisible(find.byKey(const Key('save-global-settings')));
      await tester.tap(find.byKey(const Key('save-global-settings')));
      await tester.pumpAndSettle();
      expect(savedSettings?.healthIntervalSeconds, 30);
      expect(savedSettings?.logRetentionDays, 3);
      expect(savedSettings?.lanAddress, '192.168.1.20');
      expect(savedSettings?.operationsAppLoginStart, false);
    },
  );

  testWidgets('validates allowlisted numeric configuration ranges locally', (
    tester,
  ) async {
    await tester.pumpWidget(
      _wrapWithApp(
        ConfigurationWorkspace(
          gatewayConfiguration: testConfigurationState(),
          hostAgentConfiguration: testConfigurationState(
            serviceId: ServiceId.hostAgent,
          ),
          globalSettings: testGlobalSettingsState(),
          networkReadiness: testNetworkReadinessState(),
          checkingNetwork: false,
          saving: false,
          onSaveGateway: (_) async {},
          onSaveHostAgent: (_) async {},
          onSaveGlobalSettings: (_) async {},
          onRunNetworkReadiness: () async {},
          onRollback: (_) async {},
        ),
      ),
    );

    await tester.enterText(
      find.byKey(const Key('health-interval-seconds')),
      '2',
    );
    await tester.ensureVisible(find.byKey(const Key('save-global-settings')));
    await tester.tap(find.byKey(const Key('save-global-settings')));
    await tester.pumpAndSettle();
    expect(find.textContaining('5 到 60'), findsOneWidget);
  });
  testWidgets('rejects a public LAN address before saving', (tester) async {
    var saves = 0;
    await tester.pumpWidget(
      _wrapWithApp(
        ConfigurationWorkspace(
          gatewayConfiguration: testConfigurationState(),
          hostAgentConfiguration: testConfigurationState(
            serviceId: ServiceId.hostAgent,
          ),
          globalSettings: testGlobalSettingsState(),
          networkReadiness: testNetworkReadinessState(),
          checkingNetwork: false,
          saving: false,
          onSaveGateway: (_) async {},
          onSaveHostAgent: (_) async {},
          onSaveGlobalSettings: (_) async => saves += 1,
          onRunNetworkReadiness: () async {},
          onRollback: (_) async {},
        ),
      ),
    );

    await tester.enterText(find.byKey(const Key('lan-address')), '8.8.8.8');
    await tester.ensureVisible(find.byKey(const Key('save-global-settings')));
    await tester.tap(find.byKey(const Key('save-global-settings')));
    await tester.pumpAndSettle();

    expect(find.text('LAN 地址必须是 RFC1918 私有 IPv4 地址。'), findsOneWidget);
    expect(saves, 0);
  });

  testWidgets(
    'distinguishes all Network Readiness outcomes and Next remediation',
    (tester) async {
      final scenarios =
          <(NetworkReadinessOverall, String, NetworkReadinessCheckStatus)>[
            (
              NetworkReadinessOverall.pass,
              'PASS',
              NetworkReadinessCheckStatus.pass,
            ),
            (
              NetworkReadinessOverall.partial,
              'PARTIAL EVIDENCE',
              NetworkReadinessCheckStatus.partial,
            ),
            (
              NetworkReadinessOverall.insufficientPrivileges,
              'INSUFFICIENT_PRIVILEGES',
              NetworkReadinessCheckStatus.insufficientPrivileges,
            ),
            (
              NetworkReadinessOverall.fail,
              'FAIL',
              NetworkReadinessCheckStatus.fail,
            ),
          ];

      for (final scenario in scenarios) {
        final action = NetworkReadinessAction(
          actionId: 'inspect-firewall-elevated',
          kind: NetworkReadinessActionKind.instruction,
          text:
              'Inspect firewall evidence from a separate elevated PowerShell.',
          command: null,
          requiresElevation: true,
        );
        await tester.pumpWidget(
          _wrapWithApp(
            ConfigurationWorkspace(
              gatewayConfiguration: testConfigurationState(),
              hostAgentConfiguration: testConfigurationState(
                serviceId: ServiceId.hostAgent,
              ),
              globalSettings: testGlobalSettingsState(
                settings: testGlobalSettings(lanAddress: '192.168.1.20'),
              ),
              networkReadiness: testNetworkReadinessState(
                result: testNetworkReadinessReport(
                  overall: scenario.$1,
                  privilege: NetworkReadinessPrivilege.standard,
                  checks: <NetworkReadinessCheck>[
                    testNetworkReadinessCheck(
                      id: 'privilege',
                      status: scenario.$3,
                      failureCategory: NetworkReadinessFailureCategory
                          .insufficientPrivileges,
                      summary: 'Privilege evidence is limited.',
                      nextActions: scenario.$1 == NetworkReadinessOverall.pass
                          ? <NetworkReadinessAction>[]
                          : <NetworkReadinessAction>[action],
                    ),
                  ],
                ),
              ),
              saving: false,
              checkingNetwork: false,
              onSaveGateway: (_) async {},
              onSaveHostAgent: (_) async {},
              onSaveGlobalSettings: (_) async {},
              onRunNetworkReadiness: () async {},
              onRollback: (_) async {},
            ),
          ),
        );
        await tester.pumpAndSettle();
        expect(find.text(scenario.$2), findsOneWidget);
        if (scenario.$1 != NetworkReadinessOverall.pass) {
          expect(
            find.textContaining('Next: Inspect firewall evidence'),
            findsOneWidget,
          );
          expect(find.textContaining('不会自动提权'), findsOneWidget);
        }
      }
    },
  );

  testWidgets(
    'toggles login-start checkboxes and runs Network Readiness check',
    (tester) async {
      GlobalSettings? savedSettings;
      var readinessChecks = 0;

      await tester.pumpWidget(
        _wrapWithApp(
          ConfigurationWorkspace(
            gatewayConfiguration: testConfigurationState(),
            hostAgentConfiguration: testConfigurationState(
              serviceId: ServiceId.hostAgent,
            ),
            globalSettings: testGlobalSettingsState(
              settings: testGlobalSettings(lanAddress: '192.168.1.20'),
            ),
            networkReadiness: testNetworkReadinessState(),
            checkingNetwork: false,
            saving: false,
            onSaveGateway: (_) async {},
            onSaveHostAgent: (_) async {},
            onSaveGlobalSettings: (settings) async {
              savedSettings = settings;
            },
            onRunNetworkReadiness: () async => readinessChecks += 1,
            onRollback: (_) async {},
          ),
        ),
      );

      await tester.ensureVisible(
        find.byKey(const Key('operations-app-login-start')),
      );
      await tester.tap(find.byKey(const Key('operations-app-login-start')));
      await tester.pump();
      await tester.ensureVisible(find.byKey(const Key('save-global-settings')));
      await tester.tap(find.byKey(const Key('save-global-settings')));
      await tester.pumpAndSettle();
      expect(savedSettings?.operationsAppLoginStart, true);

      await tester.ensureVisible(
        find.byKey(const Key('run-network-readiness')),
      );
      await tester.tap(find.byKey(const Key('run-network-readiness')));
      await tester.pumpAndSettle();
      expect(readinessChecks, 1);
    },
  );
}
