// The database client, against the fake bridge: lists, rows, changes shown
// as statements before they run, the console, the users, MongoDB's
// documents and the failures.

import 'dart:convert';
import 'dart:io';

import 'package:farfile/src/bridge.dart';
import 'package:farfile/src/ui/app.dart';
import 'package:farfile/src/ui/database/database_screen.dart';
import 'package:farfile/src/ui/database/query_screen.dart';
import 'package:farfile/src/ui/database/table_screen.dart';
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';

import 'fakes.dart';

Future<void> settle(WidgetTester tester) async {
  for (var i = 0; i < 30; i++) {
    await tester.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 10)));
    await tester.pump();
  }
  // Page transitions last up to 800 ms.
  await tester.pump(const Duration(seconds: 1));
  await tester.pump();
}

Connection database(String id, String title, String protocol) => Connection(
  id: id,
  title: title,
  protocol: protocol,
  host: 'db.example.com',
  port: 0,
  user: 'root',
  region: '',
  initialPath: 'shop',
  folder: '',
  favorite: false,
  color: '',
  tags: const [],
  hasSecret: true,
  watched: false,
);

/// The app, paired and synchronised, on the Connections tab, with a
/// database connection "ShopDB" of `protocol`.
Future<Harness> start(WidgetTester tester, {String protocol = 'mysql', void Function(FakeDbBridge db)? setUp}) async {
  final h = (await tester.runAsync(() => Harness.create(code: goodCode)))!;
  h.bridge.connectionList = [...h.bridge.connectionList, database('d1', 'ShopDB', protocol)];
  setUp?.call(h.bridge.db);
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

/// Opens ShopDB, then the database `shop`, then the table `table`.
Future<void> openTable(WidgetTester tester, String table) async {
  await tester.tap(find.text('ShopDB'));
  await settle(tester);
  await tester.tap(find.byKey(const Key('database-shop')));
  await settle(tester);
  await tester.tap(find.byKey(Key('table-$table')));
  await settle(tester);
}

void main() {
  testWidgets('a database connection shows its databases, its tables, then its rows', (tester) async {
    final h = await start(tester);
    expect(find.textContaining('MySQL'), findsOneWidget, reason: 'the connection says what it is');

    await tester.tap(find.text('ShopDB'));
    await settle(tester);
    expect(find.byType(DatabaseScreen), findsOneWidget);
    expect(find.text('MySQL / MariaDB'), findsOneWidget);
    expect(find.text('8.4.3'), findsOneWidget);
    expect(find.text('Through SSH'), findsOneWidget, reason: 'the tunnel shows');
    expect(find.text('3 MB'), findsOneWidget, reason: "a database's size when the server tells it");

    await tester.tap(find.byKey(const Key('database-shop')));
    await settle(tester);
    expect(h.bridge.db.calls, contains('tables shop -'));
    expect(find.text('customers'), findsOneWidget);
    expect(find.textContaining('1 row'), findsNothing);
    expect(find.textContaining('≈ 2 rows'), findsOneWidget);
    expect(find.textContaining('view'), findsOneWidget, reason: 'a view says so');

    await tester.tap(find.byKey(const Key('table-customers')));
    await settle(tester);
    expect(find.byType(TableScreen), findsOneWidget);
    expect(find.text('Ada'), findsOneWidget);
    expect(find.text('Grace'), findsOneWidget);
    expect(find.text('NULL'), findsOneWidget, reason: 'NULL reads apart from an empty value');
    expect(find.textContaining('1–2'), findsOneWidget, reason: 'which rows are shown');
    expect(h.bridge.db.calls.last, 'browse customers where "" order - at 0');

    // A filter goes to the server as a WHERE condition.
    await tester.enterText(find.byKey(const Key('row-filter')), "name LIKE 'A%'");
    await tester.testTextInput.receiveAction(TextInputAction.done);
    await settle(tester);
    expect(h.bridge.db.calls.last, 'browse customers where "name LIKE \'A%\'" order - at 0');
  });

  testWidgets("a row's change waits, is read as its statement, then runs", (tester) async {
    final h = await start(tester);
    await openTable(tester, 'customers');

    await tester.tap(find.byKey(const Key('row-1')));
    await settle(tester);
    expect(find.text('Edit the row'), findsOneWidget);
    await tester.enterText(find.byKey(const Key('field-name')), 'Grace Hopper');
    await tester.tap(find.byKey(const Key('keep-row')));
    await settle(tester);
    expect(find.text('1 change waiting'), findsOneWidget);
    expect(h.bridge.db.executed, isEmpty, reason: 'nothing runs before it is reviewed');

    await tester.tap(find.byKey(const Key('review-changes')));
    await settle(tester);
    final change = h.bridge.db.plannedRows.single;
    expect(change.kind, 'update');
    expect([for (final cell in change.key) '${cell.column}=${cell.text}'], ['id=2']);
    expect(
      [for (final cell in change.values) '${cell.column}=${cell.text}'],
      ['name=Grace Hopper'],
      reason: 'only what changed; the NULL email stays',
    );
    expect(find.text('1 statement'), findsOneWidget);
    expect(find.text("UPDATE `customers` SET `name` = 'Grace Hopper' WHERE `id` = '2'"), findsOneWidget);

    await tester.tap(find.byKey(const Key('run-statements')));
    await settle(tester);
    expect(h.bridge.db.executed.single.text, startsWith('UPDATE'));
    expect(find.text('1 change waiting'), findsNothing);
    expect(find.text('Applied'), findsOneWidget);
  });

  testWidgets('a new row sends only the columns given; a deleted one asks in red', (tester) async {
    final h = await start(tester);
    await openTable(tester, 'customers');

    await tester.tap(find.byKey(const Key('add-row')));
    await settle(tester);
    expect(find.text('New row'), findsOneWidget);
    // Every column starts on its default; "Value" is chosen for the name.
    await tester.tap(find.widgetWithText(ChoiceChip, 'Value').at(1));
    await tester.pump();
    await tester.enterText(find.byKey(const Key('field-name')), 'Linus');
    // A tap on a field still on its default gives it a value too.
    expect(find.text('DEFAULT'), findsNWidgets(2));
    await tester.tap(find.byKey(const Key('field-email')));
    await tester.pump();
    await tester.pump();
    expect(find.text('DEFAULT'), findsOneWidget);
    await tester.enterText(find.byKey(const Key('field-email')), 'linus@example.com');
    await tester.tap(find.byKey(const Key('keep-row')));
    await settle(tester);

    await tester.tap(find.byKey(const Key('row-0')));
    await settle(tester);
    await tester.tap(find.byKey(const Key('delete-row')));
    await settle(tester);
    expect(find.text('2 changes waiting'), findsOneWidget);

    await tester.tap(find.byKey(const Key('review-changes')));
    await settle(tester);
    expect(find.text('2 statements'), findsOneWidget);
    expect(
      find.text("INSERT INTO `customers` (`name`, `email`) VALUES ('Linus', 'linus@example.com')"),
      findsOneWidget,
    );
    expect(find.text("DELETE FROM `customers` WHERE `id` = '1'"), findsOneWidget);
    final run = tester.widget<ButtonStyleButton>(find.byKey(const Key('run-statements')));
    expect(run.style?.backgroundColor?.resolve({}), isNotNull, reason: 'a deletion runs from a red button');

    // A refusal shows the server's words and its code, and nothing is lost.
    h.bridge.db.nextExecuteFailure = dbFailure(
      'statement',
      message: "Duplicate entry 'Linus' for key 'by_name'",
      code: '1062',
    );
    await tester.tap(find.byKey(const Key('run-statements')));
    await settle(tester);
    expect(find.text("Duplicate entry 'Linus' for key 'by_name' (1062)"), findsOneWidget);
    expect(find.byKey(const Key('statement-1')), findsOneWidget, reason: 'the sheet stays open');
  });

  testWidgets('a table without a primary key is read, not edited', (tester) async {
    final h = await start(
      tester,
      setUp: (db) => db.grids['orders'] = const DbGrid(
        columns: [DbGridColumn(name: 'ref', dataType: 'text', primaryKey: false)],
        rows: [
          ['A-1'],
        ],
        truncated: false,
      ),
    );
    await openTable(tester, 'orders');
    await tester.tap(find.byKey(const Key('row-0')));
    await settle(tester);
    expect(find.text('This table has no primary key: its rows cannot be edited from here.'), findsOneWidget);
    expect(find.text('Edit the row'), findsNothing);
    expect(h.bridge.db.plannedRows, isEmpty);
  });

  testWidgets("the structure's changes go through a form, then their statements", (tester) async {
    final h = await start(tester);
    await openTable(tester, 'customers');
    await tester.tap(find.text('Structure'));
    await settle(tester);
    expect(find.byKey(const Key('column-id')), findsOneWidget);
    expect(find.textContaining('int · NOT NULL · auto increment'), findsOneWidget);
    expect(find.byKey(const Key('index-by_email')), findsOneWidget);

    await tester.tap(find.byKey(const Key('column-email')));
    await settle(tester);
    await tester.tap(find.text('Delete the column'));
    await settle(tester);
    expect(find.text('Delete the column “email” and its values?'), findsOneWidget);
    await tester.tap(find.widgetWithText(FilledButton, 'Delete'));
    await settle(tester);
    final request = h.bridge.db.plannedAdmin.single;
    expect(request.action, 'alter_table');
    expect(request.operations.single.kind, 'drop_column');
    expect(request.operations.single.name, 'email');
    await tester.tap(find.byKey(const Key('run-statements')));
    await settle(tester);
    expect(h.bridge.db.executed.single.text, '-- ALTER_TABLE customers');
  });

  testWidgets('the console runs a query and shows each result, and keeps it', (tester) async {
    final h = await start(tester);
    await tester.tap(find.text('ShopDB'));
    await settle(tester);
    await tester.tap(find.byTooltip('Console'));
    await settle(tester);
    expect(find.byType(QueryScreen), findsOneWidget);
    expect(find.text('shop ▾'), findsOneWidget, reason: "the connection's database is chosen");

    await tester.enterText(find.byKey(const Key('query-text')), 'SELECT * FROM customers;');
    await tester.tap(find.byKey(const Key('run-query')));
    await settle(tester);
    expect(h.bridge.db.queries, ['SELECT * FROM customers;']);
    expect(find.byKey(const Key('outcome-0')), findsOneWidget);
    expect(find.textContaining('2 rows · 12 ms'), findsOneWidget);
    expect(find.text('Ada'), findsOneWidget);
    await tester.scrollUntilVisible(
      find.byKey(const Key('outcome-1')),
      200,
      scrollable: find.descendant(of: find.byType(QueryScreen), matching: find.byType(Scrollable)).first,
    );
    expect(find.textContaining('2 rows changed · 3 ms'), findsOneWidget);
    expect(find.text('Rows matched: 2  Changed: 0'), findsOneWidget);

    final history = File('${h.dir.path}/db-history-d1.json');
    expect(jsonDecode(await tester.runAsync(history.readAsString) ?? '[]'), ['SELECT * FROM customers;']);
    await tester.enterText(find.byKey(const Key('query-text')), '');
    await tester.tap(find.byTooltip('History'));
    await settle(tester);
    await tester.tap(find.text('SELECT * FROM customers;').last);
    await settle(tester);
    expect(tester.widget<TextField>(find.byKey(const Key('query-text'))).controller!.text, 'SELECT * FROM customers;');
  });

  testWidgets('a user is created from a form, its statement read before it runs', (tester) async {
    final h = await start(tester);
    await tester.tap(find.text('ShopDB'));
    await settle(tester);
    await tester.tap(find.byTooltip('Users'));
    await settle(tester);
    expect(find.text('root@%'), findsOneWidget);
    expect(find.text('app@localhost'), findsOneWidget);

    await tester.tap(find.byKey(const Key('create-user')));
    await settle(tester);
    await tester.enterText(find.byKey(const Key('user-name')), 'report');
    await tester.enterText(find.byKey(const Key('user-password')), 's3cret');
    await tester.tap(find.widgetWithText(FilledButton, 'Review'));
    await settle(tester);
    final request = h.bridge.db.plannedAdmin.single;
    expect(request.action, 'create_user');
    expect(request.user?.name, 'report');
    expect(request.user?.host, '%', reason: 'MySQL: from anywhere unless told');
    expect(request.password, 's3cret');
    expect(find.text("-- CREATE_USER report PASSWORD '••••••'"), findsOneWidget, reason: 'the password is not shown');
    await tester.tap(find.byKey(const Key('run-statements')));
    await settle(tester);
    expect(h.bridge.db.executed.single.text, "-- CREATE_USER report PASSWORD 's3cret'", reason: 'it runs as typed');
  });

  testWidgets('PostgreSQL goes through the schemas', (tester) async {
    final h = await start(
      tester,
      protocol: 'postgres',
      setUp: (db) => db.server = const DbServer(
        kind: 'postgres',
        version: 'PostgreSQL 17.2',
        defaultDatabase: 'shop',
        hasSchemas: true,
        privileges: ['CONNECT', 'CREATE', 'TEMPORARY', 'ALL'],
        tunnel: false,
      ),
    );
    await tester.tap(find.text('ShopDB'));
    await settle(tester);
    expect(find.text('Through SSH'), findsNothing);
    await tester.tap(find.byKey(const Key('database-shop')));
    await settle(tester);
    expect(find.byKey(const Key('schema-public')), findsOneWidget);
    await tester.tap(find.byKey(const Key('schema-public')));
    await settle(tester);
    expect(h.bridge.db.calls, contains('tables shop public'));
    expect(find.text('shop · public'), findsOneWidget);
  });

  testWidgets("a MongoDB collection's documents are edited as JSON", (tester) async {
    final h = await start(
      tester,
      protocol: 'mongodb',
      setUp: (db) {
        db.server = const DbServer(
          kind: 'mongodb',
          version: '8.0.4',
          defaultDatabase: 'shop',
          hasSchemas: false,
          privileges: ['read', 'readWrite', 'dbAdmin'],
          tunnel: false,
        );
        db.tablesByDatabase['shop'] = const [DbTable(name: 'people', kind: 'collection', rows: 1, comment: '')];
      },
    );
    await openTable(tester, 'people');
    expect(find.text('Documents'), findsOneWidget);
    expect(find.textContaining('"age": 36'), findsOneWidget);

    await tester.tap(find.byKey(const Key('document-0')));
    await settle(tester);
    await tester.enterText(
      find.byKey(const Key('document-text')),
      '{"_id": ObjectId("64b0c0ffee"), "name": "Ada Lovelace"}',
    );
    await tester.tap(find.byKey(const Key('keep-document')));
    await settle(tester);
    final change = h.bridge.db.plannedDocuments.single;
    expect(change.kind, 'replace');
    expect(change.id, 'ObjectId("64b0c0ffee")', reason: 'the document is found by its _id, as the shell writes it');
    expect(find.textContaining('replaceOne'), findsOneWidget);
    expect(find.text('It takes effect at once: it cannot be rolled back.'), findsOneWidget);
    await tester.tap(find.byKey(const Key('run-statements')));
    await settle(tester);
    expect(h.bridge.db.executed, hasLength(1));
  });

  testWidgets("a tunnel's changed key is said plainly, and trusting it opens", (tester) async {
    final h = await start(
      tester,
      setUp: (db) => db.openFailure = dbFailure('host_key', expected: 'SHA256:old', seen: 'SHA256:new'),
    );
    await tester.tap(find.text('ShopDB'));
    await settle(tester);
    expect(find.text("The key of the tunnel's SSH server changed"), findsOneWidget);

    await tester.tap(find.text('Check…'));
    await settle(tester);
    expect(find.text('SHA256:old'), findsOneWidget);
    expect(find.text('SHA256:new'), findsOneWidget);
    await tester.tap(find.text('Trust the new key'));
    await settle(tester);
    expect(h.bridge.db.trusted, ['SHA256:new']);
    expect(find.byKey(const Key('database-shop')), findsOneWidget, reason: 'it opens once trusted');
  });

  testWidgets('a refused login and a missing tunnel read in plain words', (tester) async {
    final h = await start(tester, setUp: (db) => db.openFailure = dbFailure('login', message: 'Access denied (1045)'));
    await tester.tap(find.text('ShopDB'));
    await settle(tester);
    expect(find.text('The database refused the user or the password'), findsOneWidget);

    h.bridge.db.openFailure = dbFailure('tunnel_missing', message: 'p9');
    await tester.tap(find.text('Try again'));
    await settle(tester);
    expect(find.text('The tunnel\'s SSH connection is not synchronised to this phone'), findsOneWidget);
  });
}
