// Showing alerts as the system's notifications.
//
// Three Android channels, so that the user can tune each in the system's
// settings: critical alerts (high importance: sound and heads-up), the
// warnings (default), recoveries and information (low, silent). The level
// is always written in the text, never told by a colour alone.

import 'dart:ui';

import 'package:flutter/foundation.dart';
import 'package:flutter_local_notifications/flutter_local_notifications.dart';

import '../l10n/app_localizations.dart';
import 'alerts_store.dart';

abstract class Notifier {
  /// Creates the channels; safe to call in every isolate.
  Future<void> init(AppLocalizations text);

  /// Asks to show notifications (Android 13 and later, iOS); true when
  /// allowed.
  Future<bool> requestPermission();

  Future<void> show(StoredAlert alert, AppLocalizations text);
}

/// The words of a level, for lists and notifications.
String levelWord(Level level, AppLocalizations text) => switch (level) {
  Level.critical => text.levelCritical,
  Level.warning => text.levelWarning,
  Level.ok => text.levelOk,
  Level.info => text.levelInfo,
};

/// The language for code running without a widget (the background
/// service): the system's when the app speaks it, else English.
AppLocalizations textForSystem() {
  final locale = PlatformDispatcher.instance.locale;
  final supported = AppLocalizations.supportedLocales
      .any((candidate) => candidate.languageCode == locale.languageCode);
  return lookupAppLocalizations(
    supported ? Locale(locale.languageCode) : const Locale('en'),
  );
}

class LocalNotifier implements Notifier {
  LocalNotifier();

  final _plugin = FlutterLocalNotificationsPlugin();
  bool _ready = false;

  static const critical = 'farfile_critical';
  static const warning = 'farfile_warning';
  static const info = 'farfile_info';

  @override
  Future<void> init(AppLocalizations text) async {
    if (_ready) return;
    await _plugin.initialize(
      settings: const InitializationSettings(
        android: AndroidInitializationSettings('@drawable/ic_stat_farfile'),
        iOS: DarwinInitializationSettings(
          requestAlertPermission: false,
          requestBadgePermission: false,
          requestSoundPermission: false,
        ),
      ),
    );
    final android = _plugin
        .resolvePlatformSpecificImplementation<
          AndroidFlutterLocalNotificationsPlugin
        >();
    if (android != null) {
      for (final channel in [
        AndroidNotificationChannel(
          critical,
          text.channelCritical,
          importance: Importance.high,
        ),
        AndroidNotificationChannel(
          warning,
          text.channelWarning,
          importance: Importance.defaultImportance,
        ),
        AndroidNotificationChannel(
          info,
          text.channelInfo,
          importance: Importance.low,
          playSound: false,
          enableVibration: false,
        ),
      ]) {
        await android.createNotificationChannel(channel);
      }
    }
    _ready = true;
  }

  @override
  Future<bool> requestPermission() async {
    if (defaultTargetPlatform == TargetPlatform.android) {
      final android = _plugin
          .resolvePlatformSpecificImplementation<
            AndroidFlutterLocalNotificationsPlugin
          >();
      return await android?.requestNotificationsPermission() ?? false;
    }
    final ios = _plugin
        .resolvePlatformSpecificImplementation<
          IOSFlutterLocalNotificationsPlugin
        >();
    return await ios?.requestPermissions(alert: true, sound: true, badge: true) ??
        false;
  }

  @override
  Future<void> show(StoredAlert alert, AppLocalizations text) async {
    final level = alert.levelKind;
    final (channel, name, importance, priority) = switch (level) {
      Level.critical => (critical, text.channelCritical, Importance.high, Priority.high),
      Level.warning => (warning, text.channelWarning, Importance.defaultImportance, Priority.defaultPriority),
      _ => (info, text.channelInfo, Importance.low, Priority.low),
    };
    final word = levelWord(level, text);
    final title = alert.title.isNotEmpty
        ? alert.title
        : [alert.server, word].where((part) => part.isNotEmpty).join(' · ');
    final body = [word, alert.body].where((part) => part.isNotEmpty).join(' · ');
    await _plugin.show(
      id: alert.id.hashCode & 0x7fffffff,
      title: title,
      body: body,
      notificationDetails: NotificationDetails(
        android: AndroidNotificationDetails(
          channel,
          name,
          importance: importance,
          priority: priority,
          category: AndroidNotificationCategory.status,
          styleInformation: BigTextStyleInformation(body),
          when: alert.at > 0 ? alert.at : null,
        ),
        iOS: DarwinNotificationDetails(
          presentAlert: true,
          presentSound: level == Level.critical || level == Level.warning,
          interruptionLevel: level == Level.critical
              ? InterruptionLevel.timeSensitive
              : InterruptionLevel.active,
        ),
      ),
    );
  }
}

/// For tests: remembers what it was asked to show.
class FakeNotifier implements Notifier {
  final shown = <StoredAlert>[];
  bool allowed = true;

  @override
  Future<void> init(AppLocalizations text) async {}

  @override
  Future<bool> requestPermission() async => allowed;

  @override
  Future<void> show(StoredAlert alert, AppLocalizations text) async =>
      shown.add(alert);
}
