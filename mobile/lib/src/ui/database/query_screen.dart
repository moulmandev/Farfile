// The console of a database connection: SQL (several statements at once) or
// MongoDB's shell-style commands, run in the database chosen above; each
// statement's result below it (rows, documents, rows changed, the server's
// message, the time it took), shared as CSV or JSON. What was run is kept,
// per connection, for next time.

import 'dart:convert';
import 'dart:io';

import 'package:flutter/material.dart';
import 'package:share_plus/share_plus.dart';

import '../../../l10n/app_localizations.dart';
import '../../bridge.dart';
import 'common.dart';
import 'table_screen.dart' show prettyJson;

/// Rows of a result shown at once; all of them are shared.
const shownRows = 200;

/// Queries kept per connection.
const keptQueries = 50;

class QueryScreen extends StatefulWidget {
  const QueryScreen({super.key, required this.client, required this.server, required this.database});

  final DbClient client;
  final DbServer server;
  final String database;

  @override
  State<QueryScreen> createState() => _QueryScreenState();
}

class _QueryScreenState extends State<QueryScreen> {
  final _editor = TextEditingController();
  late String _database = widget.database;
  bool _running = false;
  List<DbOutcome>? _outcomes;
  Object? _error;
  List<String> _history = [];

  bool get _mongo => widget.server.kind == 'mongodb';

  File get _historyFile => File('${widget.client.dataDir}/db-history-${widget.client.id}.json');

  @override
  void initState() {
    super.initState();
    _readHistory();
  }

  Future<void> _readHistory() async {
    try {
      final list = jsonDecode(await _historyFile.readAsString());
      if (list is List && mounted) setState(() => _history = [for (final item in list) '$item']);
    } catch (_) {
      // Nothing kept yet.
    }
  }

  Future<void> _remember(String query) async {
    _history = [query, ..._history.where((kept) => kept != query)].take(keptQueries).toList();
    try {
      await _historyFile.writeAsString(jsonEncode(_history));
    } catch (_) {
      // The history is a convenience.
    }
  }

  Future<void> _run() async {
    final query = _editor.text.trim();
    if (query.isEmpty || _running) return;
    FocusScope.of(context).unfocus();
    setState(() {
      _running = true;
      _error = null;
    });
    try {
      final outcomes = await widget.client.query(_database, query);
      await _remember(query);
      if (mounted) setState(() => _outcomes = outcomes);
    } catch (error) {
      if (mounted) setState(() => _error = error);
    } finally {
      if (mounted) setState(() => _running = false);
    }
  }

  Future<void> _chooseDatabase() async {
    List<DbDatabase> databases;
    try {
      databases = await widget.client.databases();
    } catch (error) {
      if (mounted) await showFailure(context, error);
      return;
    }
    if (!mounted) return;
    final chosen = await showModalBottomSheet<String>(
      context: context,
      showDragHandle: true,
      builder: (context) => SafeArea(
        child: ListView(
          shrinkWrap: true,
          children: [
            for (final database in databases)
              ListTile(
                leading: const Icon(Icons.storage_outlined),
                title: Text(database.name),
                selected: database.name == _database,
                onTap: () => Navigator.pop(context, database.name),
              ),
          ],
        ),
      ),
    );
    if (chosen != null) setState(() => _database = chosen);
  }

  Future<void> _showHistory() async {
    final text = AppLocalizations.of(context);
    final chosen = await showModalBottomSheet<String>(
      context: context,
      showDragHandle: true,
      isScrollControlled: true,
      builder: (context) => SafeArea(
        child: _history.isEmpty
            ? Padding(padding: const EdgeInsets.all(24), child: Text(text.dbNoHistory))
            : ListView(
                shrinkWrap: true,
                children: [
                  for (final query in _history)
                    ListTile(
                      title: Text(
                        query,
                        maxLines: 3,
                        overflow: TextOverflow.ellipsis,
                        style: monospace(context, size: 12.5),
                      ),
                      onTap: () => Navigator.pop(context, query),
                    ),
                ],
              ),
      ),
    );
    if (chosen != null) _editor.text = chosen;
  }

  Future<void> _share(DbGrid grid, String format) async {
    // One export at a time: the last one shared is not kept.
    final dir = Directory('${widget.client.dataDir}/exports');
    try {
      if (await dir.exists()) await dir.delete(recursive: true);
    } on FileSystemException {
      // Still open somewhere: it goes next time.
    }
    await dir.create(recursive: true);
    final path =
        '${dir.path}/${_database.isEmpty ? 'result' : _database}-${DateTime.now().millisecondsSinceEpoch}.$format';
    try {
      await widget.client.export(grid, format, path);
      await SharePlus.instance.share(ShareParams(files: [XFile(path)]));
    } catch (error) {
      if (mounted) await showFailure(context, error);
    }
  }

  @override
  Widget build(BuildContext context) {
    final text = AppLocalizations.of(context);
    final theme = Theme.of(context);
    final outcomes = _outcomes;
    return Scaffold(
      appBar: AppBar(
        title: InkWell(
          onTap: _chooseDatabase,
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Text(text.dbConsole),
              Text(_database.isEmpty ? text.dbChooseDatabase : '$_database ▾', style: theme.textTheme.bodySmall),
            ],
          ),
        ),
        actions: [
          IconButton(tooltip: text.dbHistory, icon: const Icon(Icons.history), onPressed: _showHistory),
          if (_running && !_mongo)
            IconButton(
              tooltip: text.dbCancelQuery,
              icon: const Icon(Icons.stop_circle_outlined),
              onPressed: () => widget.client.cancel(),
            ),
        ],
      ),
      floatingActionButton: FloatingActionButton.extended(
        key: const Key('run-query'),
        icon: _running
            ? const SizedBox.square(dimension: 18, child: CircularProgressIndicator(strokeWidth: 2))
            : const Icon(Icons.play_arrow),
        label: Text(text.dbRun),
        onPressed: _running ? null : _run,
      ),
      body: ListView(
        padding: EdgeInsets.fromLTRB(12, 8, 12, 96 + MediaQuery.paddingOf(context).bottom),
        children: [
          TextField(
            key: const Key('query-text'),
            controller: _editor,
            minLines: 5,
            maxLines: 14,
            style: monospace(context),
            autocorrect: false,
            enableSuggestions: false,
            keyboardType: TextInputType.multiline,
            decoration: InputDecoration(
              border: const OutlineInputBorder(),
              hintText: _mongo ? 'db.users.find({"age": {"\$gt": 30}})' : 'SELECT * FROM users LIMIT 10;',
            ),
          ),
          if (_error != null) ...[
            const SizedBox(height: 12),
            Card(
              color: theme.colorScheme.errorContainer,
              child: Padding(
                padding: const EdgeInsets.all(12),
                child: SelectableText(
                  dbErrorText(_error!, text),
                  style: TextStyle(color: theme.colorScheme.onErrorContainer),
                ),
              ),
            ),
          ],
          if (outcomes != null)
            for (final (index, outcome) in outcomes.indexed)
              _OutcomeCard(key: Key('outcome-$index'), outcome: outcome, onShare: _share),
        ],
      ),
    );
  }
}

final _rowCount = RegExp(r'^\d+ rows$');

class _OutcomeCard extends StatelessWidget {
  const _OutcomeCard({super.key, required this.outcome, required this.onShare});

  final DbOutcome outcome;
  final Future<void> Function(DbGrid grid, String format) onShare;

  @override
  Widget build(BuildContext context) {
    final text = AppLocalizations.of(context);
    final theme = Theme.of(context);
    final grid = outcome.grid;
    final shown = grid == null
        ? null
        : grid.rows.length <= shownRows
        ? grid
        : DbGrid(
            columns: grid.columns,
            rows: grid.rows.sublist(0, shownRows),
            totalEstimate: grid.totalEstimate,
            truncated: true,
          );
    final summary = [
      if (grid != null) text.dbRowsShown(grid.rows.length),
      if (grid != null && grid.truncated) text.dbMoreRows,
      if (outcome.documents.isNotEmpty) text.dbDocumentsShown(outcome.documents.length),
      if (outcome.affected != null) text.dbAffected(outcome.affected!.toInt()),
      text.dbDuration(outcome.durationMs.toInt()),
    ].join(' · ');
    return Card(
      margin: const EdgeInsets.only(top: 12),
      child: Padding(
        padding: const EdgeInsets.all(12),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            // Known when the statements ran apart (MongoDB); SQL runs as typed.
            if (outcome.statement.isNotEmpty) ...[
              Text(
                outcome.statement,
                maxLines: 2,
                overflow: TextOverflow.ellipsis,
                style: monospace(context, size: 12).copyWith(color: theme.colorScheme.onSurfaceVariant),
              ),
              const SizedBox(height: 4),
            ],
            Row(
              children: [
                Expanded(child: Text(summary, style: theme.textTheme.labelMedium)),
                if (grid != null && grid.columns.isNotEmpty)
                  PopupMenuButton<String>(
                    tooltip: text.dbShare,
                    icon: const Icon(Icons.share_outlined, size: 20),
                    onSelected: (format) => onShare(grid, format),
                    itemBuilder: (context) => const [
                      PopupMenuItem(value: 'csv', child: Text('CSV')),
                      PopupMenuItem(value: 'json', child: Text('JSON')),
                    ],
                  ),
              ],
            ),
            // The engine's own "6 rows" says what the summary says.
            if (outcome.message.isNotEmpty && !(grid != null && _rowCount.hasMatch(outcome.message)))
              Text(outcome.message, style: theme.textTheme.bodySmall),
            if (shown != null && shown.columns.isNotEmpty) ...[
              const SizedBox(height: 8),
              DbGridView(grid: shown, shrinkWrap: true),
            ],
            for (final document in outcome.documents.take(shownRows))
              Container(
                margin: const EdgeInsets.only(top: 8),
                padding: const EdgeInsets.all(8),
                decoration: BoxDecoration(
                  color: theme.colorScheme.surfaceContainerHighest,
                  borderRadius: BorderRadius.circular(6),
                ),
                child: SelectableText(prettyJson(document), style: monospace(context, size: 12)),
              ),
          ],
        ),
      ),
    );
  }
}
