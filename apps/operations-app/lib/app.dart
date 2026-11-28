import 'package:material_ui/material_ui.dart';

import 'features/connection/connection_page.dart';
import 'session/recovery_launcher.dart';
import 'session/recovery_status_store.dart';
import 'session/supervisor_configuration_client.dart';
import 'session/supervisor_connector.dart';
import 'session/supervisor_log_opener.dart';
import 'session/supervisor_observation_client.dart';
import 'session/supervisor_operation_client.dart';

final class OperationsApp extends StatelessWidget {
  const OperationsApp({
    super.key,
    required this.connector,
    this.observationClientFactory = createLoopbackObservationClient,
    this.operationClientFactory = createLoopbackOperationClient,
    this.recoveryLauncher = const MethodChannelSupervisorRecoveryLauncher(),
    this.supervisorLogOpener = const MethodChannelSupervisorLogOpener(),
    this.recoveryStatusReader,
    this.configurationClientFactory = createLoopbackConfigurationClient,
    this.themeMode = ThemeMode.system,
  });

  final SupervisorConnector connector;
  final SupervisorObservationClientFactory observationClientFactory;
  final SupervisorOperationClientFactory operationClientFactory;
  final SupervisorRecoveryLauncher recoveryLauncher;
  final SupervisorLogOpener supervisorLogOpener;
  final SupervisorRecoveryStatusReader? recoveryStatusReader;
  final SupervisorConfigurationClientFactory configurationClientFactory;
  final ThemeMode themeMode;

  @override
  Widget build(BuildContext context) {
    return MaterialApp(
      title: 'GPT Remote Operations',
      debugShowCheckedModeBanner: false,
      themeMode: themeMode,
      locale: const Locale('zh', 'CN'),
      supportedLocales: const [Locale('zh', 'CN'), Locale('en')],
      localizationsDelegates: GlobalMaterialLocalizations.delegates,
      theme: _theme(Brightness.light),
      darkTheme: _theme(Brightness.dark),
      home: ConnectionPage(
        connector: connector,
        observationClientFactory: observationClientFactory,
        operationClientFactory: operationClientFactory,
        recoveryLauncher: recoveryLauncher,
        supervisorLogOpener: supervisorLogOpener,
        recoveryStatusReader: recoveryStatusReader,
        configurationClientFactory: configurationClientFactory,
      ),
    );
  }

  ThemeData _theme(Brightness brightness) {
    final scheme = ColorScheme.fromSeed(
      seedColor: const Color(0xFF006A6A),
      brightness: brightness,
    );
    return ThemeData(
      colorScheme: scheme,
      useMaterial3: true,
      visualDensity: VisualDensity.standard,
      scaffoldBackgroundColor: scheme.surface,
      fontFamily: 'NotoSansSC',
    );
  }
}
