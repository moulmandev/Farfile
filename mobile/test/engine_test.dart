import 'package:farfile/src/bridge.dart';
import 'package:farfile/src/notifier.dart';
import 'package:flutter_test/flutter_test.dart';

import 'fakes.dart';

void main() {
  late Harness h;

  setUp(() async => h = await Harness.create(code: goodCode));
  tearDown(() => h.dispose());

  AlertView view(String id, String ntfyId) =>
      h.bridge.readStreamLine(goodCode, messageLine(ntfyId, alert: alertJson(id)))!;

  test('an alert is kept and shown once', () async {
    final text = textForSystem();
    final first = await h.engine.receive(view('a', 'n1'), 'n1', notify: true, text: text);
    expect(first?.id, 'a');
    expect(await h.engine.receive(view('a', 'n2'), 'n2', notify: true, text: text), isNull);
    await h.engine.receive(null, 'n3', notify: true, text: text);
    expect(h.notifier.shown.map((a) => a.id), ['a']);
    final data = await h.engine.alerts.load();
    expect(data.alerts.single.id, 'a');
    expect(data.lastNtfyId, 'n3');
  });

  test('a poll asks after the last message and notifies what is new', () async {
    await h.engine.receive(view('a', 'n1'), 'n1', notify: false);
    h.lines.pollLines = [
      messageLine('n1', alert: alertJson('a')),
      messageLine('n2', alert: alertJson('b', level: 'warning')),
    ];
    final fresh = await h.engine.poll(goodCode, notify: true, text: textForSystem());
    expect(fresh.map((a) => a.id), ['b']);
    expect(h.notifier.shown.map((a) => a.id), ['b']);
    expect(h.lines.opened.last.queryParameters['since'], 'n1');
    expect((await h.engine.alerts.load()).lastNtfyId, 'n2');
  });

  test('no poll when alerts are off', () async {
    h.bridge.push = null;
    expect(await h.engine.poll(goodCode, notify: true), isEmpty);
    expect(h.lines.opened, isEmpty);
  });

  test('a synchronisation notes how it went', () async {
    final report = await h.engine.sync(goodCode);
    expect(report.changed, 3);
    var prefs = await h.engine.prefs();
    expect(prefs.lastSyncChanged, 3);
    expect(prefs.lastSyncError, isNull);

    h.bridge.syncFails = true;
    await expectLater(h.engine.sync(goodCode), throwsA(anything));
    prefs = await h.engine.prefs();
    expect(prefs.lastSyncError, 'no connection');

    // Tried just now: not again by itself.
    final before = h.bridge.syncs;
    await h.engine.syncIfStale(goodCode);
    expect(h.bridge.syncs, before);
  });

  test('unpairing forgets everything', () async {
    await h.engine.receive(view('a', 'n1'), 'n1', notify: false);
    await h.engine.sync(goodCode);
    await h.engine.unpair();
    expect(await h.secrets.readCode(), isNull);
    expect(h.bridge.forgotten, isTrue);
    expect((await h.engine.alerts.load()).alerts, isEmpty);
    expect((await h.engine.prefs()).lastSyncAt, 0);
  });
}
