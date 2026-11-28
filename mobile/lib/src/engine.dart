// What the app does without any screen: synchronising, polling ntfy, taking
// in an alert. The app, the Android service and the iOS background task
// each build one in their isolate.

import 'dart:io';

import 'package:device_info_plus/device_info_plus.dart';
import 'package:flutter/foundation.dart';
import 'package:path_provider/path_provider.dart';

import '../l10n/app_localizations.dart';
import 'alerts_store.dart';
import 'bridge.dart';
import 'notifier.dart';
import 'ntfy.dart';
import 'ntfy.dart' as ntfy show poll;
import 'prefs.dart';
import 'secrets.dart';

/// Below this, a synchronisation is not tried again by itself.
const resyncEvery = Duration(hours: 3);

class Engine {
  Engine({
    required this.bridge,
    required this.secrets,
    required this.dataDir,
    required this.notifier,
    required this.device,
    LineSource? lines,
  }) : alerts = AlertsStore(File('${dataDir.path}/alerts.json')),
       lines = lines ?? HttpLineSource();

  /// The engine of the real app, in this isolate.
  static Future<Engine> real() async {
    await ensureRust();
    return Engine(
      bridge: const RustBridge(),
      secrets: const SecureSecretStore(),
      dataDir: await getApplicationSupportDirectory(),
      notifier: LocalNotifier(),
      device: await DeviceName.read(),
    );
  }

  final Bridge bridge;
  final SecretStore secrets;
  final Directory dataDir;
  final Notifier notifier;
  final DeviceName device;
  final AlertsStore alerts;
  final LineSource lines;

  Future<String?> code() => secrets.readCode();

  Future<Prefs> prefs() => Prefs.load(dataDir);

  /// Synchronises, and notes how it went in the preferences. Throws on
  /// failure, after noting it.
  Future<SyncReport> sync(String code) async {
    final prefs = await this.prefs();
    try {
      final report = await bridge.syncNow(
        code: code,
        dataDir: dataDir.path,
        deviceName: device.name,
        platform: device.platform,
      );
      prefs
        ..lastSyncAt = report.at
        ..lastSyncChanged = report.changed
        ..lastSyncError = null;
      await prefs.save(dataDir);
      return report;
    } catch (error) {
      prefs
        ..lastSyncAt = DateTime.now().millisecondsSinceEpoch
        ..lastSyncChanged = 0
        ..lastSyncError = describeError(error);
      await prefs.save(dataDir);
      rethrow;
    }
  }

  /// Synchronises when the last attempt is older than [resyncEvery];
  /// failures are only noted.
  Future<void> syncIfStale(String code) async {
    final prefs = await this.prefs();
    final age = DateTime.now().millisecondsSinceEpoch - prefs.lastSyncAt;
    if (age < resyncEvery.inMilliseconds) return;
    try {
      await sync(code);
    } catch (_) {
      // Noted in the preferences, shown in the settings.
    }
  }

  /// Takes in one message of the stream: keeps the alert it holds, and
  /// shows it when it is new and `notify` is set.
  Future<StoredAlert?> receive(
    AlertView? view,
    String ntfyId, {
    required bool notify,
    AppLocalizations? text,
  }) async {
    if (view == null) {
      await alerts.add(const [], lastNtfyId: ntfyId);
      return null;
    }
    final alert = StoredAlert.fromView(
      view,
      receivedAt: DateTime.now().millisecondsSinceEpoch,
    );
    final fresh = await alerts.add([alert], lastNtfyId: ntfyId);
    if (fresh.isEmpty) return null;
    if (notify) await notifier.show(alert, text ?? textForSystem());
    return alert;
  }

  /// Asks ntfy for what came since the last message seen. Returns the new
  /// alerts, shown as notifications when `notify` is set.
  Future<List<StoredAlert>> poll(
    String code, {
    required bool notify,
    AppLocalizations? text,
  }) async {
    final target = bridge.pushTarget(code);
    if (target == null) return const [];
    final data = await alerts.load();
    final result = await ntfyPoll(target, data.lastNtfyId, code);
    final now = DateTime.now().millisecondsSinceEpoch;
    final fresh = await alerts.add(
      [for (final view in result.alerts) StoredAlert.fromView(view, receivedAt: now)],
      lastNtfyId: result.lastId,
    );
    if (notify) {
      for (final alert in fresh) {
        await notifier.show(alert, text ?? textForSystem());
      }
    }
    return fresh;
  }

  Future<PollResult> ntfyPoll(PushTarget target, String? since, String code) =>
      ntfy.poll(
        source: lines,
        target: target,
        since: since,
        decode: (line) => bridge.readStreamLine(code, line),
      );

  /// A listener on the stream of the pairing; null when alerts are off.
  AlertListener? listener(
    String code, {
    required bool notify,
    required String? lastId,
    void Function(StoredAlert alert)? onAlert,
    AppLocalizations? text,
  }) {
    final target = bridge.pushTarget(code);
    if (target == null) return null;
    return AlertListener(
      source: lines,
      target: target,
      lastId: lastId,
      decode: (line) => bridge.readStreamLine(code, line),
      onMessage: (view, id) async {
        final alert = await receive(view, id, notify: notify, text: text);
        if (alert != null) onAlert?.call(alert);
      },
    );
  }

  /// Forgets everything of the pairing on this phone.
  Future<void> unpair() async {
    await bridge.forget(dataDir.path);
    await alerts.clear();
    await secrets.deleteCode();
    final prefs = await this.prefs();
    prefs
      ..lastSyncAt = 0
      ..lastSyncChanged = 0
      ..lastSyncError = null;
    await prefs.save(dataDir);
  }
}

/// What the phone is called among the devices of the synchronisation.
class DeviceName {
  const DeviceName(this.name, this.platform);

  final String name;

  /// `android` or `ios`.
  final String platform;

  static Future<DeviceName> read() async {
    final info = DeviceInfoPlugin();
    try {
      if (defaultTargetPlatform == TargetPlatform.iOS) {
        final ios = await info.iosInfo;
        return DeviceName(ios.name.isNotEmpty ? ios.name : ios.model, 'ios');
      }
      if (defaultTargetPlatform == TargetPlatform.android) {
        final android = await info.androidInfo;
        final brand = android.manufacturer.isEmpty
            ? ''
            : '${android.manufacturer[0].toUpperCase()}${android.manufacturer.substring(1)} ';
        final model = android.model.toLowerCase().startsWith(android.manufacturer.toLowerCase())
            ? android.model
            : '$brand${android.model}';
        return DeviceName(model, 'android');
      }
    } catch (_) {
      // Fall through to a plain name.
    }
    return DeviceName(
      'Phone',
      defaultTargetPlatform == TargetPlatform.iOS ? 'ios' : 'android',
    );
  }
}
