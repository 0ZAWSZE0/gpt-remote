import 'package:flutter_test/flutter_test.dart';
import 'package:forui/forui.dart';
import 'package:gpt_remote_operations/features/services/service_event_audit_panel.dart';
import 'package:gpt_remote_operations/theme/app_theme.dart';
import 'package:material_ui/material_ui.dart';
import 'package:operations_protocol/operations_protocol.dart';

Widget _wrapForTest(Widget child) => MaterialApp(
  theme: AppTheme.build(Brightness.light),
  builder: (context, inner) => FTheme(
    data: AppTheme.buildForui(Theme.of(context).brightness),
    child: inner ?? const SizedBox.shrink(),
  ),
  home: Scaffold(body: SingleChildScrollView(child: child)),
);

void main() {
  testWidgets(
    'Service detail loads durable Events and paginates with a cursor',
    (tester) async {
      final cursors = <int>[];
      await tester.pumpWidget(
        _wrapForTest(
          ServiceEventAuditPanel(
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
                }) async {
                  cursors.add(after);
                  if (after == 0) {
                    return ServiceEventPage(
                      items: <ServiceEvent>[_event(1, 'first event')],
                      nextCursor: 1,
                      asOfSequence: 12,
                      replayFloorSequence: 0,
                      replayGap: false,
                    );
                  }
                  return ServiceEventPage(
                    items: <ServiceEvent>[_event(2, 'second event')],
                    nextCursor: null,
                    asOfSequence: 12,
                    replayFloorSequence: 0,
                    replayGap: false,
                  );
                },
            loadAudit: ({
              required serviceId,
              required after,
              required limit,
              severity,
              outcome,
              action,
              operationId,
            }) async => _emptyAudit(),
          ),
        ),
      );

      await tester.tap(find.byKey(const Key('service-event-audit-gateway')));
      await tester.pumpAndSettle();
      expect(find.text('first event'), findsOneWidget);
      expect(cursors, <int>[0]);

      await tester.tap(find.byKey(const Key('event-audit-load-more')));
      await tester.pumpAndSettle();
      expect(find.text('second event'), findsOneWidget);
      expect(cursors, <int>[0, 1]);
    },
  );

  testWidgets(
    'event and audit filters are sent to the API and audit evidence is visible',
    (tester) async {
      final severities = <EventSeverity?>[];
      await tester.pumpWidget(
        _wrapForTest(
          ServiceEventAuditPanel(
            serviceId: ServiceId.hostAgent,
            loadEvents:
                ({
                  required serviceId,
                  required after,
                  required limit,
                  severity,
                  failureCategory,
                  kind,
                  operationId,
                }) async {
                  severities.add(severity);
                  return ServiceEventPage(
                    items: <ServiceEvent>[
                      _event(
                        3,
                        severity == EventSeverity.error
                            ? 'filtered error'
                            : 'all event',
                      ),
                    ],
                    nextCursor: null,
                    asOfSequence: 3,
                    replayFloorSequence: 2,
                    replayGap: true,
                  );
                },
            loadAudit:
                ({
                  required serviceId,
                  required after,
                  required limit,
                  severity,
                  outcome,
                  action,
                  operationId,
                }) async => AuditEntryPage(
                  items: <AuditEntry>[
                    AuditEntry(
                      id: 'audit-1',
                      sequence: 4,
                      serviceId: ServiceId.hostAgent,
                      operationId: 'op-4',
                      clientOperationId: 'client-4',
                      action: OperationAction.restart,
                      severity: AuditSeverity.high,
                      outcome: AuditOutcome.succeeded,
                      occurredAt: '2026-11-27T01:02:03.000Z',
                      message: 'durable audit entry',
                    ),
                  ],
                  nextCursor: null,
                  asOfSequence: 4,
                  replayFloorSequence: 2,
                  replayGap: true,
                ),
          ),
        ),
      );

      await tester.tap(find.byKey(const Key('service-event-audit-host-agent')));
      await tester.pumpAndSettle();
      expect(find.byKey(const Key('event-audit-replay-gap')), findsOneWidget);

      await tester.tap(find.byKey(const Key('event-severity-filter')));
      await tester.pumpAndSettle();
      await tester.tap(find.text('error').last);
      await tester.pumpAndSettle();
      expect(severities.last, EventSeverity.error);
      expect(find.text('filtered error'), findsOneWidget);

      await tester.tap(find.text('审计'));
      await tester.pumpAndSettle();
      expect(find.text('durable audit entry'), findsOneWidget);
      expect(find.textContaining('op-4'), findsOneWidget);
    },
  );

  testWidgets('embedded panel auto-loads, refreshes, and shows empty state', (
    tester,
  ) async {
    var loadCount = 0;
    await tester.pumpWidget(
      _wrapForTest(
        ServiceEventAuditPanel(
          serviceId: ServiceId.gateway,
          embedded: true,
          showTabSelector: false,
          loadEvents:
              ({
                required serviceId,
                required after,
                required limit,
                severity,
                failureCategory,
                kind,
                operationId,
              }) async {
                loadCount++;
                return const ServiceEventPage(
                  items: <ServiceEvent>[],
                  nextCursor: null,
                  asOfSequence: 0,
                  replayFloorSequence: 0,
                  replayGap: false,
                );
              },
        ),
      ),
    );
    await tester.pumpAndSettle();
    expect(loadCount, 1);
    expect(find.text('当前过滤条件下没有持久记录。'), findsOneWidget);

    await tester.tap(find.byKey(const Key('event-audit-refresh')));
    await tester.pumpAndSettle();
    expect(loadCount, 2);
  });
}

ServiceEvent _event(int sequence, String message) => ServiceEvent(
  eventId: sequence,
  serviceId: ServiceId.gateway,
  kind: ServiceEventKind.health,
  severity: EventSeverity.warning,
  occurredAt: '2026-11-27T01:02:03.000Z',
  lifecycleState: LifecycleState.running,
  healthState: HealthState.unhealthy,
  desiredState: DesiredState.running,
  failureCategory: FailureCategory.gatewayUnreachable,
  operationId: 'op-$sequence',
  clientOperationId: 'client-$sequence',
  message: message,
);

AuditEntryPage _emptyAudit() => const AuditEntryPage(
  items: <AuditEntry>[],
  nextCursor: null,
  asOfSequence: 0,
  replayFloorSequence: 0,
  replayGap: false,
);
