// The app's own choices and what it remembers of the last synchronisation,
// in `app-prefs.json` in the data folder (nothing secret).

import 'dart:convert';
import 'dart:io';

class Prefs {
  Prefs({
    this.backgroundAlerts = true,
    this.lastSyncAt = 0,
    this.lastSyncChanged = 0,
    this.lastSyncError,
  });

  factory Prefs.fromJson(Map<String, dynamic> json) => Prefs(
    backgroundAlerts: json['background_alerts'] is bool
        ? json['background_alerts'] as bool
        : true,
    lastSyncAt: json['last_sync_at'] is num
        ? (json['last_sync_at'] as num).toInt()
        : 0,
    lastSyncChanged: json['last_sync_changed'] is num
        ? (json['last_sync_changed'] as num).toInt()
        : 0,
    lastSyncError: json['last_sync_error'] is String
        ? json['last_sync_error'] as String
        : null,
  );

  /// Keep listening while the app is closed (Android), or let the system
  /// check now and then (iOS).
  bool backgroundAlerts;

  /// The last attempt to synchronise, ms since 1970; 0 for none.
  int lastSyncAt;

  /// How many items it changed here.
  int lastSyncChanged;

  /// Why it failed; null when it worked.
  String? lastSyncError;

  Map<String, dynamic> toJson() => {
    'background_alerts': backgroundAlerts,
    'last_sync_at': lastSyncAt,
    'last_sync_changed': lastSyncChanged,
    if (lastSyncError != null) 'last_sync_error': lastSyncError,
  };

  static File fileIn(Directory dir) => File('${dir.path}/app-prefs.json');

  static Future<Prefs> load(Directory dir) async {
    try {
      final json = jsonDecode(await fileIn(dir).readAsString());
      if (json is Map<String, dynamic>) return Prefs.fromJson(json);
    } on FileSystemException {
      // First start.
    } on FormatException {
      // Damaged: start again.
    }
    return Prefs();
  }

  /// The saves under way in this isolate, by file: each waits for the one
  /// before, so that two never share their temporary file.
  static final _saving = <String, Future<void>>{};
  static var _written = 0;

  Future<void> save(Directory dir) {
    final file = fileIn(dir);
    final text = jsonEncode(toJson());
    final previous = _saving[file.path] ?? Future<void>.value();
    final next = previous.catchError((Object _) {}).then((_) async {
      await dir.create(recursive: true);
      // A name of its own: the background service, in another isolate,
      // may write at the same moment.
      final temporary = File('${file.path}.$pid.${_written++}.tmp');
      await temporary.writeAsString(text, flush: true);
      await temporary.rename(file.path);
    });
    _saving[file.path] = next;
    return next.whenComplete(() {
      if (identical(_saving[file.path], next)) _saving.remove(file.path);
    });
  }
}
