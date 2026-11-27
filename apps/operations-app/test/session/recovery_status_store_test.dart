import 'dart:convert';
import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:gpt_remote_operations/session/recovery_status_store.dart';

void main() {
  late Directory temporaryDirectory;
  late String path;

  setUp(() async {
    temporaryDirectory = await Directory.systemTemp.createTemp(
      'gpt-remote-recovery-status-',
    );
    path =
        '${temporaryDirectory.path}${Platform.pathSeparator}supervisor-recovery-status.json';
  });

  tearDown(() async {
    await temporaryDirectory.delete(recursive: true);
  });

  test('reads bounded recovery failure status', () async {
    await File(path).writeAsString(
      jsonEncode({
        'action': 'start',
        'state': 'failed',
        'code': 'task_missing',
        'message': 'The login task is not registered.',
        'updatedAt': '2026-11-27T10:20:30.000Z',
      }),
    );

    final status = await RecoveryStatusStore(statusPath: path).read();

    expect(status, isNotNull);
    expect(status!.isFailure, isTrue);
    expect(status.code, 'task_missing');
  });

  test('ignores malformed and oversized status files', () async {
    await File(path).writeAsString('{not-json');
    expect(await RecoveryStatusStore(statusPath: path).read(), isNull);

    await File(path).writeAsString('x' * (17 * 1024));
    expect(await RecoveryStatusStore(statusPath: path).read(), isNull);
  });
}
