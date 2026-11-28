// A database connection on the phone: its server's databases, then (on
// PostgreSQL) their schemas, then their tables, views and collections. The
// console and the users are one tap away from each.

import 'package:flutter/material.dart';

import '../../../l10n/app_localizations.dart';
import '../../bridge.dart';
import '../dashboard_view.dart' show bytesText;
import 'admin_screen.dart';
import 'common.dart';
import 'forms.dart';
import 'query_screen.dart';
import 'table_screen.dart';

/// A filter field for long lists.
class _SearchField extends StatelessWidget {
  const _SearchField({required this.onChanged});

  final ValueChanged<String> onChanged;

  @override
  Widget build(BuildContext context) {
    final text = AppLocalizations.of(context);
    return Padding(
      padding: const EdgeInsets.fromLTRB(16, 8, 16, 4),
      child: TextField(
        decoration: InputDecoration(
          prefixIcon: const Icon(Icons.search),
          hintText: text.dbSearch,
          isDense: true,
          border: const OutlineInputBorder(),
        ),
        onChanged: onChanged,
      ),
    );
  }
}

class DatabaseScreen extends StatefulWidget {
  const DatabaseScreen({super.key, required this.connection});

  final Connection connection;

  @override
  State<DatabaseScreen> createState() => _DatabaseScreenState();
}

class _DatabaseScreenState extends State<DatabaseScreen> {
  DbClient? _client;
  DbServer? _server;
  List<DbDatabase>? _databases;
  Object? _error;
  String _search = '';

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    if (_client == null) {
      _client = DbClient.of(context, widget.connection.id);
      _load();
    }
  }

  @override
  void dispose() {
    _client?.close();
    super.dispose();
  }

  Future<void> _load() async {
    final client = _client!;
    setState(() => _error = null);
    try {
      final server = await client.open();
      final databases = await client.databases();
      if (!mounted) return;
      setState(() {
        _server = server;
        _databases = databases;
      });
    } catch (error) {
      if (mounted) setState(() => _error = error);
    }
  }

  void _openDatabase(String name) {
    final server = _server!;
    Navigator.of(context).push(
      MaterialPageRoute(
        builder: (_) => server.hasSchemas
            ? SchemasScreen(client: _client!, server: server, database: name, title: widget.connection.title)
            : TablesScreen(client: _client!, server: server, database: name, schema: null),
      ),
    );
  }

  Future<void> _create() async {
    final text = AppLocalizations.of(context);
    final server = _server!;
    final client = _client!;
    if (server.kind == 'mongodb') {
      // A MongoDB database comes with its first collection.
      final names = await askTwo(
        context,
        title: text.dbCreateDatabase,
        first: text.dbName,
        second: text.dbFirstCollection,
      );
      if (names == null || !mounted) return;
      final ran = await reviewAndRun(
        context,
        client,
        () => client.planAdmin(
          DbAdmin(
            action: 'create_table',
            name: '',
            table: tableRef(names.$1, null, names.$2),
            to: '',
            columns: const [],
            primaryKey: const [],
            operations: const [],
            password: '',
            privileges: const [],
          ),
        ),
      );
      if (ran) await _load();
      return;
    }
    final name = await askText(context, title: text.dbCreateDatabase, label: text.dbName);
    if (name == null || name.isEmpty || !mounted) return;
    final ran = await reviewAndRun(context, client, () => client.planAdmin(adminAction('create_database', name: name)));
    if (ran) await _load();
  }

  Future<void> _drop(String name) async {
    final text = AppLocalizations.of(context);
    if (!await confirm(context, text.dbDropDatabaseConfirm(name), action: text.dbDrop) || !mounted) return;
    final client = _client!;
    final ran = await reviewAndRun(
      context,
      client,
      () => client.planAdmin(adminAction('drop_database', name: name)),
      destructive: true,
    );
    if (ran) await _load();
  }

  @override
  Widget build(BuildContext context) {
    final text = AppLocalizations.of(context);
    final theme = Theme.of(context);
    final server = _server;
    final databases = _databases;
    final client = _client!;
    Widget body;
    if (_error != null) {
      body = DbFailureView(error: _error!, client: client, retry: _load);
    } else if (server == null || databases == null) {
      body = const Center(child: CircularProgressIndicator());
    } else {
      final shown = [
        for (final database in databases)
          if (_search.isEmpty || database.name.toLowerCase().contains(_search.toLowerCase())) database,
      ];
      // The connection's own database first.
      shown.sort((a, b) {
        if (a.name == server.defaultDatabase) return -1;
        if (b.name == server.defaultDatabase) return 1;
        return a.name.toLowerCase().compareTo(b.name.toLowerCase());
      });
      body = RefreshIndicator(
        onRefresh: _load,
        child: ListView(
          children: [
            ListTile(
              leading: const Icon(Icons.dns_outlined),
              title: Text(dbKindName(server.kind)),
              // PostgreSQL tells its compiler too: up to " on x86_64…" is enough.
              subtitle: Text(server.version.split(' on ').first, maxLines: 2, overflow: TextOverflow.ellipsis),
              trailing: server.tunnel
                  ? Chip(avatar: const Icon(Icons.vpn_lock, size: 16), label: Text(text.dbThroughSsh))
                  : null,
            ),
            if (databases.length > 8) _SearchField(onChanged: (value) => setState(() => _search = value)),
            for (final database in shown)
              ListTile(
                key: Key('database-${database.name}'),
                leading: Icon(
                  Icons.storage_outlined,
                  color: database.name == server.defaultDatabase ? theme.colorScheme.primary : null,
                ),
                title: Text(database.name),
                // The system's own schemas weigh nothing: no "0 B".
                subtitle: database.size == null || database.size == BigInt.zero
                    ? null
                    : Text(bytesText(database.size!.toDouble(), text)),
                trailing: const Icon(Icons.chevron_right),
                onTap: () => _openDatabase(database.name),
                onLongPress: () => _drop(database.name),
              ),
            if (shown.isEmpty) Padding(padding: const EdgeInsets.all(24), child: Text(text.dbNothing)),
          ],
        ),
      );
    }
    return Scaffold(
      appBar: AppBar(
        title: Text(widget.connection.title),
        actions: [
          if (server != null) ...[
            IconButton(
              tooltip: text.dbConsole,
              icon: const Icon(Icons.terminal),
              onPressed: () => Navigator.of(context).push(
                MaterialPageRoute(
                  builder: (_) => QueryScreen(
                    client: client,
                    server: server,
                    database: server.defaultDatabase.isNotEmpty
                        ? server.defaultDatabase
                        : (databases?.isNotEmpty == true ? databases!.first.name : ''),
                  ),
                ),
              ),
            ),
            IconButton(
              tooltip: text.dbUsers,
              icon: const Icon(Icons.manage_accounts_outlined),
              onPressed: () => Navigator.of(context).push(
                MaterialPageRoute(
                  builder: (_) => UsersScreen(
                    client: client,
                    server: server,
                    databases: [for (final database in databases ?? const <DbDatabase>[]) database.name],
                  ),
                ),
              ),
            ),
          ],
        ],
      ),
      floatingActionButton: server == null
          ? null
          : FloatingActionButton.extended(
              key: const Key('create-database'),
              icon: const Icon(Icons.add),
              label: Text(text.dbCreateDatabase),
              onPressed: _create,
            ),
      body: body,
    );
  }
}

/// PostgreSQL: the schemas of a database.
class SchemasScreen extends StatefulWidget {
  const SchemasScreen({
    super.key,
    required this.client,
    required this.server,
    required this.database,
    required this.title,
  });

  final DbClient client;
  final DbServer server;
  final String database;
  final String title;

  @override
  State<SchemasScreen> createState() => _SchemasScreenState();
}

class _SchemasScreenState extends State<SchemasScreen> {
  List<String>? _schemas;
  Object? _error;

  @override
  void initState() {
    super.initState();
    _load();
  }

  Future<void> _load() async {
    setState(() => _error = null);
    try {
      final schemas = await widget.client.schemas(widget.database);
      if (mounted) setState(() => _schemas = schemas);
    } catch (error) {
      if (mounted) setState(() => _error = error);
    }
  }

  @override
  Widget build(BuildContext context) {
    final text = AppLocalizations.of(context);
    final schemas = _schemas;
    return Scaffold(
      appBar: AppBar(title: Text(widget.database)),
      body: _error != null
          ? DbFailureView(error: _error!, client: widget.client, retry: _load)
          : schemas == null
          ? const Center(child: CircularProgressIndicator())
          : RefreshIndicator(
              onRefresh: _load,
              child: ListView(
                children: [
                  for (final schema in schemas)
                    ListTile(
                      key: Key('schema-$schema'),
                      leading: const Icon(Icons.folder_outlined),
                      title: Text(schema),
                      trailing: const Icon(Icons.chevron_right),
                      onTap: () => Navigator.of(context).push(
                        MaterialPageRoute(
                          builder: (_) => TablesScreen(
                            client: widget.client,
                            server: widget.server,
                            database: widget.database,
                            schema: schema,
                          ),
                        ),
                      ),
                    ),
                  if (schemas.isEmpty) Padding(padding: const EdgeInsets.all(24), child: Text(text.dbNothing)),
                ],
              ),
            ),
    );
  }
}

/// The tables, views and collections of a database (or a schema).
class TablesScreen extends StatefulWidget {
  const TablesScreen({
    super.key,
    required this.client,
    required this.server,
    required this.database,
    required this.schema,
  });

  final DbClient client;
  final DbServer server;
  final String database;
  final String? schema;

  @override
  State<TablesScreen> createState() => _TablesScreenState();
}

class _TablesScreenState extends State<TablesScreen> {
  List<DbTable>? _tables;
  Object? _error;
  String _search = '';

  bool get _mongo => widget.server.kind == 'mongodb';

  @override
  void initState() {
    super.initState();
    _load();
  }

  Future<void> _load() async {
    setState(() => _error = null);
    try {
      final tables = await widget.client.tables(widget.database, widget.schema);
      if (mounted) setState(() => _tables = tables);
    } catch (error) {
      if (mounted) setState(() => _error = error);
    }
  }

  DbTableRef _ref(String name) => tableRef(widget.database, widget.schema, name);

  Future<void> _create() async {
    final text = AppLocalizations.of(context);
    final client = widget.client;
    if (_mongo) {
      final name = await askText(context, title: text.dbCreateCollection, label: text.dbName);
      if (name == null || name.isEmpty || !mounted) return;
      final ran = await reviewAndRun(
        context,
        client,
        () => client.planAdmin(adminAction('create_table', table: _ref(name))),
      );
      if (ran) await _load();
      return;
    }
    final created = await Navigator.of(context).push<bool>(
      MaterialPageRoute(
        builder: (_) =>
            CreateTableScreen(client: client, server: widget.server, database: widget.database, schema: widget.schema),
      ),
    );
    if (created == true) await _load();
  }

  Future<void> _actions(DbTable table) async {
    final text = AppLocalizations.of(context);
    final client = widget.client;
    final ref = _ref(table.name);
    final action = await showModalBottomSheet<String>(
      context: context,
      showDragHandle: true,
      builder: (context) => SafeArea(
        child: Column(
          mainAxisSize: MainAxisSize.min,
          children: [
            ListTile(title: Text(table.name, style: Theme.of(context).textTheme.titleMedium)),
            ListTile(
              leading: const Icon(Icons.drive_file_rename_outline),
              title: Text(text.dbRenameTable),
              onTap: () => Navigator.pop(context, 'rename'),
            ),
            ListTile(
              leading: const Icon(Icons.cleaning_services_outlined),
              title: Text(text.dbTruncateTable),
              onTap: () => Navigator.pop(context, 'truncate'),
            ),
            ListTile(
              leading: Icon(Icons.delete_outline, color: Theme.of(context).colorScheme.error),
              title: Text(text.dbDropTable),
              onTap: () => Navigator.pop(context, 'drop'),
            ),
          ],
        ),
      ),
    );
    if (action == null || !mounted) return;
    var ran = false;
    switch (action) {
      case 'rename':
        final to = await askText(context, title: text.dbRenameTable, label: text.dbNewName, initial: table.name);
        if (to == null || to.isEmpty || to == table.name || !mounted) return;
        ran = await reviewAndRun(
          context,
          client,
          () => client.planAdmin(adminAction('rename_table', table: ref, to: to)),
        );
      case 'truncate':
        if (!await confirm(context, text.dbTruncateConfirm(table.name), action: text.dbTruncateTable) || !mounted) {
          return;
        }
        ran = await reviewAndRun(
          context,
          client,
          () => client.planAdmin(adminAction('truncate_table', table: ref)),
          destructive: true,
        );
      case 'drop':
        if (!await confirm(context, text.dbDropTableConfirm(table.name), action: text.dbDrop) || !mounted) return;
        ran = await reviewAndRun(
          context,
          client,
          () => client.planAdmin(adminAction('drop_table', table: ref)),
          destructive: true,
        );
    }
    if (ran) await _load();
  }

  @override
  Widget build(BuildContext context) {
    final text = AppLocalizations.of(context);
    final theme = Theme.of(context);
    final tables = _tables;
    final title = widget.schema == null ? widget.database : '${widget.database} · ${widget.schema}';
    Widget body;
    if (_error != null) {
      body = DbFailureView(error: _error!, client: widget.client, retry: _load);
    } else if (tables == null) {
      body = const Center(child: CircularProgressIndicator());
    } else {
      final shown = [
        for (final table in tables)
          if (_search.isEmpty || table.name.toLowerCase().contains(_search.toLowerCase())) table,
      ];
      body = RefreshIndicator(
        onRefresh: _load,
        child: ListView(
          children: [
            if (tables.length > 8) _SearchField(onChanged: (value) => setState(() => _search = value)),
            for (final table in shown)
              ListTile(
                key: Key('table-${table.name}'),
                leading: Icon(tableIcon(table.kind)),
                title: Text(table.name),
                subtitle: Text(
                  [
                    if (table.kind == 'view' || table.kind == 'materialized_view') text.dbView,
                    if (table.rows != null) text.dbRows(table.rows!.toInt()),
                    if (table.size != null) bytesText(table.size!.toDouble(), text),
                  ].join(' · '),
                  style: theme.textTheme.bodySmall?.copyWith(color: theme.colorScheme.onSurfaceVariant),
                ),
                trailing: const Icon(Icons.chevron_right),
                onTap: () => Navigator.of(context).push(
                  MaterialPageRoute(
                    builder: (_) => TableScreen(
                      client: widget.client,
                      server: widget.server,
                      table: _ref(table.name),
                      view: table.kind == 'view' || table.kind == 'materialized_view',
                    ),
                  ),
                ),
                onLongPress: () => _actions(table),
              ),
            if (shown.isEmpty) Padding(padding: const EdgeInsets.all(24), child: Text(text.dbNothing)),
          ],
        ),
      );
    }
    return Scaffold(
      appBar: AppBar(
        title: Text(title),
        actions: [
          IconButton(
            tooltip: text.dbConsole,
            icon: const Icon(Icons.terminal),
            onPressed: () => Navigator.of(context).push(
              MaterialPageRoute(
                builder: (_) => QueryScreen(client: widget.client, server: widget.server, database: widget.database),
              ),
            ),
          ),
        ],
      ),
      floatingActionButton: FloatingActionButton.extended(
        key: const Key('create-table'),
        icon: const Icon(Icons.add),
        label: Text(_mongo ? text.dbCreateCollection : text.dbCreateTable),
        onPressed: _create,
      ),
      body: body,
    );
  }
}
