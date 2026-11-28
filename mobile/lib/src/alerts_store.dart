// The alerts received, kept in `alerts.json` in the data folder: the newest
// [AlertsStore.cap], each once, with the id of the last ntfy message seen,
// so that the next connection asks for what came after it.
//
// The app and its background service (another isolate) both write the
// file: every write reads it again first and merges, and goes through a
// temporary file renamed into place, so that neither loses the other's
// alerts nor leaves half a file.

import 'dart:convert';
import 'dart:io';
import 'dart:math';

import 'bridge.dart';

/// The levels an alert can have.
enum Level {
  critical,
  warning,
  ok,
  info;

  static Level parse(String text) => switch (text) {
    'critical' => critical,
    'warning' => warning,
    'ok' => ok,
    _ => info,
  };

  /// Worse levels first.
  int get severity => switch (this) {
    critical => 3,
    warning => 2,
    info => 1,
    ok => 0,
  };
}

class StoredAlert {
  const StoredAlert({
    required this.id,
    required this.ntfyId,
    required this.at,
    required this.serverId,
    required this.server,
    required this.metric,
    required this.level,
    required this.title,
    required this.body,
    this.value,
    this.limit,
    required this.from,
    required this.receivedAt,
  });

  factory StoredAlert.fromView(AlertView view, {required int receivedAt}) =>
      StoredAlert(
        id: view.id,
        ntfyId: view.ntfyId,
        at: view.at,
        serverId: view.serverId,
        server: view.server,
        metric: view.metric,
        level: view.level,
        title: view.title,
        body: view.body,
        value: view.value,
        limit: view.limit,
        from: view.from,
        receivedAt: receivedAt,
      );

  factory StoredAlert.fromJson(Map<String, dynamic> json) {
    String text(String name) => json[name] is String ? json[name] as String : '';
    int number(String name) => json[name] is num ? (json[name] as num).toInt() : 0;
    double? decimal(String name) =>
        json[name] is num ? (json[name] as num).toDouble() : null;
    return StoredAlert(
      id: text('id'),
      ntfyId: text('ntfy_id'),
      at: number('at'),
      serverId: text('server_id'),
      server: text('server'),
      metric: text('metric'),
      level: text('level'),
      title: text('title'),
      body: text('body'),
      value: decimal('value'),
      limit: decimal('limit'),
      from: text('from'),
      receivedAt: number('received_at'),
    );
  }

  final String id;
  final String ntfyId;

  /// When it happened, ms since 1970 (the sender's clock).
  final int at;
  final String serverId;
  final String server;
  final String metric;
  final String level;
  final String title;
  final String body;
  final double? value;
  final double? limit;
  final String from;

  /// When this phone got it, ms since 1970.
  final int receivedAt;

  Level get levelKind => Level.parse(level);

  DateTime get time => DateTime.fromMillisecondsSinceEpoch(at > 0 ? at : receivedAt);

  Map<String, dynamic> toJson() => {
    'id': id,
    'ntfy_id': ntfyId,
    'at': at,
    'server_id': serverId,
    'server': server,
    'metric': metric,
    'level': level,
    'title': title,
    'body': body,
    if (value != null) 'value': value,
    if (limit != null) 'limit': limit,
    'from': from,
    'received_at': receivedAt,
  };
}

/// What the file holds.
class AlertsData {
  const AlertsData(this.alerts, this.lastNtfyId);

  static const empty = AlertsData([], null);

  /// Newest first.
  final List<StoredAlert> alerts;

  /// The last ntfy message seen, alert or not.
  final String? lastNtfyId;
}

class AlertsStore {
  AlertsStore(this.file, {this.cap = 500});

  final File file;
  final int cap;

  Future<AlertsData> load() async {
    try {
      final json = jsonDecode(await file.readAsString());
      if (json is! Map<String, dynamic>) return AlertsData.empty;
      final list = json['alerts'];
      final alerts = <StoredAlert>[
        if (list is List)
          for (final item in list)
            if (item is Map<String, dynamic>) StoredAlert.fromJson(item),
      ];
      final last = json['last_ntfy_id'];
      return AlertsData(alerts, last is String && last.isNotEmpty ? last : null);
    } on FileSystemException {
      return AlertsData.empty;
    } on FormatException {
      return AlertsData.empty;
    }
  }

  /// Adds the alerts not kept yet, and notes the last ntfy message seen.
  /// Returns those that were new: neither kept already, nor the same news
  /// as one kept ([isRepeat]).
  Future<List<StoredAlert>> add(
    List<StoredAlert> incoming, {
    String? lastNtfyId,
  }) async {
    final data = await load();
    final known = {for (final alert in data.alerts) alert.id};
    final kept = [...data.alerts];
    final fresh = <StoredAlert>[];
    for (final alert in incoming) {
      if (alert.id.isNotEmpty && !known.add(alert.id)) continue;
      if (isRepeat(alert, kept)) continue;
      fresh.add(alert);
      kept.add(alert);
    }
    final last = lastNtfyId ?? data.lastNtfyId;
    if (fresh.isEmpty && last == data.lastNtfyId) return fresh;
    final all = [...data.alerts, ...fresh]
      ..sort((a, b) => b.time.compareTo(a.time));
    await _write(all.take(cap).toList(), last);
    return fresh;
  }

  Future<void> clear() async {
    try {
      await file.delete();
    } on FileSystemException {
      // Already gone.
    }
  }

  Future<void> _write(List<StoredAlert> alerts, String? lastNtfyId) async {
    await file.parent.create(recursive: true);
    final suffix = Random().nextInt(1 << 32).toRadixString(16);
    final temporary = File('${file.path}.$suffix.tmp');
    await temporary.writeAsString(
      jsonEncode({
        'last_ntfy_id': lastNtfyId,
        'alerts': [for (final alert in alerts) alert.toJson()],
      }),
      flush: true,
    );
    await temporary.rename(file.path);
  }
}

/// Two senders can tell of the same thing: the computer watching a server,
/// and the server's own collector when the computer stopped watching just
/// then. Within this, the same level of the same figure of the same server
/// is the same news.
const repeatWithin = Duration(minutes: 10);

/// Whether `alert` only repeats the latest one of `kept` about the same
/// figure of the same server: same level, within [repeatWithin]. A change
/// of level in between (critical, back to normal, critical again) makes it
/// news again.
bool isRepeat(StoredAlert alert, List<StoredAlert> kept) {
  if (alert.serverId.isEmpty || alert.metric.isEmpty || alert.metric == 'test') {
    return false;
  }
  StoredAlert? latest;
  for (final other in kept) {
    if (other.serverId != alert.serverId || other.metric != alert.metric) continue;
    // The latest before (or about when) this one happened.
    if (other.at > alert.at + repeatWithin.inMilliseconds) continue;
    if (latest == null || other.at > latest.at) latest = other;
  }
  return latest != null &&
      latest.level == alert.level &&
      (alert.at - latest.at).abs() <= repeatWithin.inMilliseconds;
}

/// How a watched server is doing, from the alerts received about it.
enum ServerState { critical, warning, ok, unknown }

/// The state of a server: the worst of the latest level of each of its
/// measures (a disk back to normal no longer counts, another still full
/// does); unknown when no alert came about it.
ServerState stateOf(String serverId, List<StoredAlert> alerts) {
  final latest = <String, StoredAlert>{};
  for (final alert in alerts) {
    if (alert.serverId != serverId || alert.metric == 'test') continue;
    final kept = latest[alert.metric];
    if (kept == null || alert.time.isAfter(kept.time)) latest[alert.metric] = alert;
  }
  if (latest.isEmpty) return ServerState.unknown;
  final worst = latest.values
      .map((alert) => alert.levelKind)
      .reduce((a, b) => a.severity >= b.severity ? a : b);
  return switch (worst) {
    Level.critical => ServerState.critical,
    Level.warning => ServerState.warning,
    _ => ServerState.ok,
  };
}
