import 'dart:async';
import 'dart:io';
import 'dart:ui' as ui;

import 'package:flutter/rendering.dart';
import 'package:material_ui/material_ui.dart';

import 'app.dart';
import 'session/loopback_supervisor_connector.dart';
import 'session/session_descriptor_store.dart';
import 'session/supervisor_process_launcher.dart';

final GlobalKey _screenshotBoundaryKey = GlobalKey();

void main() {
  WidgetsFlutterBinding.ensureInitialized();
  final connector = LoopbackSupervisorConnector(
    SessionDescriptorStore.forCurrentUser(),
    processLauncher: const MethodChannelSupervisorProcessLauncher(),
  );
  final screenshotPath =
      Platform.environment['GPT_REMOTE_OPERATIONS_SMOKE_SCREENSHOT'];
  if (screenshotPath != null && screenshotPath.trim().isNotEmpty) {
    WidgetsBinding.instance.addPostFrameCallback((_) {
      Timer(const Duration(seconds: 15), () {
        unawaited(_writeSmokeScreenshot(screenshotPath.trim()));
      });
    });
  }
  runApp(
    RepaintBoundary(
      key: _screenshotBoundaryKey,
      child: OperationsApp(connector: connector),
    ),
  );
}

Future<void> _writeSmokeScreenshot(String path) async {
  final renderObject = _screenshotBoundaryKey.currentContext
      ?.findRenderObject();
  if (renderObject is! RenderRepaintBoundary) {
    return;
  }
  final image = await renderObject.toImage(pixelRatio: 1);
  try {
    final bytes = await image.toByteData(format: ui.ImageByteFormat.png);
    if (bytes == null) {
      return;
    }
    final directory = File(path).parent;
    await directory.create(recursive: true);
    await File(path).writeAsBytes(bytes.buffer.asUint8List(), flush: true);
  } finally {
    image.dispose();
  }
}
