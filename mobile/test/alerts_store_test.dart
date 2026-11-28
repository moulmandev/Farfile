import 'dart:io';

import 'package:farfile/src/alerts_store.dart';
import 'package:flutter_test/flutter_test.dart';

StoredAlert alert(
  String id, {
  int at = 1000,
  String serverId = 'p1',
  String metric = 'disk:/',
  String level = 'critical',
}) => StoredAlert(
  id: id,
  ntfyId: 'n$id',
  at: at,
  serverId: serverId,
  server: 'LordsHelper',
  metric: metric,
  level: level,
  title: 't',
  body: 'b',
  value: 96.5,
  from: 'THEO-PC',
  receivedAt: at + 1,
);

void main() {
  late Directory dir;
  late AlertsStore store;

  setUp(() async {
    dir = await Directory.systemTemp.createTemp('farfile-alerts');
    store = AlertsStore(File('${dir.path}/alerts.json'), cap: 5);
  });

  tearDown(() => dir.delete(recursive: true));

  test('starts empty, without a file', () async {
    final data = await store.load();
    expect(data.alerts, isEmpty);
    expect(data.lastNtfyId, isNull);
  });

  test('keeps each alert once, newest first, and the last message id', () async {
    final fresh = await store.add([alert('a', at: 1), alert('b', at: 3)], lastNtfyId: 'n1');
    expect(fresh.map((a) => a.id), ['a', 'b']);
    final again = await store.add([alert('b', at: 3), alert('c', at: 2)], lastNtfyId: 'n2');
    expect(again.map((a) => a.id), ['c'], reason: 'b was kept already');

    final data = await store.load();
    expect(data.alerts.map((a) => a.id), ['b', 'c', 'a']);
    expect(data.lastNtfyId, 'n2');
    expect(data.alerts.first.value, 96.5);
    expect(data.alerts.first.levelKind, Level.critical);
  });

  test('a message without an alert still moves the last id', () async {
    await store.add([alert('a')], lastNtfyId: 'n1');
    expect(await store.add(const [], lastNtfyId: 'n9'), isEmpty);
    expect((await store.load()).lastNtfyId, 'n9');
  });

  test('keeps only the newest when full', () async {
    await store.add([for (var i = 0; i < 8; i++) alert('$i', at: i)]);
    final data = await store.load();
    expect(data.alerts.map((a) => a.id), ['7', '6', '5', '4', '3']);
  });

  test('a damaged file counts as empty and is replaced', () async {
    await store.file.writeAsString('{not json');
    expect((await store.load()).alerts, isEmpty);
    await store.add([alert('a')]);
    expect((await store.load()).alerts.single.id, 'a');
    await store.clear();
    expect(await store.file.exists(), isFalse);
    await store.clear();
  });

  test('a server is as bad as the latest level of its worst measure', () {
    expect(stateOf('p1', const []), ServerState.unknown);
    final alerts = [
      alert('1', at: 1, metric: 'disk:/', level: 'critical'),
      alert('2', at: 2, metric: 'cpu', level: 'warning'),
      alert('3', at: 3, metric: 'disk:/', level: 'ok'),
      alert('4', at: 4, serverId: 'p2', level: 'critical'),
      alert('5', at: 5, metric: 'test', level: 'info'),
    ];
    expect(stateOf('p1', alerts), ServerState.warning, reason: 'the disk is back, the processor is not');
    expect(stateOf('p2', alerts), ServerState.critical);
    expect(stateOf('p1', [alert('6', metric: 'cpu', level: 'ok')]), ServerState.ok);
    expect(stateOf('p3', alerts), ServerState.unknown);
  });
}
