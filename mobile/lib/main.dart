// Farfile on phones: the connections synchronised with the computer, and
// the alerts of the watched servers as they happen.
//
// The Rust side (mobile/rust, on top of core/) reads the pairing code,
// synchronises and opens the alerts; this side shows them, keeps the
// stream of alerts open and turns them into notifications.

import 'dart:async';

import 'package:app_links/app_links.dart';
import 'package:flutter/material.dart';
import 'package:flutter_foreground_task/flutter_foreground_task.dart';

import 'src/app_controller.dart';
import 'src/background.dart';
import 'src/engine.dart';
import 'src/ui/app.dart';

Future<void> main() async {
  WidgetsFlutterBinding.ensureInitialized();
  // Lets the Android service tell the app of new alerts.
  FlutterForegroundTask.initCommunicationPort();
  final engine = await Engine.real();
  final controller = AppController(
    engine: engine,
    background: backgroundForPlatform(),
  );
  final links = AppLinks();
  runApp(FarfileApp(controller: controller, links: links.uriLinkStream));
  unawaited(controller.load());
}
