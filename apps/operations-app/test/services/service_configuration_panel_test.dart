import 'package:flutter_test/flutter_test.dart';
import 'package:gpt_remote_operations/features/services/service_configuration_panel.dart';
import 'package:material_ui/material_ui.dart';
import 'package:operations_protocol/operations_protocol.dart';

import '../support/service_fixtures.dart';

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
        MaterialApp(
          home: Scaffold(
            body: SingleChildScrollView(
              child: ConfigurationWorkspace(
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
                saving: false,
                error: null,
                onSaveGateway: (configuration) async {
                  savedGateway = configuration;
                },
                onSaveHostAgent: (_) async {},
                onSaveGlobalSettings: (settings) async {
                  savedSettings = settings;
                },
                onRollback: (serviceId) async {
                  rolledBackService = serviceId;
                },
              ),
            ),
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
      expect(find.text('回滚并重启 Gateway？'), findsOneWidget);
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
    },
  );

  testWidgets('validates allowlisted numeric configuration ranges locally', (
    tester,
  ) async {
    await tester.pumpWidget(
      MaterialApp(
        home: Scaffold(
          body: SingleChildScrollView(
            child: ConfigurationWorkspace(
              gatewayConfiguration: testConfigurationState(),
              hostAgentConfiguration: testConfigurationState(
                serviceId: ServiceId.hostAgent,
              ),
              globalSettings: testGlobalSettingsState(),
              saving: false,
              error: null,
              onSaveGateway: (_) async {},
              onSaveHostAgent: (_) async {},
              onSaveGlobalSettings: (_) async {},
              onRollback: (_) async {},
            ),
          ),
        ),
      ),
    );

    await tester.enterText(
      find.byKey(const Key('health-interval-seconds')),
      '2',
    );
    await tester.ensureVisible(find.byKey(const Key('save-global-settings')));
    await tester.tap(find.byKey(const Key('save-global-settings')));
    await tester.pump();
    expect(find.textContaining('5 到 60'), findsOneWidget);
  });
}
