import 'dart:io';

import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:forui/forui.dart';
import 'package:gpt_remote_operations/features/services/service_event_audit_panel.dart';
import 'package:gpt_remote_operations/theme/app_theme.dart';
import 'package:material_ui/material_ui.dart';
import 'package:operations_protocol/operations_protocol.dart';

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

    final lucideLoader = FontLoader('packages/forui_lucide/ForuiLucideIcons')
      ..addFont(rootBundle.load('packages/forui_lucide/assets/lucide.ttf'));
    await lucideLoader.load();
  });

  testWidgets('durable event and audit detail golden at 1024x720 light', (
    tester,
  ) async {
    tester.view.physicalSize = const Size(1024, 720);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.resetPhysicalSize);
    addTearDown(tester.view.resetDevicePixelRatio);

    await tester.pumpWidget(
      MaterialApp(
        theme: AppTheme.build(Brightness.light),
        builder: (context, child) => FTheme(
          data: AppTheme.buildForui(Theme.of(context).brightness),
          child: child ?? const SizedBox.shrink(),
        ),
        home: Scaffold(
          body: Padding(
            padding: const EdgeInsets.all(32),
            child: SingleChildScrollView(
              child: ServiceEventAuditPanel(
                serviceId: ServiceId.gateway,
                loadEvents:
                    ({
                      required serviceId,
                      required after,
                      required limit,
                      severity,
                      failureCategory,
                      kind,
                      operationId,
                    }) async => ServiceEventPage(
                      items: <ServiceEvent>[
                        _event(
                          sequence: 41,
                          severity: EventSeverity.warning,
                          kind: ServiceEventKind.health,
                          message: 'Gateway health probe timed out; retry is pending.',
                          failureCategory: FailureCategory.gatewayUnreachable,
                        ),
                        _event(
                          sequence: 42,
                          severity: EventSeverity.info,
                          kind: ServiceEventKind.lifecycle,
                          message:
                              'Gateway restart succeeded and health is stable.',
                          operationId: 'operation-42',
                        ),
                        _event(
                          sequence: 43,
                          severity: EventSeverity.error,
                          kind: ServiceEventKind.process,
                          message: 'Gateway process exited unexpectedly; bounded recovery started.',
                          failureCategory: FailureCategory.gatewayUnreachable,
                        ),
                      ],
                      nextCursor: 43,
                      asOfSequence: 43,
                      replayFloorSequence: 20,
                      replayGap: true,
                    ),
                loadAudit:
                    ({
                      required serviceId,
                      required after,
                      required limit,
                      severity,
                      outcome,
                      action,
                      operationId,
                    }) async => const AuditEntryPage(
                      items: <AuditEntry>[],
                      nextCursor: null,
                      asOfSequence: 43,
                      replayFloorSequence: 20,
                      replayGap: true,
                    ),
              ),
            ),
          ),
        ),
      ),
    );

    await tester.tap(find.byKey(const Key('service-event-audit-gateway')));
    await tester.pumpAndSettle();

    await expectLater(
      find.byType(ServiceEventAuditPanel),
      matchesGoldenFile(
        'goldens/service-event-audit-events-light-1024x720.png',
      ),
    );
  });
}

ServiceEvent _event({
  required int sequence,
  required EventSeverity severity,
  required ServiceEventKind kind,
  required String message,
  FailureCategory? failureCategory,
  String operationId = 'operation-41',
}) {
  return ServiceEvent(
    eventId: sequence,
    serviceId: ServiceId.gateway,
    kind: kind,
    severity: severity,
    occurredAt: '2026-11-27T01:02:03.000Z',
    lifecycleState: LifecycleState.running,
    healthState: HealthState.unhealthy,
    desiredState: DesiredState.running,
    failureCategory: failureCategory,
    operationId: operationId,
    clientOperationId: 'client-41',
    message: message,
  );
}
