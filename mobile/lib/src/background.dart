// Alerts while the app is closed.
//
// Android: a foreground service (flutter_foreground_task) keeps the stream
// of the ntfy topic open, in an isolate of its own, and shows each alert
// as it comes; it also synchronises every few hours. Android requires such
// a service to show a permanent notification, and to state its type: this
// one is `specialUse` (see AndroidManifest.xml), since `dataSync` may only
// run six hours a day from Android 15 on, and starting from boot is refused
// to it.
//
// iOS: no app may keep a connection open in the background. The system
// wakes the app now and then for a background refresh (BGTaskScheduler,
// through the workmanager plugin), when it sees fit: it then asks ntfy for
// what came since, and shows it. Live alerts need the app open.

import 'dart:async';

import 'package:flutter/foundation.dart';
import 'package:flutter/painting.dart' show Color;
import 'package:flutter_foreground_task/flutter_foreground_task.dart';
import 'package:workmanager/workmanager.dart';

import '../l10n/app_localizations.dart';
import 'engine.dart';
import 'notifier.dart';
import 'ntfy.dart';

/// The identifier of the iOS background refresh, also listed under
/// BGTaskSchedulerPermittedIdentifiers in Info.plist.
const iosRefreshTask = 'io.github.moulmandev.farfile.refresh';

/// What the service tells the app: new alerts, or a synchronisation done.
const messageAlerts = 'alerts';
const messageSynced = 'synced';

/// Turning the background alerts on and off.
abstract class BackgroundAlerts {
  /// Whether the background keeps a live connection (Android), so that the
  /// app should not listen itself.
  bool get listensLive;

  Future<bool> get running;

  Future<void> enable(AppLocalizations text);

  Future<void> disable();

  /// Called with what the background tells the app.
  void listen(void Function(Object message) onMessage);

  void unlisten(void Function(Object message) onMessage);
}

BackgroundAlerts backgroundForPlatform() =>
    defaultTargetPlatform == TargetPlatform.android
    ? AndroidBackground()
    : IosBackground();

class AndroidBackground implements BackgroundAlerts {
  @override
  bool get listensLive => true;

  @override
  Future<bool> get running => FlutterForegroundTask.isRunningService;

  @override
  Future<void> enable(AppLocalizations text) async {
    FlutterForegroundTask.init(
      androidNotificationOptions: AndroidNotificationOptions(
        channelId: 'farfile_service',
        channelName: text.serviceTitle,
        channelImportance: NotificationChannelImportance.LOW,
        priority: NotificationPriority.LOW,
        onlyAlertOnce: true,
      ),
      iosNotificationOptions: const IOSNotificationOptions(
        showNotification: false,
        playSound: false,
      ),
      foregroundTaskOptions: ForegroundTaskOptions(
        // Checks whether a synchronisation is due.
        eventAction: ForegroundTaskEventAction.repeat(15 * 60 * 1000),
        autoRunOnBoot: true,
        autoRunOnMyPackageReplaced: true,
        allowWakeLock: true,
        allowWifiLock: true,
      ),
    );
    // Battery saving would hold the connection back for minutes at a
    // time: ask, once, to be left out of it (the system shows its dialog).
    if (!await FlutterForegroundTask.isIgnoringBatteryOptimizations) {
      await FlutterForegroundTask.requestIgnoreBatteryOptimization();
    }
    if (await FlutterForegroundTask.isRunningService) {
      await FlutterForegroundTask.restartService();
      return;
    }
    await FlutterForegroundTask.startService(
      serviceId: 7101,
      serviceTypes: const [ForegroundServiceTypes.specialUse],
      notificationTitle: text.serviceTitle,
      notificationText: text.serviceText,
      notificationIcon: const NotificationIcon(
        metaDataName: 'io.github.moulmandev.farfile.SERVICE_ICON',
        backgroundColor: Color(0xFF3B5BDB),
      ),
      callback: startAlertService,
    );
  }

  @override
  Future<void> disable() async {
    if (await FlutterForegroundTask.isRunningService) {
      await FlutterForegroundTask.stopService();
    }
  }

  @override
  void listen(void Function(Object message) onMessage) =>
      FlutterForegroundTask.addTaskDataCallback(onMessage);

  @override
  void unlisten(void Function(Object message) onMessage) =>
      FlutterForegroundTask.removeTaskDataCallback(onMessage);
}

/// Started by the service, in its own isolate.
@pragma('vm:entry-point')
void startAlertService() {
  FlutterForegroundTask.setTaskHandler(AlertServiceHandler());
}

class AlertServiceHandler extends TaskHandler {
  Engine? _engine;
  AlertListener? _listener;
  bool _syncing = false;

  @override
  Future<void> onStart(DateTime timestamp, TaskStarter starter) async {
    final engine = _engine = await Engine.real();
    final text = textForSystem();
    await engine.notifier.init(text);
    final code = await engine.code();
    if (code == null) {
      // Unpaired meanwhile: nothing to listen to.
      await FlutterForegroundTask.stopService();
      return;
    }
    final data = await engine.alerts.load();
    _listener = engine.listener(
      code,
      notify: true,
      lastId: data.lastNtfyId,
      text: text,
      onAlert: (_) => FlutterForegroundTask.sendDataToMain(messageAlerts),
    )?..start();
    unawaited(_resync());
  }

  @override
  void onRepeatEvent(DateTime timestamp) => unawaited(_resync());

  Future<void> _resync() async {
    final engine = _engine;
    if (engine == null || _syncing) return;
    _syncing = true;
    try {
      final code = await engine.code();
      if (code == null) return;
      await engine.syncIfStale(code);
      FlutterForegroundTask.sendDataToMain(messageSynced);
    } finally {
      _syncing = false;
    }
  }

  @override
  void onReceiveData(Object data) {
    // The app came back to the front: no need to wait for the next try.
    if (data == 'retry') _listener?.retryNow();
  }

  @override
  void onNotificationPressed() => FlutterForegroundTask.launchApp();

  @override
  Future<void> onDestroy(DateTime timestamp, bool isTimeout) async {
    await _listener?.stop();
  }
}

class IosBackground implements BackgroundAlerts {
  @override
  bool get listensLive => false;

  bool _enabled = false;

  @override
  Future<bool> get running async => _enabled;

  @override
  Future<void> enable(AppLocalizations text) async {
    await Workmanager().initialize(iosBackgroundDispatcher);
    await Workmanager().registerPeriodicTask(
      iosRefreshTask,
      iosRefreshTask,
      frequency: const Duration(minutes: 15),
      // On iOS, the earliest the system may run it; when, it decides.
      initialDelay: const Duration(minutes: 15),
      constraints: Constraints(networkType: NetworkType.connected),
    );
    _enabled = true;
  }

  @override
  Future<void> disable() async {
    await Workmanager().cancelByUniqueName(iosRefreshTask);
    _enabled = false;
  }

  @override
  void listen(void Function(Object message) onMessage) {}

  @override
  void unlisten(void Function(Object message) onMessage) {}
}

/// Run by iOS when it grants a background refresh.
@pragma('vm:entry-point')
void iosBackgroundDispatcher() {
  Workmanager().executeTask((task, input) async {
    try {
      final engine = await Engine.real();
      final text = textForSystem();
      await engine.notifier.init(text);
      final code = await engine.code();
      if (code == null) return true;
      await engine.poll(code, notify: true, text: text);
      await engine.syncIfStale(code);
      return true;
    } catch (_) {
      return false;
    }
  });
}

/// For tests.
class FakeBackground implements BackgroundAlerts {
  FakeBackground({this.listensLive = true});

  @override
  final bool listensLive;

  bool enabled = false;
  final _listeners = <void Function(Object)>[];

  @override
  Future<bool> get running async => enabled;

  @override
  Future<void> enable(AppLocalizations text) async => enabled = true;

  @override
  Future<void> disable() async => enabled = false;

  @override
  void listen(void Function(Object message) onMessage) =>
      _listeners.add(onMessage);

  @override
  void unlisten(void Function(Object message) onMessage) =>
      _listeners.remove(onMessage);

  void send(Object message) {
    for (final listener in List.of(_listeners)) {
      listener(message);
    }
  }
}
