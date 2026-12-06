import 'dart:async';

import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:forui/forui.dart';
import 'package:gpt_remote_operations/features/services/service_log_panel.dart';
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
    'logs load with gap/truncation semantics, stream live, copy and export excerpts',
    (tester) async {
      final controller = StreamController<LogExcerpt>.broadcast();
      addTearDown(controller.close);
      final exported = <LogExcerpt>[];
      final loadedCursors = <int>[];
      String? copiedText;
      tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(
        SystemChannels.platform,
        (call) async {
          if (call.method == 'Clipboard.setData') {
            copiedText =
                (call.arguments as Map<Object?, Object?>)['text'] as String?;
          }
          return null;
        },
      );
      addTearDown(
        () => tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(
          SystemChannels.platform,
          null,
        ),
      );
      await tester.pumpWidget(
        _wrapForTest(
          ServiceLogPanel(
            serviceId: ServiceId.gateway,
            events: controller.stream,
            loadLogs:
                ({
                  required serviceId,
                  required after,
                  required limit,
                  required maxBytes,
                }) async {
                  loadedCursors.add(after);
                  return LogPage(
                    items: <LogExcerpt>[
                      _excerpt(
                        sequence: 1,
                        text: 'initial redacted line',
                        truncated: true,
                        gap: true,
                      ),
                    ],
                    highWaterSequence: 1,
                    oldestRetainedSequence: 1,
                    prunedThroughSequence: 2,
                    gap: true,
                    hasMore: false,
                    retentionDays: 7,
                    retentionBytes: 2 * 1024 * 1024,
                  );
                },
            exportLogs: (serviceId, excerpts) async {
              exported.addAll(excerpts);
              expect(serviceId, ServiceId.gateway);
            },
          ),
        ),
      );

      await tester.tap(find.byKey(const Key('service-logs-gateway')));
      await tester.pumpAndSettle();
      expect(find.text('initial redacted line'), findsOneWidget);
      expect(find.byKey(const Key('service-log-gap')), findsOneWidget);
      expect(find.byKey(const Key('service-log-truncated')), findsOneWidget);
      expect(loadedCursors, <int>[0]);

      controller.add(
        _excerpt(
          sequence: 2,
          text: 'live redacted line',
          truncated: false,
          gap: false,
        ),
      );
      await tester.pumpAndSettle();
      expect(find.text('live redacted line'), findsOneWidget);

      await tester.tap(find.byKey(const Key('logs-copy')));
      await tester.pump();
      expect(copiedText, contains('initial redacted line'));
      expect(copiedText, contains('live redacted line'));
      expect(copiedText, contains('[gap:retention]'));
      await tester.tap(find.byKey(const Key('logs-export')));
      await tester.pumpAndSettle();
      expect(exported.map((item) => item.sequence), <int>[1, 2]);
      expect(
        exported.map((item) => item.text),
        everyElement(isNot(contains('secret'))),
      );
    },
  );

  testWidgets('initial load preserves live excerpts and gap state', (
    tester,
  ) async {
    final controller = StreamController<LogExcerpt>.broadcast();
    addTearDown(controller.close);
    final loaded = Completer<LogPage>();

    await tester.pumpWidget(
      _wrapForTest(
        ServiceLogPanel(
          serviceId: ServiceId.gateway,
          events: controller.stream,
          loadLogs: ({
            required serviceId,
            required after,
            required limit,
            required maxBytes,
          }) => loaded.future,
        ),
      ),
    );

    await tester.tap(find.byKey(const Key('service-logs-gateway')));
    await tester.pump();
    controller.add(
      _excerpt(
        sequence: 2,
        text: 'live retry line',
        truncated: false,
        gap: true,
      ),
    );
    await tester.pump();

    loaded.complete(
      LogPage(
        items: <LogExcerpt>[
          _excerpt(
            sequence: 1,
            text: 'historical line',
            truncated: false,
            gap: false,
          ),
        ],
        highWaterSequence: 2,
        oldestRetainedSequence: 1,
        prunedThroughSequence: 0,
        gap: false,
        hasMore: false,
        retentionDays: 7,
        retentionBytes: 2 * 1024 * 1024,
      ),
    );
    await tester.pumpAndSettle();

    expect(find.text('historical line'), findsOneWidget);
    expect(find.text('live retry line'), findsOneWidget);
    expect(find.byKey(const Key('service-log-gap')), findsOneWidget);
  });

  testWidgets('export button opens Forui path dialog when exportLogs is null', (
    tester,
  ) async {
    final controller = StreamController<LogExcerpt>.broadcast();
    addTearDown(controller.close);

    await tester.pumpWidget(
      _wrapForTest(
        ServiceLogPanel(
          serviceId: ServiceId.gateway,
          embedded: true,
          events: controller.stream,
          loadLogs:
              ({
                required serviceId,
                required after,
                required limit,
                required maxBytes,
              }) async => LogPage(
                items: <LogExcerpt>[
                  _excerpt(
                    sequence: 1,
                    text: 'line 1',
                    truncated: false,
                    gap: false,
                  ),
                ],
                highWaterSequence: 1,
                oldestRetainedSequence: 1,
                prunedThroughSequence: 0,
                gap: false,
                hasMore: false,
                retentionDays: 7,
                retentionBytes: 2 * 1024 * 1024,
              ),
        ),
      ),
    );
    await tester.pumpAndSettle();

    await tester.tap(find.byKey(const Key('logs-export')));
    await tester.pumpAndSettle();
    expect(find.byKey(const Key('log-export-path')), findsOneWidget);
    expect(find.byKey(const Key('log-export-confirm')), findsOneWidget);

    await tester.tap(find.text('取消'));
    await tester.pumpAndSettle();
    expect(find.byKey(const Key('log-export-path')), findsNothing);
  });
}

LogExcerpt _excerpt({
  required int sequence,
  required String text,
  required bool truncated,
  required bool gap,
}) => LogExcerpt(
  sequence: sequence,
  serviceId: ServiceId.gateway,
  stream: sequence.isEven ? LogStream.stderr : LogStream.stdout,
  occurredAt: '2026-11-27T01:02:03.000Z',
  sourceGeneration: 'generation-1',
  sourceSequenceStart: sequence,
  sourceSequenceEnd: sequence,
  text: text,
  truncated: truncated,
  hadInvalidUtf8: false,
  redactionVersion: 1,
  gap: gap,
  gapReason: gap ? LogGapReason.retention : null,
  droppedBytes: null,
);
