// ignore: unused_import
import 'package:intl/intl.dart' as intl;
import 'app_localizations.dart';

// ignore_for_file: type=lint

/// The translations for English (`en`).
class AppLocalizationsEn extends AppLocalizations {
  AppLocalizationsEn([String locale = 'en']) : super(locale);

  @override
  String get appTitle => 'Farfile';

  @override
  String get pairTitle => 'Pair with a computer';

  @override
  String get pairIntro =>
      'On the computer, open Farfile, then “Synchronisation and phone…” in the ⓘ menu at the foot of the list: a QR code appears. Scan it to get your connections here and receive your servers\' alerts.';

  @override
  String get pairScan => 'Scan the QR code';

  @override
  String get pairPaste => 'Paste a code';

  @override
  String get pairCodeLabel => 'Pairing code';

  @override
  String get pairRead => 'Read the code';

  @override
  String pairInvalid(String error) {
    return 'This code is not valid: $error';
  }

  @override
  String get pairConfirmTitle => 'Pair this phone?';

  @override
  String get pairFrom => 'Computer';

  @override
  String get pairStore => 'Settings kept in';

  @override
  String get pairAlerts => 'Alerts';

  @override
  String pairAlertsOn(String server) {
    return 'Yes, through $server';
  }

  @override
  String get pairAlertsOff => 'Turned off on the computer';

  @override
  String get pairKey => 'Key';

  @override
  String get pairConfirm => 'Pair';

  @override
  String get cancel => 'Cancel';

  @override
  String get pairSecretWarning =>
      'This code opens your settings and passwords: never show it to anyone.';

  @override
  String get pairWorking => 'Pairing and first sync…';

  @override
  String pairSyncFailed(String error) {
    return 'Phone paired, but the first sync failed: $error';
  }

  @override
  String get scanTitle => 'Scan the QR code';

  @override
  String get scanHint => 'Point at the QR code Farfile shows on the computer.';

  @override
  String get scanNotACode => 'This QR code is not a Farfile pairing code.';

  @override
  String scanNoCamera(String error) {
    return 'Camera unavailable: $error';
  }

  @override
  String get tabAlerts => 'Alerts';

  @override
  String get tabServers => 'Servers';

  @override
  String get tabConnections => 'Connections';

  @override
  String get settings => 'Settings';

  @override
  String get alertsEmpty => 'No alerts received';

  @override
  String get alertsEmptyHint =>
      'Alerts from your watched servers will arrive here. Pull down to check.';

  @override
  String get alertsOff =>
      'Alerts are turned off in this pairing: turn them on on the computer, then pair this phone again.';

  @override
  String get levelCritical => 'Critical';

  @override
  String get levelWarning => 'Warning';

  @override
  String get levelOk => 'Recovered';

  @override
  String get levelInfo => 'Info';

  @override
  String alertFrom(String from) {
    return 'Seen by $from';
  }

  @override
  String get alertFromServer => 'Seen by the server itself';

  @override
  String refreshFailed(String error) {
    return 'Could not check: $error';
  }

  @override
  String get serversEmpty => 'No watched servers';

  @override
  String get serversEmptyHint =>
      'Add servers to Farfile\'s dashboard on the computer: they will show here after the sync.';

  @override
  String get stateOk => 'OK';

  @override
  String get stateUnknown => 'No alerts received';

  @override
  String serverAlertsTitle(String server) {
    return 'Alerts of $server';
  }

  @override
  String get serverNoAlerts => 'No alerts received for this server.';

  @override
  String get connectionsEmpty => 'No synced connections';

  @override
  String get connectionsEmptyHint =>
      'The connections saved on the computer will show here after the sync.';

  @override
  String get connectionsSearch => 'Search';

  @override
  String get connectionsNoMatch => 'No connection matches.';

  @override
  String get noFolder => 'No folder';

  @override
  String get favorite => 'Favourite';

  @override
  String get detailProtocol => 'Protocol';

  @override
  String get detailEndpoint => 'Endpoint';

  @override
  String get detailHost => 'Host';

  @override
  String get detailPort => 'Port';

  @override
  String get detailAccessKey => 'Access key';

  @override
  String get detailUser => 'User';

  @override
  String get detailRegion => 'Region';

  @override
  String get detailPath => 'Starting folder';

  @override
  String get detailFolder => 'Folder';

  @override
  String get detailTags => 'Tags';

  @override
  String get detailSecret => 'Password or secret key';

  @override
  String get secretSynced => 'Synced, kept encrypted on this phone';

  @override
  String get secretNotSynced => 'Not synced';

  @override
  String get detailWatched => 'Watched on the dashboard';

  @override
  String get yes => 'Yes';

  @override
  String get no => 'No';

  @override
  String get copy => 'Copy';

  @override
  String get copied => 'Copied';

  @override
  String get defaultPort => 'default';

  @override
  String get settingsPairing => 'Pairing';

  @override
  String get settingsSync => 'Sync';

  @override
  String get syncNever => 'Never synced';

  @override
  String syncLast(String when) {
    return 'Last sync $when';
  }

  @override
  String syncChanged(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count changes received',
      one: '1 change received',
      zero: 'Nothing new',
    );
    return '$_temp0';
  }

  @override
  String syncFailed(String error) {
    return 'Failed: $error';
  }

  @override
  String get syncNow => 'Sync now';

  @override
  String get syncing => 'Syncing…';

  @override
  String get settingsDevices => 'Paired devices';

  @override
  String get thisDevice => 'This phone';

  @override
  String deviceSeen(String when) {
    return 'Seen $when';
  }

  @override
  String get settingsAlerts => 'Alerts';

  @override
  String get backgroundAlerts => 'Receive alerts in the background';

  @override
  String get backgroundAlertsAndroid =>
      'Keeps a connection to the alerts server, shown by a permanent notification.';

  @override
  String get backgroundAlertsIos =>
      'iOS checks from time to time, when it decides to; alerts arrive live while the app is open.';

  @override
  String get alertsServer => 'Alerts server';

  @override
  String get sendTest => 'Send a test alert';

  @override
  String get testTitle => 'Test alert';

  @override
  String testBody(String device) {
    return 'If you can read this, alerts reach $device.';
  }

  @override
  String get testSent => 'Test alert sent';

  @override
  String testFailed(String error) {
    return 'Could not send: $error';
  }

  @override
  String get notificationsDenied =>
      'Farfile\'s notifications are turned off: allow them in the system settings to receive alerts.';

  @override
  String get unpair => 'Unpair this phone';

  @override
  String get unpairConfirmTitle => 'Unpair this phone?';

  @override
  String get unpairConfirmBody =>
      'The connections, passwords and alerts kept on this phone will be erased. Nothing changes on the computer or in the synced storage.';

  @override
  String get unpairConfirm => 'Unpair';

  @override
  String get serviceTitle => 'Farfile is watching your servers';

  @override
  String get serviceText => 'Connected to the alerts server';

  @override
  String get channelCritical => 'Critical alerts';

  @override
  String get channelWarning => 'Alerts';

  @override
  String get channelInfo => 'Recoveries and information';

  @override
  String get timeJustNow => 'just now';

  @override
  String timeMinutes(int count) {
    return '$count min ago';
  }

  @override
  String timeHours(int count) {
    return '$count h ago';
  }

  @override
  String timeDays(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count days ago',
      one: 'yesterday',
    );
    return '$_temp0';
  }
}
