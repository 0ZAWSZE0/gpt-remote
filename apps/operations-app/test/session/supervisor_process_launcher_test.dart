import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:gpt_remote_operations/session/supervisor_process_launcher.dart';

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();

  const channel = MethodChannel('gpt_remote/supervisor_process');
  final messenger =
      TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger;

  tearDown(() {
    messenger.setMockMethodCallHandler(channel, null);
  });

  test('invokes ensureStarted on gpt_remote/supervisor_process', () async {
    final calls = <String>[];
    messenger.setMockMethodCallHandler(channel, (call) async {
      calls.add(call.method);
      return <String, Object?>{'status': 'started', 'pid': 1234};
    });

    const launcher = MethodChannelSupervisorProcessLauncher();
    await launcher.ensureStarted();

    expect(calls, ['ensureStarted']);
  });

  test('maps PlatformException to SupervisorProcessLaunchException', () async {
    messenger.setMockMethodCallHandler(channel, (call) async {
      throw PlatformException(
        code: 'supervisor_binary_not_found',
        message: 'missing binary',
      );
    });

    const launcher = MethodChannelSupervisorProcessLauncher();

    await expectLater(
      launcher.ensureStarted(),
      throwsA(
        isA<SupervisorProcessLaunchException>()
            .having((e) => e.code, 'code', 'supervisor_binary_not_found')
            .having((e) => e.message, 'message', 'missing binary'),
      ),
    );
  });

  test(
    'maps MissingPluginException to supervisor_process_unavailable',
    () async {
      const launcher = MethodChannelSupervisorProcessLauncher();

      await expectLater(
        launcher.ensureStarted(),
        throwsA(
          isA<SupervisorProcessLaunchException>().having(
            (e) => e.code,
            'code',
            'supervisor_process_unavailable',
          ),
        ),
      );
    },
  );

  test(
    'invokes shutdownSupervisorAndExit on gpt_remote/supervisor_process',
    () async {
      final calls = <String>[];
      messenger.setMockMethodCallHandler(channel, (call) async {
        calls.add(call.method);
        return <String, Object?>{
          'exitedGracefully': true,
          'forcedJobClose': false,
        };
      });

      const launcher = MethodChannelSupervisorProcessLauncher();
      await launcher.shutdownSupervisorAndExit();

      expect(calls, ['shutdownSupervisorAndExit']);
    },
  );
}
