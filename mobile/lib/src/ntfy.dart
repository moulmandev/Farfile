// Talking to the ntfy server the alerts come through: one request for what
// came while away ([poll]), or a stream kept open to get them as they come
// ([AlertListener]).
//
// ntfy answers both with JSON, one message per line
// (https://docs.ntfy.sh/subscribe/api/). The lines are handed to the Rust
// side as they are, which opens the alerts sealed with the pairing's key
// and ignores anything else.

import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'bridge.dart';

/// The URL of the stream, resuming after the last message seen.
Uri streamUri(PushTarget target, String? since) => Uri.parse(
  since == null ? target.streamUrl : '${target.streamUrl}?since=$since',
);

/// The URL of a poll: after the last message seen, or the last 12 hours.
Uri pollUri(PushTarget target, String? since) =>
    Uri.parse('${target.pollUrl}&since=${since ?? '12h'}');

/// The id of a line when it is a message (an alert or not), null for the
/// other events (`open`, `keepalive`).
String? messageId(String line) {
  try {
    final json = jsonDecode(line);
    if (json is Map<String, dynamic> &&
        json['event'] == 'message' &&
        json['id'] is String) {
      return json['id'] as String;
    }
  } on FormatException {
    // Not JSON: not a message.
  }
  return null;
}

/// Opens an HTTP response as a stream of lines.
abstract class LineSource {
  /// Fails when the server cannot be reached or does not answer 200.
  Future<Stream<String>> open(Uri url);
}

class HttpLineSource implements LineSource {
  HttpLineSource({HttpClient? client})
    : _client = client ?? (HttpClient()..connectionTimeout = const Duration(seconds: 20));

  final HttpClient _client;

  @override
  Future<Stream<String>> open(Uri url) async {
    final request = await _client.getUrl(url);
    request.headers.set(HttpHeaders.userAgentHeader, 'Farfile-mobile');
    final response = await request.close();
    if (response.statusCode != HttpStatus.ok) {
      await response.drain<void>();
      throw HttpException('HTTP ${response.statusCode}', uri: url);
    }
    return response.transform(utf8.decoder).transform(const LineSplitter());
  }

  void close() => _client.close(force: true);
}

/// What a poll brought.
class PollResult {
  const PollResult(this.alerts, this.lastId);

  final List<AlertView> alerts;

  /// The last message seen, null when none came.
  final String? lastId;
}

/// Asks for what came after `since` (or in the last 12 hours).
Future<PollResult> poll({
  required LineSource source,
  required PushTarget target,
  required String? since,
  required AlertView? Function(String line) decode,
  Duration timeout = const Duration(seconds: 30),
}) async {
  final lines = await (await source.open(pollUri(target, since)))
      .toList()
      .timeout(timeout);
  final alerts = <AlertView>[];
  String? lastId;
  for (final line in lines) {
    final id = messageId(line);
    if (id == null) continue;
    lastId = id;
    final alert = decode(line);
    if (alert != null) alerts.add(alert);
  }
  return PollResult(alerts, lastId);
}

/// The wait before trying again: 1 s, then twice as long after each failure,
/// up to a minute.
class Backoff {
  Backoff({
    this.first = const Duration(seconds: 1),
    this.max = const Duration(seconds: 60),
  });

  final Duration first;
  final Duration max;
  Duration? _last;

  Duration next() {
    final last = _last;
    final next = last == null ? first : last * 2;
    _last = next > max ? max : next;
    return _last!;
  }

  void reset() => _last = null;
}

enum ListenerStatus { stopped, connecting, connected, waiting }

/// Keeps the stream of the topic open, and comes back after every cut,
/// asking for what was missed meanwhile.
class AlertListener {
  AlertListener({
    required this.source,
    required this.target,
    required this.decode,
    required this.onMessage,
    this.lastId,
    this.idleTimeout = const Duration(seconds: 150),
    Backoff? backoff,
    Future<void> Function(Duration)? sleep,
  }) : backoff = backoff ?? Backoff(),
       _sleep = sleep ?? _defaultSleep;

  final LineSource source;
  final PushTarget target;
  final AlertView? Function(String line) decode;

  /// Called for every message: the alert it holds (null when it holds none
  /// of this pairing) and its id, to resume after it.
  final Future<void> Function(AlertView? alert, String id) onMessage;

  /// ntfy sends a keepalive every 45 s: this long without a line means the
  /// connection died without saying so (a phone changing networks).
  final Duration idleTimeout;
  final Backoff backoff;
  final Future<void> Function(Duration) _sleep;

  /// The last message seen.
  String? lastId;

  final status = StreamController<ListenerStatus>.broadcast();
  ListenerStatus _status = ListenerStatus.stopped;
  ListenerStatus get currentStatus => _status;

  bool _running = false;
  StreamSubscription<String>? _subscription;
  Completer<void>? _done;
  Completer<void>? _wake;
  Future<void>? _loop;

  bool get running => _running;

  void start() {
    if (_running) return;
    _running = true;
    _loop = _run();
  }

  Future<void> stop() async {
    _running = false;
    // Not awaited: the cancellation is immediate, and the future it returns
    // may never complete for a stream that ended already (`Stream.timeout`).
    unawaited(_subscription?.cancel());
    _subscription = null;
    if (!(_done?.isCompleted ?? true)) _done!.complete();
    if (!(_wake?.isCompleted ?? true)) _wake!.complete();
    await _loop;
    _set(ListenerStatus.stopped);
  }

  /// Ends a wait between two attempts: the network came back, say.
  void retryNow() {
    backoff.reset();
    if (!(_wake?.isCompleted ?? true)) _wake!.complete();
  }

  void _set(ListenerStatus value) {
    _status = value;
    if (!status.isClosed) status.add(value);
  }

  Future<void> _run() async {
    while (_running) {
      _set(ListenerStatus.connecting);
      try {
        final lines = await source.open(streamUri(target, lastId));
        if (!_running) break;
        _set(ListenerStatus.connected);
        await _read(lines);
      } catch (_) {
        // Out of reach, refused, or cut: try again after a while.
      }
      if (!_running) break;
      _set(ListenerStatus.waiting);
      final wake = _wake = Completer<void>();
      await Future.any([_sleep(backoff.next()), wake.future]);
    }
  }

  Future<void> _read(Stream<String> lines) {
    final done = _done = Completer<void>();
    var first = true;
    _subscription = lines.timeout(idleTimeout).listen(
      (line) async {
        if (first) {
          // Connected and talking: the next cut starts over from 1 s.
          first = false;
          backoff.reset();
        }
        final id = messageId(line);
        if (id == null) return;
        lastId = id;
        _subscription?.pause();
        try {
          await onMessage(decode(line), id);
        } finally {
          _subscription?.resume();
        }
      },
      onError: (Object _) {
        _subscription = null;
        if (!done.isCompleted) done.complete();
      },
      onDone: () {
        _subscription = null;
        if (!done.isCompleted) done.complete();
      },
      cancelOnError: true,
    );
    return done.future;
  }

  static Future<void> _defaultSleep(Duration duration) =>
      Future<void>.delayed(duration);
}
