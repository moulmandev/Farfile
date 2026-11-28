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

  @override
  String get figureCpu => 'Processor';

  @override
  String get figureMemory => 'Memory';

  @override
  String get figureSwap => 'Swap';

  @override
  String figureDisk(String mount) {
    return 'Disk $mount';
  }

  @override
  String get figureLoad => 'Load';

  @override
  String get figureLoadAverages => 'Load 1, 5, 15 min';

  @override
  String get figureUptime => 'Up for';

  @override
  String get figureNetwork => 'Network';

  @override
  String get figureSystem => 'System';

  @override
  String get figureHost => 'Host name';

  @override
  String get figureCores => 'Cores';

  @override
  String valuePercent(String value) {
    return '$value%';
  }

  @override
  String valueOf(String used, String total) {
    return '$used of $total';
  }

  @override
  String valueLoadPerCore(String value) {
    return '$value per core';
  }

  @override
  String valueLoadAverages(String one, String five, String fifteen) {
    return '$one · $five · $fifteen';
  }

  @override
  String valueRates(String received, String sent) {
    return '↓ $received/s · ↑ $sent/s';
  }

  @override
  String uptimeDays(String days, String hours) {
    return '$days d $hours h';
  }

  @override
  String uptimeHours(String hours, String minutes) {
    return '$hours h $minutes min';
  }

  @override
  String uptimeMinutes(String minutes) {
    return '$minutes min';
  }

  @override
  String unitB(String value) {
    return '$value B';
  }

  @override
  String unitKB(String value) {
    return '$value KB';
  }

  @override
  String unitMB(String value) {
    return '$value MB';
  }

  @override
  String unitGB(String value) {
    return '$value GB';
  }

  @override
  String unitTB(String value) {
    return '$value TB';
  }

  @override
  String get figureNotWatched => 'no threshold';

  @override
  String get readingConnecting => 'Connecting…';

  @override
  String get readUnreachable => 'Server out of reach';

  @override
  String get readLogin => 'Login refused: wrong password or key';

  @override
  String get readHostKey => 'The server\'s key changed';

  @override
  String get readHostKeyAction => 'Check…';

  @override
  String get readJump =>
      'Goes through a jump host: not yet possible from the phone';

  @override
  String get readAgent =>
      'Logs in with the computer\'s SSH agent: not possible from the phone';

  @override
  String get readNoCredentials =>
      'Neither a password nor a key was synchronised for this server';

  @override
  String get readNotSsh => 'Not an SSH connection';

  @override
  String get readMissing => 'Connection not found: synchronise this phone';

  @override
  String readOther(String error) {
    return 'Cannot read it: $error';
  }

  @override
  String readUnsupported(String system) {
    return 'System not supported: the dashboard reads Linux servers ($system)';
  }

  @override
  String get hostKeyTitle => 'The server\'s key changed';

  @override
  String get hostKeyBody =>
      'The server shows another key than the one known. That is normal if it was reinstalled; otherwise someone could be passing for it. Compare with the server\'s key before trusting it.';

  @override
  String get hostKeyKnown => 'Known key';

  @override
  String get hostKeySeen => 'Key shown';

  @override
  String get hostKeyTrust => 'Trust the new key';

  @override
  String get detailDisks => 'Disks';

  @override
  String get detailLastAlerts => 'Latest alerts';

  @override
  String get detailNoReading => 'No reading yet';

  @override
  String metricDisk(String mount) {
    return 'disk $mount';
  }

  @override
  String get metricMemory => 'memory';

  @override
  String get metricCpu => 'processor';

  @override
  String get metricSwap => 'swap';

  @override
  String get metricLoad => 'load';

  @override
  String alertAtPercent(String what, String value) {
    return '$what at $value%';
  }

  @override
  String alertLoadPerCore(String value) {
    return 'load of $value per core';
  }

  @override
  String get alertOffline => 'no longer answers';

  @override
  String alertBack(String what) {
    return '$what: back to normal';
  }

  @override
  String alertLimit(String limit) {
    return 'threshold: $limit';
  }

  @override
  String get rangeMinutes30 => '30 min';

  @override
  String get rangeHours6 => '6 h';

  @override
  String get rangeHours24 => '24 h';

  @override
  String get rangeDays7 => '7 d';

  @override
  String get chartLoadPerCore => 'Load per core';

  @override
  String get chartFullestDisk => 'Fullest disk';

  @override
  String get chartReceived => 'received';

  @override
  String get chartSent => 'sent';

  @override
  String chartThreshold(String value) {
    return 'threshold $value';
  }

  @override
  String get chartNoData => 'No reading over this period yet';

  @override
  String get chartLiveOnly =>
      'This server keeps no offline history: the curves draw as the phone reads it.';

  @override
  String chartCardTrend(String figure) {
    return '$figure · 30 min';
  }

  @override
  String get detailCharts => 'Charts';

  @override
  String get filesEmpty => 'This folder is empty';

  @override
  String get filesSearch => 'Search this folder';

  @override
  String get filesNoMatch => 'Nothing matches';

  @override
  String get filesOpen => 'Open';

  @override
  String get filesShare => 'Share';

  @override
  String get filesDownload => 'Download';

  @override
  String get filesRename => 'Rename';

  @override
  String get filesDelete => 'Delete';

  @override
  String get filesCopyLink => 'Copy a sharing link';

  @override
  String get filesLinkCopied => 'Link copied, valid for 7 days';

  @override
  String get filesUpload => 'Upload files';

  @override
  String get filesNewFolder => 'New folder';

  @override
  String get filesName => 'Name';

  @override
  String get filesCreate => 'Create';

  @override
  String filesDeleteTitle(String name) {
    return 'Delete “$name”?';
  }

  @override
  String get filesDeleteFolderBody =>
      'The folder and everything in it will be deleted from the server.';

  @override
  String get filesDeleteFileBody => 'The file will be deleted from the server.';

  @override
  String get filesTransfers => 'Transfers';

  @override
  String get filesTransfersEmpty => 'No transfers';

  @override
  String get filesClearEnded => 'Clear finished';

  @override
  String get transferDone => 'Done';

  @override
  String get transferCancelled => 'Cancelled';

  @override
  String transferFailed(String error) {
    return 'Failed: $error';
  }

  @override
  String filesDownloaded(String name) {
    return '“$name” downloaded';
  }

  @override
  String filesUploaded(String name) {
    return '“$name” uploaded';
  }

  @override
  String get filesNotFound => 'This file or folder no longer exists';

  @override
  String get filesDenied => 'The server denies this account access';

  @override
  String get filesNotSupported => 'This connection is not a file server';

  @override
  String get filesOpenFailed => 'No app can open this file';

  @override
  String get filesRoot => 'Root';

  @override
  String get filesBuckets => 'Buckets';

  @override
  String get filesDetails => 'Details';

  @override
  String get filesTerminal => 'Terminal';

  @override
  String get filesPreviewBinary =>
      'This file cannot be shown here: open it with another app.';

  @override
  String get terminalConnecting => 'Connecting…';

  @override
  String get terminalEnded => 'Session ended';

  @override
  String terminalExited(String status) {
    return 'Session ended (code $status)';
  }

  @override
  String get terminalReconnect => 'Reconnect';

  @override
  String get terminalNew => 'New terminal';

  @override
  String get terminalCopy => 'Copy the selection';

  @override
  String get terminalPaste => 'Paste';

  @override
  String get terminalClose => 'Close the terminal';

  @override
  String get terminalBigger => 'Larger text';

  @override
  String get terminalSmaller => 'Smaller text';

  @override
  String get terminalSessions => 'Open terminals';
}
