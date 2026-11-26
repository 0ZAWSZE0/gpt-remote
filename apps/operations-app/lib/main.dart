import 'package:material_ui/material_ui.dart';

import 'app.dart';
import 'session/loopback_supervisor_connector.dart';
import 'session/session_descriptor_store.dart';

void main() {
  WidgetsFlutterBinding.ensureInitialized();
  final connector = LoopbackSupervisorConnector(
    SessionDescriptorStore.forCurrentUser(),
  );
  runApp(OperationsApp(connector: connector));
}
