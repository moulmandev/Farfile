import 'package:farfile/l10n/app_localizations.dart';
import 'package:farfile/src/alert_text.dart';
import 'package:farfile/src/alerts_store.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';

/// An alert as a server's collector sends it: figures, no words.
StoredAlert fromServer(String metric, String level, {double? value, double? limit}) => StoredAlert(
  id: 'x',
  ntfyId: 'n',
  at: 1,
  serverId: 'p1',
  server: 'LordsHelper',
  metric: metric,
  level: level,
  title: '',
  body: '',
  value: value,
  limit: limit,
  from: 'server',
  receivedAt: 1,
);

void main() {
  final fr = lookupAppLocalizations(const Locale('fr'));
  final en = lookupAppLocalizations(const Locale('en'));

  test('a server alert is written on the phone, in its language', () {
    final disk = fromServer('disk:/', 'critical', value: 96.4, limit: 95);
    expect(alertTitle(disk), 'LordsHelper');
    expect(alertBody(disk, fr), 'disque / à 96 % · seuil : 95 %');
    expect(alertBody(disk, en), 'disk / at 96% · threshold: 95%');
    expect(alertBody(fromServer('memory', 'warning', value: 91), fr), 'mémoire à 91 %');
    expect(alertBody(fromServer('load', 'warning', value: 2.54), fr), 'charge de 2,5 par cœur');
    expect(alertBody(fromServer('load', 'warning', value: 2.54), en), 'load of 2.5 per core');
    expect(alertBody(fromServer('cpu', 'ok', value: 12), fr), 'processeur : retour à la normale');
    expect(alertBody(fromServer('offline', 'critical'), fr), 'ne répond plus');
    expect(alertBody(fromServer('something new', 'warning'), fr), '');
  });

  test("a computer's words are kept as they came", () {
    final fromPc = StoredAlert(
      id: 'y',
      ntfyId: 'n',
      at: 1,
      serverId: 'p1',
      server: 'LordsHelper',
      metric: 'disk:/',
      level: 'critical',
      title: 'LordsHelper : disque / à 96 %',
      body: 'Seuil critique : 95 %',
      from: 'THEO-PC',
      receivedAt: 1,
    );
    expect(alertTitle(fromPc), 'LordsHelper : disque / à 96 %');
    expect(alertBody(fromPc, en), 'Seuil critique : 95 %');
  });
}
