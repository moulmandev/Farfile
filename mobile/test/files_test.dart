// The file browser and the terminal, against the fake bridge.

import 'dart:convert';

import 'package:farfile/src/bridge.dart';
import 'package:farfile/src/remote_files.dart';
import 'package:farfile/src/ui/app.dart';
import 'package:farfile/src/ui/files_view.dart';
import 'package:farfile/src/ui/terminal_view.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';

import 'fakes.dart';

Future<void> settle(WidgetTester tester) async {
  for (var i = 0; i < 40; i++) {
    await tester.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 10)));
    await tester.pump();
  }
  await tester.pump(const Duration(milliseconds: 400));
}

/// The app, paired and synchronised, on the Connections tab.
Future<Harness> start(WidgetTester tester) async {
  final h = (await tester.runAsync(() => Harness.create(code: goodCode)))!;
  await tester.runAsync(() => h.controller.load());
  await tester.pumpWidget(FarfileApp(controller: h.controller));
  await settle(tester);
  addTearDown(() async {
    await tester.runAsync(() => h.controller.background.disable());
    await tester.runAsync(h.dispose);
  });
  await tester.runAsync(() => h.engine.sync(goodCode));
  await tester.runAsync(() => h.controller.sync());
  await settle(tester);
  await tester.tap(find.text('Connections').last);
  await settle(tester);
  return h;
}

void main() {
  testWidgets('a connection opens on its folder: folders first, in and back', (tester) async {
    final h = await start(tester);
    h.bridge.filesStartPath = '/var/www';
    h.bridge.remoteFiles['/var/www'] = [
      fileEntry('/var/www', 'logs', kind: 'folder'),
      fileEntry('/var/www', 'index.html', size: 2048, modified: 1764288000),
    ];
    h.bridge.remoteFiles['/var/www/logs'] = [fileEntry('/var/www/logs', 'access.log', size: 12)];

    await tester.tap(find.text('LordsHelper'));
    await settle(tester);
    expect(find.byType(FileBrowserScreen), findsOneWidget);
    expect(h.bridge.fileCalls, contains('list /var/www'));
    final tiles = find.descendant(of: find.byType(FileBrowserScreen), matching: find.byType(ListTile));
    final names = tester.widgetList<ListTile>(tiles).map((tile) => (tile.title as Text).data).toList();
    expect(names, ['logs', 'index.html'], reason: 'folders first, as the server sent them');
    expect(find.textContaining('2 KB'), findsOneWidget);
    expect(find.text('rw-r--r--', findRichText: true), findsNothing, reason: 'with the size and date on one line');
    expect(find.byKey(const Key('open-terminal')), findsOneWidget, reason: 'an SSH connection has a terminal');

    await tester.tap(find.text('logs'));
    await settle(tester);
    expect(find.text('access.log'), findsOneWidget);
    expect(find.widgetWithText(ActionChip, 'logs'), findsOneWidget, reason: 'the breadcrumb follows');

    // Back goes up a folder, then leaves.
    await tester.binding.handlePopRoute();
    await settle(tester);
    expect(find.text('index.html'), findsOneWidget);
    await tester.binding.handlePopRoute();
    await settle(tester);
    await tester.pump(const Duration(seconds: 1));
    expect(find.byType(FileBrowserScreen), findsNothing);
  });

  testWidgets('a file is renamed, deleted after asking, shared by link on S3', (tester) async {
    final h = await start(tester);
    h.bridge.filesStartPath = '/';
    h.bridge.remoteFiles['/'] = [fileEntry('/', 'cdn.example.com', kind: 'folder')];
    h.bridge.remoteFiles['/cdn.example.com'] = [fileEntry('/cdn.example.com', 'logo.png', size: 5000)];
    tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(SystemChannels.platform, (call) async => null);

    await tester.tap(find.text('Wasabi'));
    await settle(tester);
    expect(find.widgetWithText(ActionChip, 'Buckets'), findsOneWidget);
    expect(find.byKey(const Key('open-terminal')), findsNothing);
    await tester.tap(find.text('cdn.example.com'));
    await settle(tester);

    await tester.longPress(find.text('logo.png'));
    await settle(tester);
    await tester.tap(find.text('Copy a sharing link'));
    await settle(tester);
    expect(h.bridge.fileCalls, contains('link /cdn.example.com/logo.png 604800'));
    expect(find.text('Link copied, valid for 7 days'), findsOneWidget);

    await tester.longPress(find.text('logo.png'));
    await settle(tester);
    await tester.tap(find.text('Rename'));
    await settle(tester);
    await tester.enterText(find.byKey(const Key('name-field')), 'brand.png');
    await tester.tap(find.widgetWithText(FilledButton, 'Rename'));
    await settle(tester);
    expect(h.bridge.fileCalls, contains('rename /cdn.example.com/logo.png /cdn.example.com/brand.png'));

    await tester.longPress(find.text('logo.png'));
    await settle(tester);
    await tester.tap(find.text('Delete'));
    await settle(tester);
    expect(find.text('Delete “logo.png”?'), findsOneWidget);
    expect(find.text('The file will be deleted from the server.'), findsOneWidget);
    await tester.tap(find.widgetWithText(FilledButton, 'Delete'));
    await settle(tester);
    expect(h.bridge.fileCalls, contains('delete /cdn.example.com/logo.png file'));
    expect(find.text('logo.png'), findsNothing);
  });

  testWidgets('a small text file opens in the app; a new folder is made', (tester) async {
    final h = await start(tester);
    h.bridge.remoteFiles['/home/dev'] = [fileEntry('/home/dev', 'notes.txt', size: 21)];

    await tester.tap(find.text('LordsHelper'));
    await settle(tester);
    await tester.tap(find.text('notes.txt'));
    await settle(tester);
    expect(h.bridge.fileCalls, contains('download /home/dev/notes.txt'));
    expect(find.byType(FilePreviewScreen), findsOneWidget);
    expect(find.text('hello from the server'), findsOneWidget);
    expect(h.controller.transfers.transfers.single.state, TransferState.done);
    await tester.binding.handlePopRoute();
    await settle(tester);
    await tester.pump(const Duration(seconds: 1));

    await tester.tap(find.byKey(const Key('files-add')));
    await settle(tester);
    await tester.tap(find.text('New folder'));
    await settle(tester);
    await tester.enterText(find.byKey(const Key('name-field')), 'backups');
    await tester.tap(find.widgetWithText(FilledButton, 'Create'));
    await settle(tester);
    expect(h.bridge.fileCalls, contains('mkdir /home/dev/backups'));

    // The transfers sheet lists the download.
    await tester.tap(find.byKey(const Key('transfers-button')));
    await settle(tester);
    expect(find.text('notes.txt'), findsWidgets);
    expect(find.textContaining('Done'), findsOneWidget);
  });

  testWidgets('a failure says why; a changed key is trusted after a look', (tester) async {
    final h = await start(tester);
    h.bridge.nextListFailure = FilesFailure(
      kind: 'host_key',
      message: 'the server key changed',
      expectedKey: 'SHA256:old',
      seenKey: 'SHA256:new',
    );
    h.bridge.remoteFiles['/home/dev'] = [fileEntry('/home/dev', 'notes.txt')];

    await tester.tap(find.text('LordsHelper'));
    await settle(tester);
    expect(find.text("The server's key changed"), findsOneWidget);
    await tester.tap(find.text('Check…'));
    await settle(tester);
    expect(find.text('SHA256:new'), findsOneWidget);
    await tester.tap(find.text('Trust the new key'));
    await settle(tester);
    expect(h.bridge.trusted['p1'], 'SHA256:new');
    expect(find.text('notes.txt'), findsOneWidget, reason: 'listed again once trusted');
  });

  testWidgets('the terminal shows what the shell prints and sends the keys', (tester) async {
    final h = await start(tester);
    await tester.tap(find.text('LordsHelper'));
    await settle(tester);
    await tester.tap(find.byKey(const Key('open-terminal')));
    await settle(tester);
    expect(find.byType(TerminalScreen), findsOneWidget);
    expect(h.bridge.terminalCalls.first, startsWith('open p1 '));
    expect(find.text('Connecting…'), findsOneWidget);

    final session = h.controller.terminals.sessions.single;
    final shell = h.bridge.terminalStreams[session.id]!;
    shell.add(output('theo@lords:~\$ '));
    await settle(tester);
    expect(find.byKey(const Key('terminal-status')), findsNothing, reason: 'running');
    expect(session.terminal.buffer.getText(), contains('theo@lords:~\$'));
    // A character split between two packets still reads whole.
    final euro = utf8.encode('€');
    shell.add(TerminalEvent(output: Uint8List.fromList(euro.sublist(0, 1)), ended: null, status: null, message: ''));
    shell.add(TerminalEvent(output: Uint8List.fromList(euro.sublist(1)), ended: null, status: null, message: ''));
    await settle(tester);
    expect(session.terminal.buffer.getText(), contains('€'));

    await tester.tap(find.byKey(const Key('key-Esc')));
    await tester.tap(find.byKey(const Key('key-Tab')));
    await tester.tap(find.byKey(const Key('key-↑')));
    await tester.pump();
    expect(h.bridge.typed[session.id], [0x1b, 0x09, 0x1b, 0x5b, 0x41]);

    // Ctrl, then a letter from the keyboard: Ctrl-C.
    await tester.tap(find.byKey(const Key('key-Ctrl')));
    await tester.pump();
    session.terminal.textInput('c');
    await tester.pump();
    expect(h.bridge.typed[session.id]!.last, 0x03);

    shell.add(TerminalEvent(output: Uint8List(0), ended: 'exited', status: 0, message: ''));
    await settle(tester);
    expect(find.text('Session ended (code 0)'), findsOneWidget);
    expect(find.text('Reconnect'), findsOneWidget);
  });
}
