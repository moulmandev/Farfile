// The forms of the database client: a table to create, a column, an
// index, a foreign key. Each ends in a change of structure planned by the
// Rust side, shown, then run.

import 'package:flutter/material.dart';

import '../../../l10n/app_localizations.dart';
import '../../bridge.dart';
import '../format.dart';
import 'common.dart';

/// A change of structure or of users, with only what it needs.
DbAdmin adminAction(
  String action, {
  String name = '',
  DbTableRef? table,
  String to = '',
  List<DbColumnDef> columns = const [],
  List<String> primaryKey = const [],
  List<DbAlterOp> operations = const [],
  DbIndexDef? index,
  DbForeignKeyDef? foreignKey,
  DbUserRef? user,
  String password = '',
  List<String> privileges = const [],
  DbGrantTarget? on,
}) => DbAdmin(
  action: action,
  name: name,
  table: table,
  to: to,
  columns: columns,
  primaryKey: primaryKey,
  operations: operations,
  index: index,
  foreignKey: foreignKey,
  user: user,
  password: password,
  privileges: privileges,
  on_: on,
);

/// One change of a table's structure.
DbAlterOp alterOp(
  String kind, {
  String name = '',
  DbColumnDef? column,
  String to = '',
  List<String> columns = const [],
}) => DbAlterOp(kind: kind, name: name, column: column, to: to, columns: columns);

/// Asks for two lines of text.
Future<(String, String)?> askTwo(
  BuildContext context, {
  required String title,
  required String first,
  required String second,
}) {
  final text = AppLocalizations.of(context);
  final one = TextEditingController();
  final two = TextEditingController();
  return showDialog<(String, String)>(
    context: context,
    builder: (context) => AlertDialog(
      title: Text(title),
      content: Column(
        mainAxisSize: MainAxisSize.min,
        children: [
          TextField(
            controller: one,
            autofocus: true,
            decoration: InputDecoration(labelText: first),
          ),
          TextField(
            controller: two,
            decoration: InputDecoration(labelText: second),
          ),
        ],
      ),
      actions: [
        TextButton(onPressed: () => Navigator.pop(context), child: Text(text.cancel)),
        FilledButton(
          onPressed: () {
            if (one.text.trim().isEmpty || two.text.trim().isEmpty) return;
            Navigator.pop(context, (one.text.trim(), two.text.trim()));
          },
          child: Text(text.ok),
        ),
      ],
    ),
  );
}

/// The types offered for a new column; any other can be typed.
List<String> suggestedTypes(String kind) => switch (kind) {
  'postgres' => const [
    'integer',
    'bigint',
    'text',
    'varchar(255)',
    'boolean',
    'numeric(12,2)',
    'date',
    'timestamp with time zone',
    'jsonb',
    'uuid',
  ],
  _ => const ['int', 'bigint', 'varchar(255)', 'text', 'tinyint(1)', 'decimal(12,2)', 'date', 'datetime', 'json'],
};

/// A column as a form edits it.
class _ColumnDraft {
  _ColumnDraft({
    String name = '',
    String type = '',
    this.nullable = true,
    String defaultValue = '',
    this.autoIncrement = false,
    this.primaryKey = false,
  }) : name = TextEditingController(text: name),
       type = TextEditingController(text: type),
       defaultValue = TextEditingController(text: defaultValue);

  final TextEditingController name;
  final TextEditingController type;
  final TextEditingController defaultValue;
  bool nullable;
  bool autoIncrement;
  bool primaryKey;

  DbColumnDef get def => DbColumnDef(
    name: name.text.trim(),
    dataType: type.text.trim(),
    nullable: nullable && !primaryKey,
    defaultValue: defaultValue.text.trim().isEmpty ? null : defaultValue.text.trim(),
    autoIncrement: autoIncrement,
  );
}

/// The fields of one column.
class _ColumnFields extends StatefulWidget {
  const _ColumnFields({super.key, required this.draft, required this.kind, this.withPrimaryKey = false, this.onRemove});

  final _ColumnDraft draft;
  final String kind;
  final bool withPrimaryKey;
  final VoidCallback? onRemove;

  @override
  State<_ColumnFields> createState() => _ColumnFieldsState();
}

class _ColumnFieldsState extends State<_ColumnFields> {
  @override
  Widget build(BuildContext context) {
    final text = AppLocalizations.of(context);
    final draft = widget.draft;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Row(
          children: [
            Expanded(
              child: TextField(
                controller: draft.name,
                decoration: InputDecoration(labelText: text.dbColumnName),
              ),
            ),
            if (widget.onRemove != null)
              IconButton(tooltip: text.dbRemove, icon: const Icon(Icons.close), onPressed: widget.onRemove),
          ],
        ),
        TextField(
          controller: draft.type,
          decoration: InputDecoration(
            labelText: text.dbColumnType,
            // The usual types a tap away; any other can be typed.
            suffixIcon: PopupMenuButton<String>(
              tooltip: text.dbColumnTypes,
              icon: const Icon(Icons.arrow_drop_down),
              onSelected: (value) => setState(() => draft.type.text = value),
              itemBuilder: (context) => [
                for (final type in suggestedTypes(widget.kind)) PopupMenuItem(value: type, child: Text(type)),
              ],
            ),
          ),
        ),
        TextField(
          controller: draft.defaultValue,
          decoration: InputDecoration(labelText: text.dbColumnDefault, hintText: "0, 'none', CURRENT_TIMESTAMP"),
        ),
        Wrap(
          spacing: 8,
          children: [
            FilterChip(
              label: Text(text.dbNullable),
              selected: draft.nullable && !draft.primaryKey,
              onSelected: draft.primaryKey ? null : (value) => setState(() => draft.nullable = value),
            ),
            FilterChip(
              label: Text(text.dbAutoIncrement),
              selected: draft.autoIncrement,
              onSelected: (value) => setState(() => draft.autoIncrement = value),
            ),
            if (widget.withPrimaryKey)
              FilterChip(
                label: Text(text.dbPrimaryKey),
                selected: draft.primaryKey,
                onSelected: (value) => setState(() => draft.primaryKey = value),
              ),
          ],
        ),
      ],
    );
  }
}

/// A table to create: its name and columns, which make its primary key.
class CreateTableScreen extends StatefulWidget {
  const CreateTableScreen({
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
  State<CreateTableScreen> createState() => _CreateTableScreenState();
}

class _CreateTableScreenState extends State<CreateTableScreen> {
  final _name = TextEditingController();
  late final List<_ColumnDraft> _columns = [
    _ColumnDraft(
      name: 'id',
      type: widget.server.kind == 'postgres' ? 'integer' : 'int',
      nullable: false,
      autoIncrement: true,
      primaryKey: true,
    ),
    _ColumnDraft(type: widget.server.kind == 'postgres' ? 'text' : 'varchar(255)'),
  ];

  Future<void> _create() async {
    final text = AppLocalizations.of(context);
    final columns = [
      for (final column in _columns)
        if (column.name.text.trim().isNotEmpty) column,
    ];
    if (_name.text.trim().isEmpty || columns.isEmpty) {
      tell(context, text.dbTableNeedsColumns);
      return;
    }
    final client = widget.client;
    final ran = await reviewAndRun(
      context,
      client,
      () => client.planAdmin(
        adminAction(
          'create_table',
          table: tableRef(widget.database, widget.schema, _name.text.trim()),
          columns: [for (final column in columns) column.def],
          primaryKey: [
            for (final column in columns)
              if (column.primaryKey) column.name.text.trim(),
          ],
        ),
      ),
    );
    if (ran && mounted) Navigator.pop(context, true);
  }

  @override
  Widget build(BuildContext context) {
    final text = AppLocalizations.of(context);
    return Scaffold(
      appBar: AppBar(
        title: Text(text.dbCreateTable),
        actions: [TextButton(key: const Key('create-table-review'), onPressed: _create, child: Text(text.dbReview))],
      ),
      body: ListView(
        padding: EdgeInsets.fromLTRB(16, 16, 16, 16 + MediaQuery.paddingOf(context).bottom),
        children: [
          TextField(
            key: const Key('table-name'),
            controller: _name,
            autofocus: true,
            decoration: InputDecoration(labelText: text.dbTableName),
          ),
          const SizedBox(height: 16),
          for (final (index, column) in _columns.indexed)
            Card(
              child: Padding(
                padding: const EdgeInsets.fromLTRB(12, 4, 4, 12),
                child: _ColumnFields(
                  key: ObjectKey(column),
                  draft: column,
                  kind: widget.server.kind,
                  withPrimaryKey: true,
                  onRemove: _columns.length > 1 ? () => setState(() => _columns.removeAt(index)) : null,
                ),
              ),
            ),
          const SizedBox(height: 8),
          OutlinedButton.icon(
            icon: const Icon(Icons.add),
            label: Text(text.dbAddColumn),
            onPressed: () => setState(() => _columns.add(_ColumnDraft())),
          ),
        ],
      ),
    );
  }
}

/// A column to add, or one as it becomes: what [AlterOp] it makes.
Future<DbAlterOp?> editColumn(BuildContext context, {required String kind, DbColumn? column}) {
  final text = AppLocalizations.of(context);
  final draft = _ColumnDraft(
    name: column?.name ?? '',
    type: column?.dataType ?? '',
    nullable: column?.nullable ?? true,
    defaultValue: column?.defaultValue ?? '',
    autoIncrement: column?.autoIncrement ?? false,
  );
  return showDialog<DbAlterOp>(
    context: context,
    builder: (context) => AlertDialog(
      title: Text(column == null ? text.dbAddColumn : text.dbEditColumn(column.name)),
      content: SingleChildScrollView(
        child: _ColumnFields(draft: draft, kind: kind),
      ),
      actions: [
        TextButton(onPressed: () => Navigator.pop(context), child: Text(text.cancel)),
        FilledButton(
          onPressed: () {
            if (draft.name.text.trim().isEmpty || draft.type.text.trim().isEmpty) return;
            Navigator.pop(
              context,
              column == null
                  ? alterOp('add_column', column: draft.def)
                  : alterOp('modify_column', name: column.name, column: draft.def),
            );
          },
          child: Text(text.dbReview),
        ),
      ],
    ),
  );
}

/// Columns to pick, several at once.
class _ColumnPicker extends StatelessWidget {
  const _ColumnPicker({required this.columns, required this.chosen, required this.onChanged});

  final List<String> columns;
  final List<String> chosen;
  final ValueChanged<List<String>> onChanged;

  @override
  Widget build(BuildContext context) {
    return Wrap(
      spacing: 6,
      runSpacing: 6,
      children: [
        for (final column in columns)
          FilterChip(
            label: Text(column),
            selected: chosen.contains(column),
            onSelected: (on) => onChanged(
              on ? [...chosen, column] : [...chosen]
                ..remove(column),
            ),
          ),
      ],
    );
  }
}

/// An index to create on `columns`.
Future<DbIndexDef?> newIndex(
  BuildContext context, {
  required String table,
  required List<String> columns,
  required bool mongo,
}) {
  final text = AppLocalizations.of(context);
  final name = TextEditingController(text: '${table}_idx');
  final fields = TextEditingController();
  var chosen = <String>[];
  var unique = false;
  return showDialog<DbIndexDef>(
    context: context,
    builder: (context) => StatefulBuilder(
      builder: (context, setState) => AlertDialog(
        title: Text(text.dbAddIndex),
        content: SingleChildScrollView(
          child: Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              TextField(
                controller: name,
                decoration: InputDecoration(labelText: text.dbIndexName),
              ),
              const SizedBox(height: 12),
              if (mongo)
                TextField(
                  controller: fields,
                  decoration: InputDecoration(labelText: text.dbIndexFields, hintText: 'name, -created'),
                )
              else ...[
                Text(text.dbIndexColumns, style: Theme.of(context).textTheme.labelLarge),
                const SizedBox(height: 6),
                _ColumnPicker(columns: columns, chosen: chosen, onChanged: (value) => setState(() => chosen = value)),
              ],
              CheckboxListTile(
                contentPadding: EdgeInsets.zero,
                title: Text(text.dbUnique),
                value: unique,
                onChanged: (value) => setState(() => unique = value ?? false),
              ),
            ],
          ),
        ),
        actions: [
          TextButton(onPressed: () => Navigator.pop(context), child: Text(text.cancel)),
          FilledButton(
            onPressed: () {
              final picked = mongo
                  ? [
                      for (final field in fields.text.split(','))
                        if (field.trim().isNotEmpty) field.trim(),
                    ]
                  : chosen;
              if (name.text.trim().isEmpty || picked.isEmpty) return;
              Navigator.pop(context, DbIndexDef(name: name.text.trim(), columns: picked, unique: unique));
            },
            child: Text(text.dbReview),
          ),
        ],
      ),
    ),
  );
}

/// A foreign key from `columns` to another table of the same database.
Future<DbForeignKeyDef?> newForeignKey(
  BuildContext context, {
  required DbTableRef table,
  required List<String> columns,
}) {
  final text = AppLocalizations.of(context);
  final name = TextEditingController(text: '${table.name}_fk');
  final target = TextEditingController();
  final targetColumns = TextEditingController(text: 'id');
  var chosen = <String>[];
  var onDelete = '';
  const actions = ['', 'CASCADE', 'SET NULL', 'RESTRICT', 'NO ACTION'];
  return showDialog<DbForeignKeyDef>(
    context: context,
    builder: (context) => StatefulBuilder(
      builder: (context, setState) => AlertDialog(
        title: Text(text.dbAddForeignKey),
        content: SingleChildScrollView(
          child: Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              TextField(
                controller: name,
                decoration: InputDecoration(labelText: text.dbForeignKeyName),
              ),
              const SizedBox(height: 12),
              Text(text.dbIndexColumns, style: Theme.of(context).textTheme.labelLarge),
              const SizedBox(height: 6),
              _ColumnPicker(columns: columns, chosen: chosen, onChanged: (value) => setState(() => chosen = value)),
              TextField(
                controller: target,
                decoration: InputDecoration(labelText: text.dbReferencedTable),
              ),
              TextField(
                controller: targetColumns,
                decoration: InputDecoration(labelText: text.dbReferencedColumns, hintText: 'id'),
              ),
              const SizedBox(height: 8),
              DropdownButtonFormField<String>(
                initialValue: onDelete,
                decoration: InputDecoration(labelText: text.dbOnDelete),
                items: [
                  for (final action in actions)
                    DropdownMenuItem(value: action, child: Text(action.isEmpty ? text.dbServerDefault : action)),
                ],
                onChanged: (value) => setState(() => onDelete = value ?? ''),
              ),
            ],
          ),
        ),
        actions: [
          TextButton(onPressed: () => Navigator.pop(context), child: Text(text.cancel)),
          FilledButton(
            onPressed: () {
              final referenced = [
                for (final column in targetColumns.text.split(','))
                  if (column.trim().isNotEmpty) column.trim(),
              ];
              if (chosen.isEmpty || target.text.trim().isEmpty || referenced.isEmpty) return;
              Navigator.pop(
                context,
                DbForeignKeyDef(
                  name: name.text.trim(),
                  columns: chosen,
                  references: tableRef(table.database, table.schema, target.text.trim()),
                  referencedColumns: referenced,
                  onDelete: onDelete,
                  onUpdate: '',
                ),
              );
            },
            child: Text(text.dbReview),
          ),
        ],
      ),
    ),
  );
}
