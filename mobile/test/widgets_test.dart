import 'dart:typed_data';

import 'package:farfile/l10n/app_localizations.dart';
import 'package:farfile/src/alerts_store.dart';
import 'package:farfile/src/bridge.dart';
import 'package:farfile/src/dashboard.dart';
import 'package:farfile/src/ui/alerts_view.dart';
import 'package:farfile/src/ui/app.dart';
import 'package:farfile/src/ui/charts.dart';
import 'package:farfile/src/ui/dashboard_view.dart';
import 'package:flutter/material.dart';
import 'package:flutter_localizations/flutter_localizations.dart';
import 'package:flutter_test/flutter_test.dart';

import 'fakes.dart';

/// Lets real file work (the controller's) finish, then draws. Each step
/// of it needs a slice of real time and a frame to go on, hence the loop.
Future<void> settle(WidgetTester tester, {bool Function()? until}) async {
  for (var i = 0; i < 60; i++) {
    await tester.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 10)));
    await tester.pump();
    if (until != null && until()) break;
  }
  await tester.pump(const Duration(milliseconds: 400));
}

Future<Harness> start(WidgetTester tester, {String? code}) async {
  final h = (await tester.runAsync(() => Harness.create(code: code)))!;
  await tester.runAsync(() => h.controller.load());
  await tester.pumpWidget(FarfileApp(controller: h.controller));
  await settle(tester);
  addTearDown(() async {
    await tester.runAsync(() => h.controller.background.disable());
    await tester.runAsync(h.dispose);
  });
  return h;
}

StoredAlert stored(String id, String level, {int minutesAgo = 5}) {
  final at = DateTime.now().subtract(Duration(minutes: minutesAgo)).millisecondsSinceEpoch;
  return StoredAlert(
    id: id,
    ntfyId: 'n$id',
    at: at,
    serverId: 'p1',
    server: 'LordsHelper',
    metric: 'disk:/',
    level: level,
    title: 'LordsHelper: disk /',
    body: 'Threshold 95 %',
    from: 'THEO-PC',
    receivedAt: at,
  );
}

void main() {
  testWidgets('a pasted code is shown, confirmed, and pairs', (tester) async {
    final h = await start(tester);
    expect(find.text('Pair with a computer'), findsOneWidget);

    await tester.tap(find.text('Paste a code'));
    await tester.pump();
    await tester.enterText(find.byKey(const Key('pairing-code')), 'hello');
    await tester.tap(find.text('Read the code'));
    await tester.pump();
    expect(find.textContaining('This code is not valid: not a pairing code'), findsOneWidget);

    await tester.enterText(find.byKey(const Key('pairing-code')), goodCode);
    await tester.tap(find.text('Read the code'));
    await tester.pumpAndSettle();
    expect(find.text('Pair this phone?'), findsOneWidget);
    expect(find.text('THEO-PC'), findsOneWidget);
    expect(find.text('Yes, through https://ntfy.example'), findsOneWidget);

    await tester.tap(find.text('Pair'));
    await settle(tester);
    expect(await tester.runAsync(h.secrets.readCode), goodCode);
    expect(h.bridge.syncs, 1);
    expect(h.background.enabled, isTrue, reason: 'background alerts are on by default');
    // The home screen, on the alerts.
    expect(find.byType(NavigationBar), findsOneWidget);
    expect(find.text('No alerts received'), findsOneWidget);

    await tester.tap(find.text('Connections').last);
    await settle(tester);
    expect(find.text('LordsHelper'), findsOneWidget);
    expect(find.text('SFTP · theo@lords.example.com:2222'), findsOneWidget);
    expect(find.text('No folder'), findsOneWidget);
  });

  testWidgets('a code from a link opens its confirmation', (tester) async {
    final h = await start(tester);
    h.controller.pendingCode.value = goodCode;
    await tester.pumpAndSettle();
    expect(find.text('Pair this phone?'), findsOneWidget);
    await tester.tap(find.text('Cancel'));
    await tester.pumpAndSettle();
    expect(h.controller.paired, isFalse);
  });

  testWidgets('alerts tell their level in words, newest first', (tester) async {
    await tester.pumpWidget(
      MaterialApp(
        locale: const Locale('fr'),
        localizationsDelegates: const [
          AppLocalizations.delegate,
          GlobalMaterialLocalizations.delegate,
          GlobalWidgetsLocalizations.delegate,
          GlobalCupertinoLocalizations.delegate,
        ],
        supportedLocales: AppLocalizations.supportedLocales,
        home: Scaffold(
          body: AlertsList(
            alerts: [stored('a', 'critical'), stored('b', 'ok', minutesAgo: 90)],
            empty: const Text('empty'),
          ),
        ),
      ),
    );
    expect(find.textContaining('Critique'), findsOneWidget);
    expect(find.textContaining('Rétabli'), findsOneWidget);
    expect(find.textContaining('il y a 5 min'), findsOneWidget);
    expect(find.textContaining('il y a 1 h'), findsOneWidget);
    expect(find.text('Vu par THEO-PC'), findsNWidgets(2));
    final tiles = tester.widgetList<AlertTile>(find.byType(AlertTile)).toList();
    expect(tiles.map((t) => t.alert.id), ['a', 'b']);
  });

  testWidgets('the dashboard reads each server live, its levels in words', (tester) async {
    final h = await start(tester, code: goodCode);
    await tester.runAsync(() async {
      await h.engine.sync(goodCode);
      await h.engine.alerts.add([stored('a', 'warning')]);
    });
    await tester.runAsync(() => h.controller.sync());
    await settle(tester);
    expect(find.text('Threshold 95 %'), findsOneWidget, reason: 'on the alerts tab');
    expect(h.controller.dashboard.running, isFalse, reason: 'nothing is read off screen');

    await tester.tap(find.text('Servers').last);
    await settle(tester);
    expect(h.bridge.reads, contains('p1'));
    expect(h.controller.dashboard.running, isTrue);
    final card = find.byKey(const Key('server-p1'));
    expect(find.descendant(of: card, matching: find.text('LordsHelper')), findsOneWidget);
    expect(find.descendant(of: card, matching: find.text('Processor')), findsOneWidget);
    expect(find.descendant(of: card, matching: find.text('23%')), findsOneWidget);
    expect(find.descendant(of: card, matching: find.text('52%')), findsOneWidget);
    expect(find.descendant(of: card, matching: find.text('Disk /')), findsOneWidget);
    expect(find.descendant(of: card, matching: find.text('0.42 per core')), findsOneWidget);
    expect(find.descendant(of: card, matching: find.text('Up for 3 d 4 h')), findsOneWidget);
    // The full disk is critical, and so is the server: said in words on
    // its ring and at the top; the figures within limits say nothing.
    expect(find.descendant(of: card, matching: find.text('Critical')), findsNWidgets(2));
    expect(find.descendant(of: card, matching: find.text('OK')), findsNothing);
    // The processor's half hour, under the card.
    expect(find.descendant(of: card, matching: find.text('Processor · 30 min')), findsOneWidget);
    expect(find.descendant(of: card, matching: find.byType(Sparkline)), findsOneWidget);
    expect(h.bridge.historyAsks['p1'], everyElement(1800));

    // Read again every few seconds while shown.
    final before = h.bridge.reads.length;
    await tester.pump(const Duration(seconds: 6));
    await settle(tester);
    expect(h.bridge.reads.length, greaterThan(before));

    await tester.tap(card);
    await settle(tester);
    // Its page, top to bottom: the rings, the charts over the range chosen,
    // the system, the disks, the last alerts.
    final page = find.descendant(of: find.byType(ServerDetailScreen), matching: find.byType(Scrollable)).first;
    Future<void> reach(Finder finder) => tester.scrollUntilVisible(finder, 200, scrollable: page);
    expect(find.byKey(const Key('chart-Processor')), findsOneWidget);
    expect(find.text('52% · 4 GB of 8 GB'), findsOneWidget, reason: 'in full on its page');
    await tester.tap(find.text('6 h'));
    await settle(tester);
    expect(h.bridge.historyAsks['p1']!.last, 6 * 3600);
    await reach(find.byKey(const Key('chart-Network')));
    expect(find.text('↓ 2 KB/s · ↑ 512 B/s'), findsOneWidget);
    expect(find.text('received'), findsOneWidget, reason: 'two series: a legend');
    await reach(find.text('Debian GNU/Linux 13 (trixie)'));
    await reach(find.byKey(const Key('disk-/data')));
    expect(find.text('Disks'), findsOneWidget);
    await reach(find.text('Latest alerts'));
    expect(find.text('Latest alerts'), findsOneWidget);
    await tester.pageBack();
    await settle(tester);
    // The page is gone once its closing animation is over.
    await tester.pump(const Duration(seconds: 1));
    // Back to the card's half hour.
    expect(h.controller.dashboard.rangeOf('p1'), 1800);

    // Leaving the tab stops the readings.
    await tester.tap(find.text('Alerts').last);
    await settle(tester);
    expect(h.controller.dashboard.running, isFalse);
  });

  testWidgets('a server that cannot be read says why; a new key is trusted after a look', (tester) async {
    final h = await start(tester, code: goodCode);
    h.bridge.connectionList = [
      ...h.bridge.connectionList,
      const Connection(
        id: 'p2',
        title: 'Bastion behind',
        protocol: 'sftp',
        host: 'inner.example.com',
        port: 22,
        user: 'theo',
        region: '',
        initialPath: '',
        folder: '',
        favorite: false,
        color: '',
        tags: [],
        hasSecret: true,
        watched: true,
      ),
    ];
    h.bridge.readingsById['p1'] = ServerReading(
      id: 'p1',
      state: 'error',
      errorKind: 'host_key',
      error: '',
      expectedKey: 'SHA256:old',
      seenKey: 'SHA256:new',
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
      at: 0,
    );
    h.bridge.readingsById['p2'] = failedReading('p2', 'jump', '');
    await tester.runAsync(() => h.controller.sync());
    await tester.tap(find.text('Servers').last);
    await settle(tester);

    expect(find.text('Goes through a jump host: not yet possible from the phone'), findsOneWidget);
    expect(find.text("The server's key changed"), findsOneWidget);
    await tester.tap(find.text('Check…'));
    await tester.pumpAndSettle();
    expect(find.text('SHA256:old'), findsOneWidget);
    expect(find.text('SHA256:new'), findsOneWidget);
    await tester.tap(find.text('Trust the new key'));
    await settle(tester);
    expect(h.bridge.trusted, {'p1': 'SHA256:new'});
    expect(find.descendant(of: find.byKey(const Key('server-p1')), matching: find.text('Processor')), findsOneWidget);
  });

  testWidgets('the settings synchronise, test, and unpair after asking', (tester) async {
    final h = await start(tester, code: goodCode);
    await tester.tap(find.byTooltip('Settings'));
    await tester.pumpAndSettle();
    expect(find.text('THEO-PC'), findsOneWidget);
    expect(find.text('0123456789abcdef'), findsOneWidget);

    await tester.tap(find.text('Sync now'));
    await settle(tester);
    expect(h.bridge.syncs, greaterThanOrEqualTo(1));
    expect(find.textContaining('3 changes received'), findsOneWidget);
    expect(find.text('Test phone (This phone)'), findsOneWidget);

    await tester.scrollUntilVisible(find.text('Send a test alert'), 200);
    await tester.tap(find.text('Send a test alert'));
    await settle(tester);
    expect(h.bridge.sentTests, ['Test alert']);
    expect(find.text('Test alert sent'), findsOneWidget);

    await tester.scrollUntilVisible(find.text('Unpair this phone'), 200);
    await tester.tap(find.text('Unpair this phone'));
    await tester.pumpAndSettle();
    expect(find.text('Unpair this phone?'), findsOneWidget);
    await tester.tap(find.text('Cancel'));
    await tester.pumpAndSettle();
    expect(h.controller.paired, isTrue);

    await tester.tap(find.text('Unpair this phone'));
    await tester.pumpAndSettle();
    await tester.tap(find.text('Unpair'));
    await settle(tester);
    expect(h.controller.paired, isFalse);
    expect(h.bridge.forgotten, isTrue);
    await settle(tester, until: () => find.text('Pair with a computer').evaluate().isNotEmpty);
    expect(find.text('Pair with a computer'), findsOneWidget);
  });

  testWidgets('turning the background alerts off stops the service', (tester) async {
    final h = await start(tester, code: goodCode);
    expect(h.background.enabled, isTrue);
    await tester.tap(find.byTooltip('Settings'));
    await tester.pumpAndSettle();
    await tester.scrollUntilVisible(find.text('Receive alerts in the background'), 200);
    await tester.tap(find.text('Receive alerts in the background'));
    await settle(tester);
    expect(h.background.enabled, isFalse);
    expect(h.controller.prefs.backgroundAlerts, isFalse);
    // The app now listens itself while open: stop it, and let its last
    // wait run out.
    // (Not inside runAsync: the listener's loop lives in the test's clock.)
    final closed = h.controller.close();
    await tester.pump(const Duration(minutes: 2));
    await closed;
  });
}
