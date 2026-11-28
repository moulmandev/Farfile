// ignore: unused_import
import 'package:intl/intl.dart' as intl;
import 'app_localizations.dart';

// ignore_for_file: type=lint

/// The translations for German (`de`).
class AppLocalizationsDe extends AppLocalizations {
  AppLocalizationsDe([String locale = 'de']) : super(locale);

  @override
  String get appTitle => 'Farfile';

  @override
  String get pairTitle => 'Mit einem Computer koppeln';

  @override
  String get pairIntro =>
      'Öffnen Sie Farfile auf dem Computer und dann „Synchronisation und Telefon…“ im ⓘ-Menü unten in der Liste: Ein QR-Code erscheint. Scannen Sie ihn, um Ihre Verbindungen hier zu haben und die Warnungen Ihrer Server zu erhalten.';

  @override
  String get pairScan => 'QR-Code scannen';

  @override
  String get pairPaste => 'Code einfügen';

  @override
  String get pairCodeLabel => 'Kopplungscode';

  @override
  String get pairRead => 'Code lesen';

  @override
  String pairInvalid(String error) {
    return 'Dieser Code ist ungültig: $error';
  }

  @override
  String get pairConfirmTitle => 'Dieses Telefon koppeln?';

  @override
  String get pairFrom => 'Computer';

  @override
  String get pairStore => 'Einstellungen gespeichert in';

  @override
  String get pairAlerts => 'Warnungen';

  @override
  String pairAlertsOn(String server) {
    return 'Ja, über $server';
  }

  @override
  String get pairAlertsOff => 'Auf dem Computer ausgeschaltet';

  @override
  String get pairKey => 'Schlüssel';

  @override
  String get pairConfirm => 'Koppeln';

  @override
  String get cancel => 'Abbrechen';

  @override
  String get pairSecretWarning =>
      'Dieser Code öffnet Ihre Einstellungen und Passwörter: Zeigen Sie ihn niemandem.';

  @override
  String get pairWorking => 'Kopplung und erste Synchronisierung…';

  @override
  String pairSyncFailed(String error) {
    return 'Telefon gekoppelt, aber die erste Synchronisierung ist fehlgeschlagen: $error';
  }

  @override
  String get scanTitle => 'QR-Code scannen';

  @override
  String get scanHint =>
      'Richten Sie die Kamera auf den QR-Code, den Farfile auf dem Computer zeigt.';

  @override
  String get scanNotACode =>
      'Dieser QR-Code ist kein Kopplungscode von Farfile.';

  @override
  String scanNoCamera(String error) {
    return 'Kamera nicht verfügbar: $error';
  }

  @override
  String get tabAlerts => 'Warnungen';

  @override
  String get tabServers => 'Server';

  @override
  String get tabConnections => 'Verbindungen';

  @override
  String get settings => 'Einstellungen';

  @override
  String get alertsEmpty => 'Keine Warnungen erhalten';

  @override
  String get alertsEmptyHint =>
      'Die Warnungen Ihrer überwachten Server erscheinen hier. Zum Prüfen nach unten ziehen.';

  @override
  String get alertsOff =>
      'Warnungen sind in dieser Kopplung ausgeschaltet: Schalten Sie sie auf dem Computer ein und koppeln Sie dieses Telefon erneut.';

  @override
  String get levelCritical => 'Kritisch';

  @override
  String get levelWarning => 'Achtung';

  @override
  String get levelOk => 'Behoben';

  @override
  String get levelInfo => 'Info';

  @override
  String alertFrom(String from) {
    return 'Gesehen von $from';
  }

  @override
  String get alertFromServer => 'Vom Server selbst gesehen';

  @override
  String refreshFailed(String error) {
    return 'Prüfen nicht möglich: $error';
  }

  @override
  String get serversEmpty => 'Keine überwachten Server';

  @override
  String get serversEmptyHint =>
      'Fügen Sie dem Dashboard von Farfile auf dem Computer Server hinzu: Sie erscheinen nach der Synchronisierung hier.';

  @override
  String get stateOk => 'OK';

  @override
  String get stateUnknown => 'Keine Warnung erhalten';

  @override
  String serverAlertsTitle(String server) {
    return 'Warnungen von $server';
  }

  @override
  String get serverNoAlerts =>
      'Für diesen Server wurde keine Warnung empfangen.';

  @override
  String get connectionsEmpty => 'Keine synchronisierten Verbindungen';

  @override
  String get connectionsEmptyHint =>
      'Die auf dem Computer gespeicherten Verbindungen erscheinen nach der Synchronisierung hier.';

  @override
  String get connectionsSearch => 'Suchen';

  @override
  String get connectionsNoMatch => 'Keine Verbindung passt.';

  @override
  String get noFolder => 'Ohne Ordner';

  @override
  String get favorite => 'Favorit';

  @override
  String get detailProtocol => 'Protokoll';

  @override
  String get detailEndpoint => 'Endpunkt';

  @override
  String get detailHost => 'Host';

  @override
  String get detailPort => 'Port';

  @override
  String get detailAccessKey => 'Zugriffsschlüssel';

  @override
  String get detailUser => 'Benutzer';

  @override
  String get detailRegion => 'Region';

  @override
  String get detailPath => 'Startordner';

  @override
  String get detailFolder => 'Ordner';

  @override
  String get detailTags => 'Schlagwörter';

  @override
  String get detailSecret => 'Passwort oder geheimer Schlüssel';

  @override
  String get secretSynced =>
      'Synchronisiert, verschlüsselt auf diesem Telefon gespeichert';

  @override
  String get secretNotSynced => 'Nicht synchronisiert';

  @override
  String get detailWatched => 'Im Dashboard überwacht';

  @override
  String get yes => 'Ja';

  @override
  String get no => 'Nein';

  @override
  String get copy => 'Kopieren';

  @override
  String get copied => 'Kopiert';

  @override
  String get defaultPort => 'Standard';

  @override
  String get settingsPairing => 'Kopplung';

  @override
  String get settingsSync => 'Synchronisierung';

  @override
  String get syncNever => 'Nie synchronisiert';

  @override
  String syncLast(String when) {
    return 'Letzte Synchronisierung $when';
  }

  @override
  String syncChanged(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count Änderungen empfangen',
      one: '1 Änderung empfangen',
      zero: 'Nichts Neues',
    );
    return '$_temp0';
  }

  @override
  String syncFailed(String error) {
    return 'Fehlgeschlagen: $error';
  }

  @override
  String get syncNow => 'Jetzt synchronisieren';

  @override
  String get syncing => 'Synchronisierung…';

  @override
  String get settingsDevices => 'Gekoppelte Geräte';

  @override
  String get thisDevice => 'Dieses Telefon';

  @override
  String deviceSeen(String when) {
    return 'Gesehen $when';
  }

  @override
  String get settingsAlerts => 'Warnungen';

  @override
  String get backgroundAlerts => 'Warnungen im Hintergrund empfangen';

  @override
  String get backgroundAlertsAndroid =>
      'Hält eine Verbindung zum Warnungsserver offen, angezeigt durch eine dauerhafte Benachrichtigung.';

  @override
  String get backgroundAlertsIos =>
      'iOS prüft ab und zu, wann es will; bei geöffneter App kommen Warnungen sofort an.';

  @override
  String get alertsServer => 'Warnungsserver';

  @override
  String get sendTest => 'Testwarnung senden';

  @override
  String get testTitle => 'Testwarnung';

  @override
  String testBody(String device) {
    return 'Wenn Sie dies lesen, erreichen Warnungen $device.';
  }

  @override
  String get testSent => 'Testwarnung gesendet';

  @override
  String testFailed(String error) {
    return 'Senden nicht möglich: $error';
  }

  @override
  String get notificationsDenied =>
      'Die Benachrichtigungen von Farfile sind ausgeschaltet: Erlauben Sie sie in den Systemeinstellungen, um Warnungen zu erhalten.';

  @override
  String get unpair => 'Dieses Telefon entkoppeln';

  @override
  String get unpairConfirmTitle => 'Dieses Telefon entkoppeln?';

  @override
  String get unpairConfirmBody =>
      'Die auf diesem Telefon gespeicherten Verbindungen, Passwörter und Warnungen werden gelöscht. Auf dem Computer und im synchronisierten Speicher ändert sich nichts.';

  @override
  String get unpairConfirm => 'Entkoppeln';

  @override
  String get serviceTitle => 'Farfile überwacht Ihre Server';

  @override
  String get serviceText => 'Mit dem Warnungsserver verbunden';

  @override
  String get channelCritical => 'Kritische Warnungen';

  @override
  String get channelWarning => 'Warnungen';

  @override
  String get channelInfo => 'Entwarnungen und Informationen';

  @override
  String get timeJustNow => 'gerade eben';

  @override
  String timeMinutes(int count) {
    return 'vor $count Min.';
  }

  @override
  String timeHours(int count) {
    return 'vor $count Std.';
  }

  @override
  String timeDays(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: 'vor $count Tagen',
      one: 'gestern',
    );
    return '$_temp0';
  }

  @override
  String get figureCpu => 'Prozessor';

  @override
  String get figureMemory => 'Arbeitsspeicher';

  @override
  String get figureSwap => 'Swap';

  @override
  String figureDisk(String mount) {
    return 'Datenträger $mount';
  }

  @override
  String get figureLoad => 'Last';

  @override
  String get figureLoadAverages => 'Last 1, 5, 15 Min.';

  @override
  String get figureUptime => 'Läuft seit';

  @override
  String get figureNetwork => 'Netzwerk';

  @override
  String get figureSystem => 'System';

  @override
  String get figureHost => 'Rechnername';

  @override
  String get figureCores => 'Kerne';

  @override
  String valuePercent(String value) {
    return '$value %';
  }

  @override
  String valueOf(String used, String total) {
    return '$used von $total';
  }

  @override
  String valueLoadPerCore(String value) {
    return '$value pro Kern';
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
    return '$days T. $hours Std.';
  }

  @override
  String uptimeHours(String hours, String minutes) {
    return '$hours Std. $minutes Min.';
  }

  @override
  String uptimeMinutes(String minutes) {
    return '$minutes Min.';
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
  String get figureNotWatched => 'ohne Schwelle';

  @override
  String get readingConnecting => 'Verbindung…';

  @override
  String get readUnreachable => 'Server nicht erreichbar';

  @override
  String get readLogin =>
      'Anmeldung abgelehnt: falsches Passwort oder falscher Schlüssel';

  @override
  String get readHostKey => 'Der Schlüssel des Servers hat sich geändert';

  @override
  String get readHostKeyAction => 'Prüfen…';

  @override
  String get readJump =>
      'Läuft über einen Sprungserver: vom Telefon aus noch nicht möglich';

  @override
  String get readAgent =>
      'Meldet sich mit dem SSH-Agenten des Computers an: vom Telefon aus nicht möglich';

  @override
  String get readNoCredentials =>
      'Für diesen Server wurde weder ein Passwort noch ein Schlüssel synchronisiert';

  @override
  String get readNotSsh => 'Keine SSH-Verbindung';

  @override
  String get readMissing =>
      'Verbindung nicht gefunden: Synchronisieren Sie dieses Telefon';

  @override
  String readOther(String error) {
    return 'Lesen nicht möglich: $error';
  }

  @override
  String readUnsupported(String system) {
    return 'System nicht unterstützt: Das Dashboard liest Linux-Server ($system)';
  }

  @override
  String get hostKeyTitle => 'Der Schlüssel des Servers hat sich geändert';

  @override
  String get hostKeyBody =>
      'Der Server zeigt einen anderen Schlüssel als den bekannten. Das ist normal, wenn er neu installiert wurde; andernfalls könnte sich jemand für ihn ausgeben. Vergleichen Sie mit dem Schlüssel des Servers, bevor Sie ihm vertrauen.';

  @override
  String get hostKeyKnown => 'Bekannter Schlüssel';

  @override
  String get hostKeySeen => 'Gezeigter Schlüssel';

  @override
  String get hostKeyTrust => 'Dem neuen Schlüssel vertrauen';

  @override
  String get detailDisks => 'Datenträger';

  @override
  String get detailLastAlerts => 'Letzte Alarme';

  @override
  String get detailNoReading => 'Noch keine Messung';

  @override
  String metricDisk(String mount) {
    return 'Datenträger $mount';
  }

  @override
  String get metricMemory => 'Arbeitsspeicher';

  @override
  String get metricCpu => 'Prozessor';

  @override
  String get metricSwap => 'Swap';

  @override
  String get metricLoad => 'Last';

  @override
  String alertAtPercent(String what, String value) {
    return '$what bei $value %';
  }

  @override
  String alertLoadPerCore(String value) {
    return 'Last von $value pro Kern';
  }

  @override
  String get alertOffline => 'antwortet nicht mehr';

  @override
  String alertBack(String what) {
    return '$what: wieder normal';
  }

  @override
  String alertLimit(String limit) {
    return 'Schwelle: $limit';
  }

  @override
  String get rangeMinutes30 => '30 Min.';

  @override
  String get rangeHours6 => '6 Std.';

  @override
  String get rangeHours24 => '24 Std.';

  @override
  String get rangeDays7 => '7 T.';

  @override
  String get chartLoadPerCore => 'Last pro Kern';

  @override
  String get chartFullestDisk => 'Vollste Festplatte';

  @override
  String get chartReceived => 'empfangen';

  @override
  String get chartSent => 'gesendet';

  @override
  String chartThreshold(String value) {
    return 'Schwelle $value';
  }

  @override
  String get chartNoData => 'Noch keine Messung in diesem Zeitraum';

  @override
  String get chartLiveOnly =>
      'Dieser Server führt keinen Offline-Verlauf: Die Kurven entstehen mit den Messungen des Telefons.';

  @override
  String chartCardTrend(String figure) {
    return '$figure · 30 Min.';
  }

  @override
  String get detailCharts => 'Verläufe';

  @override
  String get filesEmpty => 'Dieser Ordner ist leer';

  @override
  String get filesSearch => 'In diesem Ordner suchen';

  @override
  String get filesNoMatch => 'Keine Treffer';

  @override
  String get filesOpen => 'Öffnen';

  @override
  String get filesShare => 'Teilen';

  @override
  String get filesDownload => 'Herunterladen';

  @override
  String get filesRename => 'Umbenennen';

  @override
  String get filesDelete => 'Löschen';

  @override
  String get filesCopyLink => 'Freigabelink kopieren';

  @override
  String get filesLinkCopied => 'Link kopiert, 7 Tage gültig';

  @override
  String get filesUpload => 'Dateien hochladen';

  @override
  String get filesNewFolder => 'Neuer Ordner';

  @override
  String get filesName => 'Name';

  @override
  String get filesCreate => 'Erstellen';

  @override
  String filesDeleteTitle(String name) {
    return '„$name“ löschen?';
  }

  @override
  String get filesDeleteFolderBody =>
      'Der Ordner und sein gesamter Inhalt werden vom Server gelöscht.';

  @override
  String get filesDeleteFileBody => 'Die Datei wird vom Server gelöscht.';

  @override
  String get filesTransfers => 'Übertragungen';

  @override
  String get filesTransfersEmpty => 'Keine Übertragungen';

  @override
  String get filesClearEnded => 'Abgeschlossene entfernen';

  @override
  String get transferDone => 'Fertig';

  @override
  String get transferCancelled => 'Abgebrochen';

  @override
  String transferFailed(String error) {
    return 'Fehlgeschlagen: $error';
  }

  @override
  String filesDownloaded(String name) {
    return '„$name“ heruntergeladen';
  }

  @override
  String filesUploaded(String name) {
    return '„$name“ hochgeladen';
  }

  @override
  String get filesNotFound =>
      'Diese Datei oder dieser Ordner existiert nicht mehr';

  @override
  String get filesDenied => 'Der Server verweigert diesem Konto den Zugriff';

  @override
  String get filesNotSupported => 'Diese Verbindung ist kein Dateiserver';

  @override
  String get filesOpenFailed => 'Keine App kann diese Datei öffnen';

  @override
  String get filesRoot => 'Stammordner';

  @override
  String get filesBuckets => 'Buckets';

  @override
  String get filesDetails => 'Details';

  @override
  String get filesTerminal => 'Terminal';

  @override
  String get filesPreviewBinary =>
      'Diese Datei kann hier nicht angezeigt werden: Öffnen Sie sie mit einer anderen App.';

  @override
  String get terminalConnecting => 'Verbinden…';

  @override
  String get terminalEnded => 'Sitzung beendet';

  @override
  String terminalExited(String status) {
    return 'Sitzung beendet (Code $status)';
  }

  @override
  String get terminalReconnect => 'Neu verbinden';

  @override
  String get terminalNew => 'Neues Terminal';

  @override
  String get terminalCopy => 'Auswahl kopieren';

  @override
  String get terminalPaste => 'Einfügen';

  @override
  String get terminalClose => 'Terminal schließen';

  @override
  String get terminalBigger => 'Größere Schrift';

  @override
  String get terminalSmaller => 'Kleinere Schrift';

  @override
  String get terminalSessions => 'Offene Terminals';
}
