import 'dart:io';

import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:gpt_remote_operations/app.dart';
import 'package:gpt_remote_operations/session/supervisor_connector.dart';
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
  });

  testWidgets('connected desktop golden at 1440x900 light', (tester) async {
    await _pumpGolden(
      tester,
      size: const Size(1440, 900),
      brightness: Brightness.light,
      connector: _FixedConnector(_connected),
    );
    await expectLater(
      find.byType(Scaffold),
      matchesGoldenFile('goldens/connected-light-1440x900.png'),
    );
  });

  testWidgets('connected desktop golden at 1440x900 dark', (tester) async {
    await _pumpGolden(
      tester,
      size: const Size(1440, 900),
      brightness: Brightness.dark,
      connector: _FixedConnector(_connected),
    );
    await expectLater(
      find.byType(Scaffold),
      matchesGoldenFile('goldens/connected-dark-1440x900.png'),
    );
  });

  testWidgets('disconnected desktop golden at 1024x720', (tester) async {
    await _pumpGolden(
      tester,
      size: const Size(1024, 720),
      brightness: Brightness.light,
      connector: _FixedConnector(
        const DisconnectedSupervisorSession(
          failure: ConnectionFailure(
            kind: ConnectionFailureKind.unavailable,
            descriptorPath: r'C:\Users\Owner\AppData\Local\GPT Remote Operations\run\supervisor-session.json',
          ),
        ),
      ),
    );
    await expectLater(
      find.byType(Scaffold),
      matchesGoldenFile('goldens/disconnected-light-1024x720.png'),
    );
  });
}

const _connected = ConnectedSupervisorSession(
  handshake: SessionHandshake(
    protocolVersion: '1.0.0',
    protocolMajor: 1,
    instanceId: '11111111-2222-3333-8444-555555555555',
    supervisorVersion: '0.1.0',
    pid: 4242,
    startedAt: '2026-11-27T10:20:30.000Z',
  ),
  port: 53124,
  descriptorPath: r'C:\Users\Owner\AppData\Local\GPT Remote Operations\run\supervisor-session.json',
);

Future<void> _pumpGolden(
  WidgetTester tester, {
  required Size size,
  required Brightness brightness,
  required SupervisorConnector connector,
}) async {
  tester.view.physicalSize = size;
  tester.view.devicePixelRatio = 1;
  addTearDown(tester.view.resetPhysicalSize);
  addTearDown(tester.view.resetDevicePixelRatio);

  await tester.pumpWidget(
    OperationsApp(
      connector: connector,
      themeMode: brightness == Brightness.dark
          ? ThemeMode.dark
          : ThemeMode.light,
    ),
  );
  await tester.pumpAndSettle();
}

final class _FixedConnector implements SupervisorConnector {
  const _FixedConnector(this.result);

  final SupervisorConnectionResult result;

  @override
  Future<SupervisorConnectionResult> connect() async => result;
}
