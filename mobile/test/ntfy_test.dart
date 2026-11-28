import 'dart:async';
import 'dart:io';

import 'package:farfile/src/bridge.dart';
import 'package:farfile/src/ntfy.dart';
import 'package:flutter_test/flutter_test.dart';

import 'fakes.dart';

void main() {
  final bridge = FakeBridge();
  AlertView? decode(String line) => bridge.readStreamLine(goodCode, line);

  test('urls resume after the last message', () {
    expect(streamUri(target, null).toString(), 'https://ntfy.example/fftest/json');
    expect(streamUri(target, 'abc').toString(), 'https://ntfy.example/fftest/json?since=abc');
    expect(pollUri(target, null).toString(), 'https://ntfy.example/fftest/json?poll=1&since=12h');
    expect(pollUri(target, 'abc').queryParameters['since'], 'abc');
  });

  test('only messages have an id', () {
    expect(messageId(messageLine('n1')), 'n1');
    expect(messageId(keepalive), isNull);
    expect(messageId('garbage'), isNull);
  });

  test('the wait doubles up to a minute, and starts over', () {
    final backoff = Backoff();
    final waits = [for (var i = 0; i < 9; i++) backoff.next().inSeconds];
    expect(waits, [1, 2, 4, 8, 16, 32, 60, 60, 60]);
    backoff.reset();
    expect(backoff.next(), const Duration(seconds: 1));
  });

  test('a poll keeps the alerts and the last message id', () async {
    final source = FakeLineSource()
      ..pollLines = [
        messageLine('n1', alert: alertJson('a')),
        keepalive,
        messageLine('n2'),
      ];
    final result = await poll(source: source, target: target, since: null, decode: decode);
    expect(result.alerts.map((a) => a.id), ['a']);
    expect(result.lastId, 'n2');
  });

  test('the listener comes back after every cut, from the last message', () async {
    final waits = <Duration>[];
    final received = <String>[];
    final live = StreamController<String>();
    final source = FakeLineSource([
      const SocketException('no network'),
      [messageLine('n1', alert: alertJson('a')), keepalive],
      const HttpException('HTTP 502'),
      live,
    ]);
    late AlertListener listener;
    listener = AlertListener(
      source: source,
      target: target,
      decode: decode,
      lastId: 'n0',
      sleep: (duration) async => waits.add(duration),
      onMessage: (alert, id) async {
        if (alert != null) received.add('${alert.id}@$id');
      },
    );
    listener.start();
    // Wait for the fourth connection, the one kept open.
    while (source.opened.length < 4) {
      await Future<void>.delayed(Duration.zero);
    }
    live.add(messageLine('n2', alert: alertJson('b')));
    while (received.length < 2) {
      await Future<void>.delayed(Duration.zero);
    }
    expect(received, ['a@n1', 'b@n2']);
    expect(source.opened.map((uri) => uri.queryParameters['since']), ['n0', 'n0', 'n1', 'n1']);
    // 1 s after the first failure; back to 1 s once a connection talked.
    expect(waits, [const Duration(seconds: 1), const Duration(seconds: 1), const Duration(seconds: 2)]);
    expect(listener.lastId, 'n2');
    expect(listener.currentStatus, ListenerStatus.connected);

    await listener.stop();
    expect(listener.running, isFalse);
    expect(listener.currentStatus, ListenerStatus.stopped);
    await live.close();
  });

  test('a silent connection is dropped and opened again', () async {
    final silent = StreamController<String>();
    final source = FakeLineSource([silent, [messageLine('n5')]]);
    final ids = <String>[];
    final listener = AlertListener(
      source: source,
      target: target,
      decode: decode,
      idleTimeout: const Duration(milliseconds: 20),
      // A real pause: an empty stream would otherwise spin on microtasks.
      sleep: (_) => Future<void>.delayed(const Duration(milliseconds: 1)),
      onMessage: (_, id) async => ids.add(id),
    )..start();
    while (ids.isEmpty) {
      await Future<void>.delayed(const Duration(milliseconds: 5));
    }
    expect(ids, ['n5']);
    expect(source.opened.length, greaterThanOrEqualTo(2));
    await listener.stop();
    await silent.close();
  });
}
