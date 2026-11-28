// The phone's dashboard: each watched server read over SSH every few
// seconds, while a screen shows it and the app is in front; nothing
// otherwise. The Rust side keeps one session per server between readings
// (and compares two readings for the processor and the network); the
// sessions close when the app leaves the front, or after a minute unused.

import 'dart:async';

import 'package:flutter/foundation.dart';

import 'bridge.dart';
import 'engine.dart';

/// Between two readings while the dashboard shows.
const readEvery = Duration(seconds: 5);

/// What a card's curve covers.
const cardRange = 1800;

/// A reading that failed on the phone's side (the Rust side reports the
/// server's own failures itself).
ServerReading failedReading(String id, String kind, String message) => ServerReading(
  id: id,
  state: 'error',
  errorKind: kind,
  error: message,
  expectedKey: '',
  seenKey: '',
  host: '',
  system: '',
  uptimeSeconds: null,
  cpu: null,
  memory: null,
  memoryUsed: null,
  memoryTotal: null,
  swap: null,
  swapUsed: null,
  swapTotal: null,
  load: null,
  loadAverage: Float64List(0),
  cores: null,
  disks: const [],
  receivedPerSecond: null,
  sentPerSecond: null,
  at: DateTime.now().millisecondsSinceEpoch,
);

class DashboardController extends ChangeNotifier {
  DashboardController({required this.engine, this.every = readEvery});

  final Engine engine;
  final Duration every;

  /// The last reading of each server, by connection id.
  final readings = <String, ServerReading>{};

  /// What each server's charts draw, by connection id: over [rangeOf].
  final histories = <String, ServerHistory>{};

  /// The range a server's page asks for, by connection id; the cards
  /// draw [cardRange].
  final _ranges = <String, int>{};
  final _busy = <String>{};

  String? _code;
  List<String> Function() _ids = () => const [];
  int _viewers = 0;
  bool _foreground = true;
  Timer? _timer;
  bool _disposed = false;

  /// Reading every [every].
  bool get running => _timer != null;

  /// A first reading of `id` is under way.
  bool waiting(String id) => _busy.contains(id) && !readings.containsKey(id);

  /// A screen shows the servers of `ids`, with the pairing `code`.
  void show(String code, List<String> Function() ids) {
    _code = code;
    _ids = ids;
    _viewers++;
    _update();
  }

  /// A screen that showed them is gone.
  void hide() {
    if (_viewers > 0) _viewers--;
    _update();
  }

  /// The app came in front, or left it: the sessions go with it.
  set foreground(bool value) {
    if (value == _foreground) return;
    _foreground = value;
    _update();
    if (!value) unawaited(_close());
  }

  /// The phone was unpaired: nothing of the last pairing stays.
  Future<void> forget() async {
    _code = null;
    readings.clear();
    histories.clear();
    _ranges.clear();
    try {
      await engine.bridge.forgetHistory();
    } catch (_) {
      // Nothing kept.
    }
    _update();
    await _close();
    if (!_disposed) notifyListeners();
  }

  /// The range of a server's charts, in seconds.
  int rangeOf(String id) => _ranges[id] ?? cardRange;

  /// A server's page asks for another range (none: back to the cards').
  /// Called while pages are built and closed: listeners hear of it once
  /// the new history is there, never at once.
  Future<void> setRange(String id, int? seconds) async {
    if (seconds == null) {
      _ranges.remove(id);
    } else {
      _ranges[id] = seconds;
    }
    await _history(id);
  }

  Future<void> _history(String id) async {
    try {
      histories[id] = await engine.bridge.serverHistory(id, rangeOf(id));
    } catch (_) {
      // The curves stay as they were; the next reading tries again.
    }
    _changed();
  }

  void _update() {
    final on = _viewers > 0 && _foreground && _code != null;
    if (on && _timer == null) {
      _timer = Timer.periodic(every, (_) => unawaited(refresh()));
      unawaited(refresh());
    } else if (!on && _timer != null) {
      _timer!.cancel();
      _timer = null;
    }
  }

  Future<void> _close() async {
    try {
      await engine.bridge.closeDashboard();
    } catch (_) {
      // Nothing open.
    }
  }

  /// Reads every server shown now; a server still being read is left to
  /// that reading.
  Future<void> refresh() async {
    final code = _code;
    if (code == null) return;
    await Future.wait([
      for (final id in _ids())
        if (!_busy.contains(id)) _read(code, id),
    ]);
  }

  Future<void> _read(String code, String id) async {
    _busy.add(id);
    if (!readings.containsKey(id)) _changed();
    try {
      final reading = await engine.bridge.readServer(code, engine.dataDir.path, id);
      readings[id] = reading;
      if (reading.state == 'ok') await _history(id);
    } catch (error) {
      readings[id] = failedReading(id, 'other', describeError(error));
    } finally {
      _busy.remove(id);
      _changed();
    }
  }

  /// Trusts the key the server `id` now shows, and reads it again.
  Future<void> trust(String id, String fingerprint) async {
    final code = _code;
    if (code == null) return;
    await engine.bridge.trustHostKey(
      code: code,
      dataDir: engine.dataDir.path,
      id: id,
      fingerprint: fingerprint,
    );
    readings.remove(id);
    await _read(code, id);
  }

  void _changed() {
    if (!_disposed) notifyListeners();
  }

  @override
  void dispose() {
    _disposed = true;
    _timer?.cancel();
    _timer = null;
    super.dispose();
  }
}
