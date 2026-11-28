// What the database screens share: a client bound to one connection, the
// failures in words, the sheet that shows the exact statements of a change
// before running them, the tunnel's key check, and the grid of rows.
//
// Every change goes in two steps, as on the computer: the Rust side plans
// the statements, the user reads them, then they run (in a transaction
// where the server allows).

import 'package:flutter/material.dart';

import '../../../l10n/app_localizations.dart';
import '../../app_controller.dart';
import '../../bridge.dart';
import '../format.dart';

/// The database calls of one connection.
class DbClient {
  DbClient(this.bridge, this.code, this.dataDir, this.id);

  factory DbClient.of(BuildContext context, String id) {
    final controller = AppScope.of(context);
    return DbClient(controller.engine.bridge.database, controller.code ?? '', controller.engine.dataDir.path, id);
  }

  final DbBridge bridge;
  final String code;
  final String dataDir;
  final String id;

  Future<DbServer> open() => bridge.open(code, dataDir, id);
  Future<void> close() => bridge.close(id);
  Future<void> trust(String fingerprint) => bridge.trustHostKey(code, dataDir, id, fingerprint);
  Future<List<DbDatabase>> databases() => bridge.databases(code, dataDir, id);
  Future<List<String>> schemas(String database) => bridge.schemas(code, dataDir, id, database);
  Future<List<DbTable>> tables(String database, String? schema) => bridge.tables(code, dataDir, id, database, schema);
  Future<List<DbColumn>> columns(DbTableRef table) => bridge.columns(code, dataDir, id, table);
  Future<List<DbIndex>> indexes(DbTableRef table) => bridge.indexes(code, dataDir, id, table);
  Future<List<DbForeignKey>> foreignKeys(DbTableRef table) => bridge.foreignKeys(code, dataDir, id, table);
  Future<String> definition(DbTableRef table) => bridge.definition(code, dataDir, id, table);

  Future<DbGrid> browse(
    DbTableRef table, {
    String filter = '',
    String? orderBy,
    bool descending = false,
    int limit = pageSize,
    int offset = 0,
  }) => bridge.browse(
    code,
    dataDir,
    id,
    table,
    filter: filter,
    orderBy: orderBy,
    descending: descending,
    limit: limit,
    offset: offset,
  );

  Future<List<String>> find(
    DbTableRef table, {
    String filter = '',
    String sort = '',
    int limit = pageSize,
    int skip = 0,
  }) => bridge.find(code, dataDir, id, table, filter: filter, sort: sort, limit: limit, skip: skip);

  Future<List<DbOutcome>> query(String database, String text, {int limit = 1000}) =>
      bridge.query(code, dataDir, id, database, text, limit);

  Future<void> cancel() => bridge.cancel(id);

  Future<List<DbStatement>> plan(DbTableRef table, List<DbRowChange> changes) =>
      bridge.plan(code, dataDir, id, table, changes);

  Future<List<DbStatement>> planDocuments(DbTableRef table, List<DbDocumentChange> changes) =>
      bridge.planDocuments(code, dataDir, id, table, changes);

  Future<List<DbStatement>> planAdmin(DbAdmin request) => bridge.planAdmin(code, dataDir, id, request);

  Future<List<DbOutcome>> execute(List<DbStatement> statements) => bridge.execute(code, dataDir, id, statements);

  Future<List<DbUser>> users() => bridge.users(code, dataDir, id);
  Future<List<String>> privileges(DbUserRef user) => bridge.privileges(code, dataDir, id, user);
  Future<String> runCommand(String database, String command) => bridge.runCommand(code, dataDir, id, database, command);
  Future<void> export(DbGrid grid, String format, String path) => bridge.export(grid, format, path);
  String documentId(String document) => bridge.documentId(document);
}

/// Rows read at once.
const pageSize = 50;

/// A table reference.
DbTableRef tableRef(String database, String? schema, String name) =>
    DbTableRef(database: database, schema: schema, name: name);

/// The monospace style of statements, values and JSON.
TextStyle monospace(BuildContext context, {double? size}) => TextStyle(
  fontFamily: 'monospace',
  fontSize: size ?? 13,
  height: 1.35,
  color: Theme.of(context).colorScheme.onSurface,
);

/// What went wrong, in the user's words.
String dbFailureText(DbFailure failure, AppLocalizations text) {
  final message = failure.message.split('\n').first;
  return switch (failure.kind) {
    'unreachable' => text.readUnreachable,
    'login' => text.dbLogin,
    'tls' => text.dbTls(message),
    'host_key' => text.dbHostKey,
    'ssh_login' => text.dbSshLogin,
    'tunnel' => text.dbTunnel(message),
    'statement' => failure.code.isEmpty ? message : text.dbStatement(message, failure.code),
    'refused' || 'other' => message,
    'cancelled' => text.dbCancelled,
    'tunnel_jump' => text.dbTunnelJump,
    'tunnel_agent' => text.dbTunnelAgent,
    'tunnel_no_credentials' => text.dbTunnelNoCredentials,
    'tunnel_missing' => text.dbTunnelMissing,
    'tunnel_not_supported' => text.dbTunnelNotSsh,
    'missing' => text.readMissing,
    'not_supported' => text.filesNotSupported,
    _ => text.readOther(message),
  };
}

/// Anything a database call throws, in words.
String dbErrorText(Object error, AppLocalizations text) =>
    error is DbFailure ? dbFailureText(error, text) : text.readOther('$error');

/// Shows both keys of the tunnel's SSH server, and trusts the new one when
/// the user says so. True when trusted.
Future<bool> trustTunnelKey(BuildContext context, DbClient client, DbFailure failure) async {
  final text = AppLocalizations.of(context);
  final theme = Theme.of(context);
  final mono = theme.textTheme.bodySmall?.copyWith(fontFamily: 'monospace');
  final trust = await showDialog<bool>(
    context: context,
    builder: (context) => AlertDialog(
      icon: Icon(Icons.gpp_maybe_outlined, color: theme.colorScheme.error),
      title: Text(text.hostKeyTitle),
      content: SingleChildScrollView(
        child: Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Text(text.hostKeyBody),
            const SizedBox(height: 12),
            Text(text.hostKeyKnown, style: theme.textTheme.labelMedium),
            SelectableText(failure.expectedKey, style: mono),
            const SizedBox(height: 8),
            Text(text.hostKeySeen, style: theme.textTheme.labelMedium),
            SelectableText(failure.seenKey, style: mono),
          ],
        ),
      ),
      actions: [
        TextButton(onPressed: () => Navigator.pop(context, false), child: Text(text.cancel)),
        FilledButton(onPressed: () => Navigator.pop(context, true), child: Text(text.hostKeyTrust)),
      ],
    ),
  );
  if (trust != true) return false;
  await client.trust(failure.seenKey);
  return true;
}

/// A failure in place of a screen's content, with a way to try again (and
/// to trust a tunnel's new key).
class DbFailureView extends StatelessWidget {
  const DbFailureView({super.key, required this.error, required this.client, required this.retry});

  final Object error;
  final DbClient client;
  final VoidCallback retry;

  @override
  Widget build(BuildContext context) {
    final text = AppLocalizations.of(context);
    final theme = Theme.of(context);
    final failure = error is DbFailure ? error as DbFailure : null;
    return Center(
      child: Padding(
        padding: const EdgeInsets.all(24),
        child: Column(
          mainAxisSize: MainAxisSize.min,
          children: [
            Icon(Icons.error_outline, size: 40, color: theme.colorScheme.error),
            const SizedBox(height: 12),
            Text(dbErrorText(error, text), textAlign: TextAlign.center),
            const SizedBox(height: 16),
            Wrap(
              spacing: 8,
              alignment: WrapAlignment.center,
              children: [
                if (failure?.kind == 'host_key')
                  OutlinedButton.icon(
                    icon: const Icon(Icons.key),
                    label: Text(text.readHostKeyAction),
                    onPressed: () async {
                      if (await trustTunnelKey(context, client, failure!)) retry();
                    },
                  ),
                FilledButton.tonal(onPressed: retry, child: Text(text.dbRetry)),
              ],
            ),
          ],
        ),
      ),
    );
  }
}

/// Plans a change, shows its statements, and runs them when the user says
/// so. True when they ran; a failure is shown in the sheet.
Future<bool> reviewAndRun(
  BuildContext context,
  DbClient client,
  Future<List<DbStatement>> Function() plan, {
  bool destructive = false,
  String secret = '',
}) async {
  final text = AppLocalizations.of(context);
  List<DbStatement> statements;
  try {
    statements = await plan();
  } catch (error) {
    if (context.mounted) await showFailure(context, error);
    return false;
  }
  if (!context.mounted) return false;
  final ran = await showModalBottomSheet<bool>(
    context: context,
    isScrollControlled: true,
    showDragHandle: true,
    builder: (context) =>
        _ReviewSheet(client: client, statements: statements, destructive: destructive, secret: secret),
  );
  if (ran == true && context.mounted) tell(context, text.dbApplied);
  return ran == true;
}

/// A failure in a dialog.
Future<void> showFailure(BuildContext context, Object error) {
  final text = AppLocalizations.of(context);
  return showDialog<void>(
    context: context,
    builder: (context) => AlertDialog(
      icon: Icon(Icons.error_outline, color: Theme.of(context).colorScheme.error),
      content: SelectableText(dbErrorText(error, text)),
      actions: [TextButton(onPressed: () => Navigator.pop(context), child: Text(text.close))],
    ),
  );
}

class _ReviewSheet extends StatefulWidget {
  const _ReviewSheet({required this.client, required this.statements, required this.destructive, this.secret = ''});

  final DbClient client;
  final List<DbStatement> statements;
  final bool destructive;

  /// A password in the statements, shown as dots.
  final String secret;

  @override
  State<_ReviewSheet> createState() => _ReviewSheetState();
}

class _ReviewSheetState extends State<_ReviewSheet> {
  bool _running = false;
  Object? _error;

  Future<void> _run() async {
    setState(() {
      _running = true;
      _error = null;
    });
    try {
      await widget.client.execute(widget.statements);
      if (mounted) Navigator.pop(context, true);
    } catch (error) {
      if (mounted) {
        setState(() {
          _running = false;
          _error = error;
        });
      }
    }
  }

  @override
  Widget build(BuildContext context) {
    final text = AppLocalizations.of(context);
    final theme = Theme.of(context);
    final error = _error;
    return SafeArea(
      child: ConstrainedBox(
        constraints: BoxConstraints(maxHeight: MediaQuery.sizeOf(context).height * 0.8),
        child: Padding(
          padding: const EdgeInsets.fromLTRB(16, 0, 16, 16),
          child: Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              Text(text.dbReviewTitle(widget.statements.length), style: theme.textTheme.titleMedium),
              const SizedBox(height: 4),
              Text(switch ((
                widget.statements.length == 1,
                widget.statements.every((statement) => statement.transactional),
              )) {
                (true, true) => text.dbReviewOne,
                (true, false) => text.dbReviewOneNoTransaction,
                (false, true) => text.dbReviewTransaction,
                (false, false) => text.dbReviewNoTransaction,
              }, style: theme.textTheme.bodySmall?.copyWith(color: theme.colorScheme.onSurfaceVariant)),
              const SizedBox(height: 12),
              Flexible(
                child: ListView.separated(
                  shrinkWrap: true,
                  itemCount: widget.statements.length,
                  separatorBuilder: (_, _) => const SizedBox(height: 8),
                  itemBuilder: (context, index) {
                    final statement = widget.statements[index];
                    return Container(
                      key: Key('statement-$index'),
                      padding: const EdgeInsets.all(10),
                      decoration: BoxDecoration(
                        color: theme.colorScheme.surfaceContainerHighest,
                        borderRadius: BorderRadius.circular(8),
                      ),
                      child: SelectableText(
                        widget.secret.isEmpty ? statement.text : statement.text.replaceAll(widget.secret, '••••••'),
                        style: monospace(context, size: 12.5),
                      ),
                    );
                  },
                ),
              ),
              if (error != null) ...[
                const SizedBox(height: 12),
                Text(dbErrorText(error, text), style: TextStyle(color: theme.colorScheme.error)),
              ],
              const SizedBox(height: 16),
              Row(
                mainAxisAlignment: MainAxisAlignment.end,
                children: [
                  TextButton(
                    onPressed: _running ? null : () => Navigator.pop(context, false),
                    child: Text(text.cancel),
                  ),
                  const SizedBox(width: 8),
                  FilledButton.icon(
                    key: const Key('run-statements'),
                    style: widget.destructive
                        ? FilledButton.styleFrom(
                            backgroundColor: theme.colorScheme.error,
                            foregroundColor: theme.colorScheme.onError,
                          )
                        : null,
                    icon: _running
                        ? const SizedBox.square(dimension: 16, child: CircularProgressIndicator(strokeWidth: 2))
                        : const Icon(Icons.play_arrow),
                    label: Text(text.dbRun),
                    onPressed: _running ? null : _run,
                  ),
                ],
              ),
            ],
          ),
        ),
      ),
    );
  }
}

/// Asks before something that cannot be undone.
Future<bool> confirm(BuildContext context, String message, {String? action}) async {
  final text = AppLocalizations.of(context);
  final theme = Theme.of(context);
  final yes = await showDialog<bool>(
    context: context,
    builder: (context) => AlertDialog(
      icon: Icon(Icons.warning_amber_rounded, color: theme.colorScheme.error),
      content: Text(message),
      actions: [
        TextButton(onPressed: () => Navigator.pop(context, false), child: Text(text.cancel)),
        FilledButton(
          style: FilledButton.styleFrom(
            backgroundColor: theme.colorScheme.error,
            foregroundColor: theme.colorScheme.onError,
          ),
          onPressed: () => Navigator.pop(context, true),
          child: Text(action ?? text.dbContinue),
        ),
      ],
    ),
  );
  return yes == true;
}

/// Asks for one line of text.
Future<String?> askText(BuildContext context, {required String title, String? label, String initial = ''}) {
  final text = AppLocalizations.of(context);
  final field = TextEditingController(text: initial);
  return showDialog<String>(
    context: context,
    builder: (context) => AlertDialog(
      title: Text(title),
      content: TextField(
        controller: field,
        autofocus: true,
        decoration: InputDecoration(labelText: label),
        onSubmitted: (value) => Navigator.pop(context, value.trim()),
      ),
      actions: [
        TextButton(onPressed: () => Navigator.pop(context), child: Text(text.cancel)),
        FilledButton(onPressed: () => Navigator.pop(context, field.text.trim()), child: Text(text.ok)),
      ],
    ),
  );
}

/// Rows as a grid: the header stays while the rows scroll, and the whole
/// scrolls sideways. NULL reads apart from an empty string. A tap on a row
/// calls [onTapRow].
class DbGridView extends StatelessWidget {
  const DbGridView({super.key, required this.grid, this.onTapRow, this.marked = const {}, this.shrinkWrap = false});

  final DbGrid grid;
  final void Function(int index)? onTapRow;

  /// Rows with a pending change.
  final Set<int> marked;

  /// Inside another scrolling list (the console's results).
  final bool shrinkWrap;

  static const _rowHeight = 40.0;

  List<double> _widths() => [
    for (final (index, column) in grid.columns.indexed)
      () {
        var longest = column.name.length + (column.primaryKey ? 3 : 0);
        for (final row in grid.rows.take(60)) {
          final value = index < row.length ? row[index] : null;
          final length = value == null ? 4 : value.length;
          if (length > longest) longest = length;
        }
        return (longest * 8.0 + 28).clamp(64.0, 260.0);
      }(),
  ];

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final widths = _widths();
    final total = widths.fold<double>(0, (sum, width) => sum + width);
    final muted = theme.textTheme.bodySmall?.copyWith(
      color: theme.colorScheme.onSurfaceVariant,
      fontStyle: FontStyle.italic,
    );
    Widget cell(String? value, double width, {TextStyle? style}) => SizedBox(
      width: width,
      child: Padding(
        padding: const EdgeInsets.symmetric(horizontal: 8),
        child: Text(
          value ?? 'NULL',
          maxLines: 1,
          overflow: TextOverflow.ellipsis,
          style: value == null ? muted : style,
        ),
      ),
    );
    final header = Container(
      height: 36,
      color: theme.colorScheme.surfaceContainerHighest,
      child: Row(
        children: [
          for (final (index, column) in grid.columns.indexed)
            SizedBox(
              width: widths[index],
              child: Padding(
                padding: const EdgeInsets.symmetric(horizontal: 8),
                child: Row(
                  children: [
                    if (column.primaryKey) ...[
                      Icon(Icons.key, size: 14, color: theme.colorScheme.primary),
                      const SizedBox(width: 4),
                    ],
                    Flexible(
                      child: Text(
                        column.name,
                        maxLines: 1,
                        overflow: TextOverflow.ellipsis,
                        style: theme.textTheme.labelLarge,
                      ),
                    ),
                  ],
                ),
              ),
            ),
        ],
      ),
    );
    Widget row(int index) {
      final values = grid.rows[index];
      return InkWell(
        key: Key('row-$index'),
        onTap: onTapRow == null ? null : () => onTapRow!(index),
        child: Container(
          height: _rowHeight,
          decoration: BoxDecoration(
            color: marked.contains(index) ? theme.colorScheme.tertiaryContainer : null,
            border: Border(bottom: BorderSide(color: theme.colorScheme.outlineVariant.withValues(alpha: 0.5))),
          ),
          child: Row(
            children: [
              for (final (column, width) in widths.indexed)
                cell(column < values.length ? values[column] : null, width, style: theme.textTheme.bodyMedium),
            ],
          ),
        ),
      );
    }

    final body = shrinkWrap
        ? Column(children: [for (var index = 0; index < grid.rows.length; index++) row(index)])
        : ListView.builder(itemCount: grid.rows.length, itemBuilder: (context, index) => row(index));
    return Scrollbar(
      child: SingleChildScrollView(
        scrollDirection: Axis.horizontal,
        child: SizedBox(
          width: total,
          child: Column(
            mainAxisSize: shrinkWrap ? MainAxisSize.min : MainAxisSize.max,
            children: [
              header,
              if (shrinkWrap) body else Expanded(child: body),
            ],
          ),
        ),
      ),
    );
  }
}

/// A database server's kind, in a few words.
String dbKindName(String kind) => switch (kind) {
  'mysql' => 'MySQL / MariaDB',
  'postgres' => 'PostgreSQL',
  'mongodb' => 'MongoDB',
  _ => kind,
};

/// The icon of a kind of table.
IconData tableIcon(String kind) => switch (kind) {
  'view' || 'materialized_view' => Icons.visibility_outlined,
  'collection' => Icons.data_object,
  _ => Icons.table_chart_outlined,
};
