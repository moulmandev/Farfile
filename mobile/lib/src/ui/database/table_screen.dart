// A table on the phone: its rows (a WHERE filter, an order, pages of 50, a
// tap to edit a row; changes wait in a bar until reviewed as statements),
// and its structure (columns, indexes, foreign keys and the CREATE
// statement, each changed through a form). A MongoDB collection shows its
// documents as JSON instead, and its indexes.

import 'dart:convert';

import 'package:flutter/material.dart';

import '../../../l10n/app_localizations.dart';
import '../../bridge.dart';
import '../format.dart';
import 'common.dart';
import 'forms.dart';
import 'query_screen.dart';

class TableScreen extends StatelessWidget {
  const TableScreen({super.key, required this.client, required this.server, required this.table, this.view = false});

  final DbClient client;
  final DbServer server;
  final DbTableRef table;

  /// A view: rows only, nothing to edit.
  final bool view;

  @override
  Widget build(BuildContext context) {
    final text = AppLocalizations.of(context);
    final mongo = server.kind == 'mongodb';
    return DefaultTabController(
      length: 2,
      child: Scaffold(
        appBar: AppBar(
          title: Text(table.name),
          actions: [
            IconButton(
              tooltip: text.dbConsole,
              icon: const Icon(Icons.terminal),
              onPressed: () => Navigator.of(context).push(
                MaterialPageRoute(
                  builder: (_) => QueryScreen(client: client, server: server, database: table.database),
                ),
              ),
            ),
          ],
          bottom: TabBar(
            tabs: [
              Tab(text: mongo ? text.dbDocuments : text.dbData),
              Tab(text: mongo ? text.dbIndexes : text.dbStructure),
            ],
          ),
        ),
        body: TabBarView(
          children: mongo
              ? [DocumentsTab(client: client, table: table), StructureTab(client: client, server: server, table: table)]
              : [
                  DataTab(client: client, table: table, readOnly: view),
                  StructureTab(client: client, server: server, table: table, readOnly: view),
                ],
        ),
      ),
    );
  }
}

/// A change of a row waiting to be applied.
class _Pending {
  _Pending(this.change, this.row);

  final DbRowChange change;

  /// The row it is about; none for a new row.
  final int? row;
}

class DataTab extends StatefulWidget {
  const DataTab({super.key, required this.client, required this.table, this.readOnly = false});

  final DbClient client;
  final DbTableRef table;
  final bool readOnly;

  @override
  State<DataTab> createState() => _DataTabState();
}

class _DataTabState extends State<DataTab> with AutomaticKeepAliveClientMixin {
  DbGrid? _grid;
  Object? _error;
  bool _loading = false;
  final _filter = TextEditingController();
  String? _orderBy;
  bool _descending = false;
  int _offset = 0;
  final _pending = <_Pending>[];

  @override
  bool get wantKeepAlive => true;

  @override
  void initState() {
    super.initState();
    _load();
  }

  Future<void> _load() async {
    setState(() {
      _loading = true;
      _error = null;
    });
    try {
      final grid = await widget.client.browse(
        widget.table,
        filter: _filter.text.trim(),
        orderBy: _orderBy,
        descending: _descending,
        offset: _offset,
      );
      if (mounted) {
        setState(() {
          _grid = grid;
          _loading = false;
        });
      }
    } catch (error) {
      if (mounted) {
        setState(() {
          _error = error;
          _loading = false;
        });
      }
    }
  }

  List<DbCell> _key(DbGrid grid, int row) => [
    for (final (index, column) in grid.columns.indexed)
      if (column.primaryKey) _cell(column.name, grid.rows[row][index]),
  ];

  DbCell _cell(String column, String? value) =>
      DbCell(column: column, kind: value == null ? 'null' : 'text', text: value ?? '');

  Future<void> _edit(int? row) async {
    final grid = _grid;
    if (grid == null) return;
    final text = AppLocalizations.of(context);
    if (widget.readOnly) {
      if (row != null) await _showRow(grid, row);
      return;
    }
    final keyed = grid.columns.any((column) => column.primaryKey);
    if (!keyed) {
      tell(context, text.dbNoPrimaryKey);
      if (row != null) await _showRow(grid, row);
      return;
    }
    final result = await Navigator.of(context).push<_RowEdit>(
      MaterialPageRoute(
        fullscreenDialog: true,
        builder: (_) => _RowEditor(grid: grid, row: row),
      ),
    );
    if (result == null || !mounted) return;
    setState(() {
      if (result.delete && row != null) {
        _pending.add(_Pending(DbRowChange(kind: 'delete', key: _key(grid, row), values: const []), row));
      } else if (row == null) {
        _pending.add(_Pending(DbRowChange(kind: 'insert', key: const [], values: result.values), null));
      } else if (result.values.isNotEmpty) {
        _pending.add(_Pending(DbRowChange(kind: 'update', key: _key(grid, row), values: result.values), row));
      }
    });
  }

  Future<void> _showRow(DbGrid grid, int row) => showModalBottomSheet<void>(
    context: context,
    isScrollControlled: true,
    showDragHandle: true,
    builder: (context) => SafeArea(
      child: ListView(
        shrinkWrap: true,
        padding: const EdgeInsets.fromLTRB(16, 0, 16, 16),
        children: [
          for (final (index, column) in grid.columns.indexed)
            ListTile(
              contentPadding: EdgeInsets.zero,
              title: Text(column.name, style: Theme.of(context).textTheme.labelLarge),
              subtitle: SelectableText(grid.rows[row][index] ?? 'NULL', style: monospace(context)),
            ),
        ],
      ),
    ),
  );

  Future<void> _apply() async {
    final client = widget.client;
    final changes = [for (final pending in _pending) pending.change];
    final ran = await reviewAndRun(
      context,
      client,
      () => client.plan(widget.table, changes),
      destructive: changes.any((change) => change.kind == 'delete'),
    );
    if (!ran || !mounted) return;
    setState(_pending.clear);
    await _load();
  }

  Future<void> _sort() async {
    final grid = _grid;
    if (grid == null) return;
    final text = AppLocalizations.of(context);
    final chosen = await showModalBottomSheet<(String?, bool)>(
      context: context,
      showDragHandle: true,
      builder: (context) => SafeArea(
        child: ListView(
          shrinkWrap: true,
          children: [
            ListTile(
              leading: const Icon(Icons.key),
              title: Text(text.dbOrderByKey),
              selected: _orderBy == null,
              onTap: () => Navigator.pop(context, (null, false)),
            ),
            for (final column in grid.columns) ...[
              ListTile(
                leading: const Icon(Icons.arrow_upward),
                title: Text(column.name),
                selected: _orderBy == column.name && !_descending,
                onTap: () => Navigator.pop(context, (column.name, false)),
              ),
              ListTile(
                leading: const Icon(Icons.arrow_downward),
                title: Text(column.name),
                selected: _orderBy == column.name && _descending,
                onTap: () => Navigator.pop(context, (column.name, true)),
              ),
            ],
          ],
        ),
      ),
    );
    if (chosen == null) return;
    _orderBy = chosen.$1;
    _descending = chosen.$2;
    _offset = 0;
    await _load();
  }

  @override
  Widget build(BuildContext context) {
    super.build(context);
    final text = AppLocalizations.of(context);
    final theme = Theme.of(context);
    final grid = _grid;
    final marked = {
      for (final pending in _pending)
        if (pending.row != null) pending.row!,
    };
    final total = grid?.totalEstimate?.toInt();
    return Scaffold(
      floatingActionButton: widget.readOnly || grid == null
          ? null
          : FloatingActionButton(
              key: const Key('add-row'),
              tooltip: text.dbAddRow,
              onPressed: () => _edit(null),
              child: const Icon(Icons.add),
            ),
      // The pages, and the changes waiting, under the rows and above the
      // system's navigation.
      bottomNavigationBar: grid == null && _pending.isEmpty
          ? null
          : SafeArea(
              child: Column(
                mainAxisSize: MainAxisSize.min,
                children: [
                  if (grid != null)
                    PageBar(
                      label: text.dbPage(
                        _offset + 1,
                        _offset + grid.rows.length,
                        total == null ? '' : text.dbAbout(total),
                      ),
                      onPrevious: _offset == 0
                          ? null
                          : () {
                              _offset = (_offset - pageSize).clamp(0, _offset);
                              _load();
                            },
                      onNext: grid.rows.length < pageSize
                          ? null
                          : () {
                              _offset += pageSize;
                              _load();
                            },
                    ),
                  if (_pending.isNotEmpty)
                    Material(
                      color: theme.colorScheme.tertiaryContainer,
                      child: Padding(
                        padding: const EdgeInsets.symmetric(horizontal: 16, vertical: 8),
                        child: Row(
                          children: [
                            Expanded(child: Text(text.dbPending(_pending.length))),
                            TextButton(onPressed: () => setState(_pending.clear), child: Text(text.cancel)),
                            FilledButton(
                              key: const Key('review-changes'),
                              onPressed: _apply,
                              child: Text(text.dbReview),
                            ),
                          ],
                        ),
                      ),
                    ),
                ],
              ),
            ),
      body: Column(
        children: [
          Padding(
            padding: const EdgeInsets.fromLTRB(12, 8, 4, 4),
            child: Row(
              children: [
                Expanded(
                  child: TextField(
                    key: const Key('row-filter'),
                    controller: _filter,
                    style: monospace(context),
                    decoration: InputDecoration(
                      isDense: true,
                      prefixIcon: Padding(
                        padding: const EdgeInsets.only(left: 12, right: 8),
                        child: Text('WHERE', style: monospace(context).copyWith(color: theme.colorScheme.primary)),
                      ),
                      prefixIconConstraints: const BoxConstraints(minWidth: 0, minHeight: 0),
                      hintText: "name LIKE 'A%'",
                      border: const OutlineInputBorder(),
                    ),
                    onSubmitted: (_) {
                      _offset = 0;
                      _load();
                    },
                  ),
                ),
                IconButton(tooltip: text.dbSort, icon: const Icon(Icons.sort), onPressed: _sort),
                IconButton(tooltip: text.dbRefresh, icon: const Icon(Icons.refresh), onPressed: _load),
              ],
            ),
          ),
          if (_loading) const LinearProgressIndicator(minHeight: 2),
          Expanded(
            child: _error != null
                ? DbFailureView(error: _error!, client: widget.client, retry: _load)
                : grid == null
                ? const SizedBox.shrink()
                : grid.rows.isEmpty
                ? EmptyState(icon: Icons.table_rows_outlined, title: text.dbNoRows)
                : DbGridView(grid: grid, marked: marked, onTapRow: _edit),
          ),
        ],
      ),
    );
  }
}

/// Which rows or documents are shown, and the way to the pages around.
class PageBar extends StatelessWidget {
  const PageBar({super.key, required this.label, this.onPrevious, this.onNext});

  final String label;
  final VoidCallback? onPrevious;
  final VoidCallback? onNext;

  @override
  Widget build(BuildContext context) {
    final text = AppLocalizations.of(context);
    return Padding(
      padding: const EdgeInsets.only(left: 16, right: 4),
      child: Row(
        children: [
          Expanded(child: Text(label, style: Theme.of(context).textTheme.bodySmall)),
          IconButton(tooltip: text.dbPrevious, icon: const Icon(Icons.chevron_left), onPressed: onPrevious),
          IconButton(tooltip: text.dbNext, icon: const Icon(Icons.chevron_right), onPressed: onNext),
        ],
      ),
    );
  }
}

/// What the row editor gives back: the values changed (or of a new row),
/// or the row to delete.
class _RowEdit {
  _RowEdit(this.values, {this.delete = false});

  final List<DbCell> values;
  final bool delete;
}

class _RowEditor extends StatefulWidget {
  const _RowEditor({required this.grid, required this.row});

  final DbGrid grid;

  /// None for a new row.
  final int? row;

  @override
  State<_RowEditor> createState() => _RowEditorState();
}

class _RowEditorState extends State<_RowEditor> {
  late final List<TextEditingController> _fields;

  /// What a field shows while it holds NULL or DEFAULT: nothing but its hint.
  late final List<TextEditingController> _blanks;
  late final List<FocusNode> _focus;

  /// `null`, `default` or `text`, per column.
  late final List<String> _kinds;

  @override
  void initState() {
    super.initState();
    final row = widget.row;
    _fields = [
      for (var index = 0; index < widget.grid.columns.length; index++)
        TextEditingController(text: row == null ? '' : widget.grid.rows[row][index] ?? ''),
    ];
    _kinds = [
      for (var index = 0; index < widget.grid.columns.length; index++)
        row == null ? 'default' : (widget.grid.rows[row][index] == null ? 'null' : 'text'),
    ];
    _blanks = [for (var index = 0; index < widget.grid.columns.length; index++) TextEditingController()];
    _focus = [for (var index = 0; index < widget.grid.columns.length; index++) FocusNode()];
  }

  @override
  void dispose() {
    for (final controller in [..._fields, ..._blanks]) {
      controller.dispose();
    }
    for (final node in _focus) {
      node.dispose();
    }
    super.dispose();
  }

  /// A tap on a field holding NULL or DEFAULT gives it a value to type.
  void _type(int index) {
    setState(() => _kinds[index] = 'text');
    WidgetsBinding.instance.addPostFrameCallback((_) => _focus[index].requestFocus());
  }

  void _keep() {
    final row = widget.row;
    final values = <DbCell>[];
    for (final (index, column) in widget.grid.columns.indexed) {
      final kind = _kinds[index];
      final value = _fields[index].text;
      if (row == null) {
        if (kind == 'default') continue;
      } else {
        final before = widget.grid.rows[row][index];
        final unchanged = kind == 'null' ? before == null : (before != null && before == value);
        if (unchanged) continue;
      }
      values.add(DbCell(column: column.name, kind: kind, text: kind == 'text' ? value : ''));
    }
    Navigator.pop(context, _RowEdit(values));
  }

  @override
  Widget build(BuildContext context) {
    final text = AppLocalizations.of(context);
    final theme = Theme.of(context);
    final row = widget.row;
    return Scaffold(
      appBar: AppBar(
        title: Text(row == null ? text.dbNewRow : text.dbEditRow),
        actions: [
          if (row != null)
            IconButton(
              key: const Key('delete-row'),
              tooltip: text.dbDeleteRow,
              icon: Icon(Icons.delete_outline, color: theme.colorScheme.error),
              onPressed: () => Navigator.pop(context, _RowEdit(const [], delete: true)),
            ),
          TextButton(key: const Key('keep-row'), onPressed: _keep, child: Text(text.dbKeep)),
        ],
      ),
      body: ListView(
        padding: EdgeInsets.fromLTRB(16, 16, 16, 16 + MediaQuery.paddingOf(context).bottom),
        children: [
          for (final (index, column) in widget.grid.columns.indexed)
            Padding(
              padding: const EdgeInsets.only(bottom: 12),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  GestureDetector(
                    behavior: HitTestBehavior.opaque,
                    onTap: _kinds[index] == 'text' ? null : () => _type(index),
                    child: TextField(
                      key: Key('field-${column.name}'),
                      controller: _kinds[index] == 'text' ? _fields[index] : _blanks[index],
                      focusNode: _focus[index],
                      enabled: _kinds[index] == 'text',
                      maxLines: null,
                      style: monospace(context),
                      decoration: InputDecoration(
                        labelText: column.primaryKey ? '${column.name} 🔑' : column.name,
                        floatingLabelBehavior: FloatingLabelBehavior.always,
                        // What goes in instead of a value.
                        hintText: switch (_kinds[index]) {
                          'null' => 'NULL',
                          'default' => 'DEFAULT',
                          _ => null,
                        },
                        border: const OutlineInputBorder(),
                      ),
                    ),
                  ),
                  const SizedBox(height: 4),
                  Row(
                    children: [
                      Expanded(
                        child: Text(
                          column.dataType,
                          style: theme.textTheme.bodySmall?.copyWith(color: theme.colorScheme.onSurfaceVariant),
                        ),
                      ),
                      for (final (kind, label) in [
                        ('text', text.dbValue),
                        ('null', 'NULL'),
                        if (row == null) ('default', text.dbDefault),
                      ])
                        Padding(
                          padding: const EdgeInsets.only(left: 6),
                          child: ChoiceChip(
                            label: Text(label),
                            showCheckmark: false,
                            visualDensity: VisualDensity.compact,
                            materialTapTargetSize: MaterialTapTargetSize.shrinkWrap,
                            selected: _kinds[index] == kind,
                            onSelected: (_) => setState(() => _kinds[index] = kind),
                          ),
                        ),
                    ],
                  ),
                ],
              ),
            ),
        ],
      ),
    );
  }
}

/// The documents of a MongoDB collection, as JSON.
class DocumentsTab extends StatefulWidget {
  const DocumentsTab({super.key, required this.client, required this.table});

  final DbClient client;
  final DbTableRef table;

  @override
  State<DocumentsTab> createState() => _DocumentsTabState();
}

class _DocumentsTabState extends State<DocumentsTab> with AutomaticKeepAliveClientMixin {
  List<String>? _documents;
  Object? _error;
  bool _loading = false;
  final _filter = TextEditingController();
  final _sort = TextEditingController();
  int _skip = 0;

  @override
  bool get wantKeepAlive => true;

  @override
  void initState() {
    super.initState();
    _load();
  }

  Future<void> _load() async {
    setState(() {
      _loading = true;
      _error = null;
    });
    try {
      final documents = await widget.client.find(
        widget.table,
        filter: _filter.text.trim(),
        sort: _sort.text.trim(),
        skip: _skip,
      );
      if (mounted) {
        setState(() {
          _documents = documents;
          _loading = false;
        });
      }
    } catch (error) {
      if (mounted) {
        setState(() {
          _error = error;
          _loading = false;
        });
      }
    }
  }

  Future<void> _edit(String? document) async {
    final edited = await Navigator.of(context).push<_DocumentEdit>(
      MaterialPageRoute(fullscreenDialog: true, builder: (_) => _DocumentEditor(document: document)),
    );
    if (edited == null || !mounted) return;
    // The documents come in the shell's form (`ObjectId("…")`): the Rust
    // side reads their `_id`.
    final id = document == null ? '' : widget.client.documentId(document);
    final change = DbDocumentChange(
      kind: edited.delete ? 'delete' : (document == null ? 'insert' : 'replace'),
      id: id,
      document: edited.document,
    );
    final client = widget.client;
    final ran = await reviewAndRun(
      context,
      client,
      () => client.planDocuments(widget.table, [change]),
      destructive: edited.delete,
    );
    if (ran) await _load();
  }

  @override
  Widget build(BuildContext context) {
    super.build(context);
    final text = AppLocalizations.of(context);
    final documents = _documents;
    return Scaffold(
      bottomNavigationBar: documents == null
          ? null
          : SafeArea(
              child: PageBar(
                label: text.dbPage(_skip + 1, _skip + documents.length, ''),
                onPrevious: _skip == 0
                    ? null
                    : () {
                        _skip = (_skip - pageSize).clamp(0, _skip);
                        _load();
                      },
                onNext: documents.length < pageSize
                    ? null
                    : () {
                        _skip += pageSize;
                        _load();
                      },
              ),
            ),
      floatingActionButton: FloatingActionButton(
        key: const Key('add-document'),
        tooltip: text.dbAddDocument,
        onPressed: () => _edit(null),
        child: const Icon(Icons.add),
      ),
      body: Column(
        children: [
          Padding(
            padding: const EdgeInsets.fromLTRB(12, 8, 4, 4),
            child: Row(
              children: [
                Expanded(
                  child: Column(
                    children: [
                      TextField(
                        key: const Key('document-filter'),
                        controller: _filter,
                        style: monospace(context),
                        decoration: InputDecoration(
                          isDense: true,
                          labelText: text.dbFilter,
                          hintText: '{"name": "Ada"}',
                          border: const OutlineInputBorder(),
                        ),
                        onSubmitted: (_) {
                          _skip = 0;
                          _load();
                        },
                      ),
                      const SizedBox(height: 6),
                      TextField(
                        controller: _sort,
                        style: monospace(context),
                        decoration: InputDecoration(
                          isDense: true,
                          labelText: text.dbSort,
                          hintText: '{"_id": -1}',
                          border: const OutlineInputBorder(),
                        ),
                        onSubmitted: (_) {
                          _skip = 0;
                          _load();
                        },
                      ),
                    ],
                  ),
                ),
                IconButton(tooltip: text.dbRefresh, icon: const Icon(Icons.refresh), onPressed: _load),
              ],
            ),
          ),
          if (_loading) const LinearProgressIndicator(minHeight: 2),
          Expanded(
            child: _error != null
                ? DbFailureView(error: _error!, client: widget.client, retry: _load)
                : documents == null
                ? const SizedBox.shrink()
                : documents.isEmpty
                ? EmptyState(icon: Icons.data_object, title: text.dbNoDocuments)
                : ListView.builder(
                    padding: const EdgeInsets.fromLTRB(12, 4, 12, 88),
                    itemCount: documents.length,
                    itemBuilder: (context, index) => Card(
                      key: Key('document-$index'),
                      child: InkWell(
                        onTap: () => _edit(documents[index]),
                        child: Padding(
                          padding: const EdgeInsets.all(12),
                          child: Text(
                            prettyJson(documents[index]),
                            maxLines: 12,
                            overflow: TextOverflow.ellipsis,
                            style: monospace(context, size: 12.5),
                          ),
                        ),
                      ),
                    ),
                  ),
          ),
        ],
      ),
    );
  }
}

/// A document laid out for reading; as it is when it is not plain JSON.
String prettyJson(String document) {
  try {
    return const JsonEncoder.withIndent('  ').convert(jsonDecode(document));
  } catch (_) {
    return document;
  }
}

class _DocumentEdit {
  _DocumentEdit(this.document, {this.delete = false});

  final String document;
  final bool delete;
}

class _DocumentEditor extends StatefulWidget {
  const _DocumentEditor({required this.document});

  /// None for a new document.
  final String? document;

  @override
  State<_DocumentEditor> createState() => _DocumentEditorState();
}

class _DocumentEditorState extends State<_DocumentEditor> {
  late final _field = TextEditingController(text: widget.document == null ? '{\n  \n}' : prettyJson(widget.document!));

  @override
  Widget build(BuildContext context) {
    final text = AppLocalizations.of(context);
    final theme = Theme.of(context);
    return Scaffold(
      appBar: AppBar(
        title: Text(widget.document == null ? text.dbNewDocument : text.dbEditDocument),
        actions: [
          if (widget.document != null)
            IconButton(
              key: const Key('delete-document'),
              tooltip: text.dbDeleteDocument,
              icon: Icon(Icons.delete_outline, color: theme.colorScheme.error),
              onPressed: () => Navigator.pop(context, _DocumentEdit('', delete: true)),
            ),
          TextButton(
            key: const Key('keep-document'),
            onPressed: () => Navigator.pop(context, _DocumentEdit(_field.text)),
            child: Text(text.dbReview),
          ),
        ],
      ),
      body: Padding(
        padding: const EdgeInsets.all(12),
        child: TextField(
          key: const Key('document-text'),
          controller: _field,
          maxLines: null,
          expands: true,
          textAlignVertical: TextAlignVertical.top,
          style: monospace(context),
          decoration: const InputDecoration(border: OutlineInputBorder()),
        ),
      ),
    );
  }
}

/// Columns, indexes, foreign keys and the definition of a table (MongoDB:
/// its indexes and options), each changed through a form.
class StructureTab extends StatefulWidget {
  const StructureTab({
    super.key,
    required this.client,
    required this.server,
    required this.table,
    this.readOnly = false,
  });

  final DbClient client;
  final DbServer server;
  final DbTableRef table;

  /// A view: its columns and definition, nothing to change.
  final bool readOnly;

  @override
  State<StructureTab> createState() => _StructureTabState();
}

class _StructureTabState extends State<StructureTab> with AutomaticKeepAliveClientMixin {
  List<DbColumn>? _columns;
  List<DbIndex>? _indexes;
  List<DbForeignKey>? _keys;
  String? _definition;
  Object? _error;

  bool get _mongo => widget.server.kind == 'mongodb';

  @override
  bool get wantKeepAlive => true;

  @override
  void initState() {
    super.initState();
    _load();
  }

  Future<void> _load() async {
    final client = widget.client;
    final table = widget.table;
    setState(() => _error = null);
    try {
      final columns = await client.columns(table);
      final indexes = await client.indexes(table);
      final keys = _mongo ? <DbForeignKey>[] : await client.foreignKeys(table);
      final definition = await client.definition(table);
      if (!mounted) return;
      setState(() {
        _columns = columns;
        _indexes = indexes;
        _keys = keys;
        _definition = definition;
      });
    } catch (error) {
      if (mounted) setState(() => _error = error);
    }
  }

  Future<void> _run(DbAdmin request, {bool destructive = false}) async {
    final client = widget.client;
    final ran = await reviewAndRun(context, client, () => client.planAdmin(request), destructive: destructive);
    if (ran) await _load();
  }

  Future<void> _alter(DbAlterOp operation, {bool destructive = false}) => _run(
    adminAction('alter_table', table: widget.table, operations: [operation]),
    destructive: destructive,
  );

  Future<void> _column(DbColumn column) async {
    final text = AppLocalizations.of(context);
    final action = await showModalBottomSheet<String>(
      context: context,
      showDragHandle: true,
      builder: (context) => SafeArea(
        child: Column(
          mainAxisSize: MainAxisSize.min,
          children: [
            ListTile(title: Text(column.name, style: Theme.of(context).textTheme.titleMedium)),
            ListTile(
              leading: const Icon(Icons.edit_outlined),
              title: Text(text.dbEditColumnAction),
              onTap: () => Navigator.pop(context, 'modify'),
            ),
            ListTile(
              leading: const Icon(Icons.drive_file_rename_outline),
              title: Text(text.dbRenameColumn),
              onTap: () => Navigator.pop(context, 'rename'),
            ),
            ListTile(
              leading: Icon(Icons.delete_outline, color: Theme.of(context).colorScheme.error),
              title: Text(text.dbDropColumn),
              onTap: () => Navigator.pop(context, 'drop'),
            ),
          ],
        ),
      ),
    );
    if (action == null || !mounted) return;
    switch (action) {
      case 'modify':
        final operation = await editColumn(context, kind: widget.server.kind, column: column);
        if (operation != null && mounted) await _alter(operation);
      case 'rename':
        final to = await askText(context, title: text.dbRenameColumn, label: text.dbNewName, initial: column.name);
        if (to != null && to.isNotEmpty && to != column.name && mounted) {
          await _alter(alterOp('rename_column', name: column.name, to: to));
        }
      case 'drop':
        if (await confirm(context, text.dbDropColumnConfirm(column.name), action: text.dbDrop) && mounted) {
          await _alter(alterOp('drop_column', name: column.name), destructive: true);
        }
    }
  }

  Future<void> _primaryKey() async {
    final text = AppLocalizations.of(context);
    final columns = _columns ?? const [];
    var chosen = [
      for (final column in columns)
        if (column.primaryKey) column.name,
    ];
    final result = await showDialog<List<String>>(
      context: context,
      builder: (context) => StatefulBuilder(
        builder: (context, setState) => AlertDialog(
          title: Text(text.dbPrimaryKey),
          content: Wrap(
            spacing: 6,
            runSpacing: 6,
            children: [
              for (final column in columns)
                FilterChip(
                  label: Text(column.name),
                  selected: chosen.contains(column.name),
                  onSelected: (on) =>
                      setState(() => on ? chosen = [...chosen, column.name] : chosen.remove(column.name)),
                ),
            ],
          ),
          actions: [
            TextButton(onPressed: () => Navigator.pop(context), child: Text(text.cancel)),
            FilledButton(onPressed: () => Navigator.pop(context, chosen), child: Text(text.dbReview)),
          ],
        ),
      ),
    );
    if (result == null || !mounted) return;
    await _alter(
      result.isEmpty ? alterOp('drop_primary_key') : alterOp('set_primary_key', columns: result),
      destructive: result.isEmpty,
    );
  }

  Widget _heading(String title, {VoidCallback? onAdd, String? addLabel}) {
    final theme = Theme.of(context);
    return Padding(
      padding: const EdgeInsets.fromLTRB(16, 16, 8, 4),
      child: Row(
        children: [
          Expanded(
            child: Text(title, style: theme.textTheme.titleSmall?.copyWith(color: theme.colorScheme.primary)),
          ),
          if (onAdd != null && !widget.readOnly)
            TextButton.icon(icon: const Icon(Icons.add, size: 18), label: Text(addLabel ?? ''), onPressed: onAdd),
        ],
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    super.build(context);
    final text = AppLocalizations.of(context);
    final theme = Theme.of(context);
    if (_error != null) return DbFailureView(error: _error!, client: widget.client, retry: _load);
    final columns = _columns;
    final indexes = _indexes;
    final keys = _keys;
    if (columns == null || indexes == null || keys == null) return const Center(child: CircularProgressIndicator());
    final muted = theme.textTheme.bodySmall?.copyWith(color: theme.colorScheme.onSurfaceVariant);
    final names = [for (final column in columns) column.name];
    return RefreshIndicator(
      onRefresh: _load,
      child: ListView(
        padding: EdgeInsets.only(bottom: 24 + MediaQuery.paddingOf(context).bottom),
        children: [
          if (!_mongo) ...[
            _heading(
              text.dbColumns,
              addLabel: text.dbAddColumn,
              onAdd: () async {
                final operation = await editColumn(context, kind: widget.server.kind);
                if (operation != null && mounted) await _alter(operation);
              },
            ),
            for (final column in columns)
              ListTile(
                key: Key('column-${column.name}'),
                dense: true,
                leading: Icon(
                  column.primaryKey ? Icons.key : Icons.view_column_outlined,
                  color: column.primaryKey ? theme.colorScheme.primary : null,
                ),
                title: Text(column.name),
                subtitle: Text(
                  [
                    column.dataType,
                    column.nullable ? 'NULL' : 'NOT NULL',
                    if (column.defaultValue != null) 'DEFAULT ${column.defaultValue}',
                    if (column.autoIncrement) text.dbAutoIncrement,
                    // MySQL's DEFAULT_GENERATED only says the default is an expression.
                    if (!column.autoIncrement && column.extra.replaceAll('DEFAULT_GENERATED', '').trim().isNotEmpty)
                      column.extra.replaceAll('DEFAULT_GENERATED', '').trim(),
                  ].join(' · '),
                  style: muted,
                ),
                onTap: widget.readOnly ? null : () => _column(column),
              ),
            if (!widget.readOnly)
              Align(
                alignment: Alignment.centerLeft,
                child: Padding(
                  padding: const EdgeInsets.symmetric(horizontal: 8),
                  child: TextButton.icon(
                    icon: const Icon(Icons.key, size: 18),
                    label: Text(text.dbPrimaryKeyAction),
                    onPressed: _primaryKey,
                  ),
                ),
              ),
          ] else ...[
            _heading(text.dbFields),
            for (final column in columns)
              ListTile(
                dense: true,
                title: Text(column.name),
                subtitle: Text(column.dataType, style: muted),
              ),
          ],
          _heading(
            text.dbIndexes,
            addLabel: text.dbAddIndex,
            onAdd: () async {
              final index = await newIndex(context, table: widget.table.name, columns: names, mongo: _mongo);
              if (index != null && mounted) {
                await _run(adminAction('create_index', table: widget.table, index: index));
              }
            },
          ),
          for (final index in indexes)
            ListTile(
              key: Key('index-${index.name}'),
              dense: true,
              leading: const Icon(Icons.bolt_outlined),
              title: Text(index.name),
              subtitle: Text(
                [
                  index.columns.join(', '),
                  if (index.primary) text.dbPrimaryKey else if (index.unique) text.dbUnique,
                ].join(' · '),
                style: muted,
              ),
              onTap: index.primary || widget.readOnly
                  ? null
                  : () async {
                      if (await confirm(context, text.dbDropIndexConfirm(index.name), action: text.dbDrop) && mounted) {
                        await _run(adminAction('drop_index', table: widget.table, name: index.name), destructive: true);
                      }
                    },
            ),
          if (!_mongo) ...[
            _heading(
              text.dbForeignKeys,
              addLabel: text.dbAddForeignKey,
              onAdd: () async {
                final key = await newForeignKey(context, table: widget.table, columns: names);
                if (key != null && mounted) {
                  await _run(adminAction('add_foreign_key', table: widget.table, foreignKey: key));
                }
              },
            ),
            for (final key in keys)
              ListTile(
                dense: true,
                leading: const Icon(Icons.link),
                title: Text(key.name),
                subtitle: Text(
                  '${key.columns.join(', ')} → ${key.references.name}(${key.referencedColumns.join(', ')})'
                  '${key.onDelete.isEmpty ? '' : ' · ON DELETE ${key.onDelete}'}',
                  style: muted,
                ),
                onTap: widget.readOnly
                    ? null
                    : () async {
                        if (await confirm(context, text.dbDropForeignKeyConfirm(key.name), action: text.dbDrop) &&
                            mounted) {
                          await _run(
                            adminAction('drop_foreign_key', table: widget.table, name: key.name),
                            destructive: true,
                          );
                        }
                      },
              ),
            if (keys.isEmpty)
              Padding(
                padding: const EdgeInsets.symmetric(horizontal: 16),
                child: Text('—', style: muted),
              ),
          ],
          ExpansionTile(
            title: Text(_mongo ? text.dbOptions : text.dbDefinition),
            children: [
              Padding(
                padding: const EdgeInsets.fromLTRB(16, 0, 16, 16),
                child: SelectableText(_definition ?? '', style: monospace(context, size: 12)),
              ),
            ],
          ),
        ],
      ),
    );
  }
}
