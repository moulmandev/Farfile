// The users of a database server: who they are, what they may do, and the
// forms that create them, change their password, grant and revoke
// privileges (MongoDB: roles), and drop them. Every change is shown as its
// statements before it runs.

import 'package:flutter/material.dart';

import '../../../l10n/app_localizations.dart';
import '../../bridge.dart';
import 'common.dart';
import 'forms.dart';

class UsersScreen extends StatefulWidget {
  const UsersScreen({super.key, required this.client, required this.server, required this.databases});

  final DbClient client;
  final DbServer server;

  /// The server's databases, to grant on.
  final List<String> databases;

  @override
  State<UsersScreen> createState() => _UsersScreenState();
}

class _UsersScreenState extends State<UsersScreen> {
  List<DbUser>? _users;
  Object? _error;

  String get _kind => widget.server.kind;

  @override
  void initState() {
    super.initState();
    _load();
  }

  Future<void> _load() async {
    setState(() => _error = null);
    try {
      final users = await widget.client.users();
      if (mounted) setState(() => _users = users);
    } catch (error) {
      if (mounted) setState(() => _error = error);
    }
  }

  DbUserRef _ref(DbUser user, {String database = ''}) =>
      DbUserRef(name: user.name, host: user.host, database: _kind == 'mongodb' ? user.database : database);

  String _label(DbUser user) => switch (_kind) {
    'mysql' => '${user.name}@${user.host}',
    'mongodb' => '${user.name} (${user.database})',
    _ => user.name,
  };

  Future<void> _run(DbAdmin request, {bool destructive = false}) async {
    // The password typed is not shown again.
    final secret = request.password;
    final client = widget.client;
    final ran = await reviewAndRun(
      context,
      client,
      () => client.planAdmin(request),
      destructive: destructive,
      secret: secret,
    );
    if (ran) await _load();
  }

  Future<void> _create() async {
    final text = AppLocalizations.of(context);
    final name = TextEditingController();
    final host = TextEditingController(text: '%');
    final database = TextEditingController(text: 'admin');
    final password = TextEditingController();
    final created = await showDialog<DbUserRef>(
      context: context,
      builder: (context) => AlertDialog(
        title: Text(text.dbCreateUser),
        content: SingleChildScrollView(
          child: Column(
            mainAxisSize: MainAxisSize.min,
            children: [
              TextField(
                key: const Key('user-name'),
                controller: name,
                autofocus: true,
                decoration: InputDecoration(labelText: text.dbUserName),
              ),
              if (_kind == 'mysql')
                TextField(
                  controller: host,
                  decoration: InputDecoration(labelText: text.dbUserHost, helperText: text.dbUserHostHint),
                ),
              if (_kind == 'mongodb')
                TextField(
                  controller: database,
                  decoration: InputDecoration(labelText: text.dbAuthDatabase),
                ),
              TextField(
                key: const Key('user-password'),
                controller: password,
                obscureText: true,
                decoration: InputDecoration(labelText: text.dbPassword),
              ),
            ],
          ),
        ),
        actions: [
          TextButton(onPressed: () => Navigator.pop(context), child: Text(text.cancel)),
          FilledButton(
            onPressed: () {
              if (name.text.trim().isEmpty) return;
              Navigator.pop(
                context,
                DbUserRef(
                  name: name.text.trim(),
                  host: _kind == 'mysql' ? host.text.trim() : '',
                  database: _kind == 'mongodb' ? database.text.trim() : '',
                ),
              );
            },
            child: Text(text.dbReview),
          ),
        ],
      ),
    );
    if (created == null || !mounted) return;
    await _run(adminAction('create_user', user: created, password: password.text));
  }

  Future<void> _open(DbUser user) async {
    final text = AppLocalizations.of(context);
    final action = await showModalBottomSheet<String>(
      context: context,
      showDragHandle: true,
      isScrollControlled: true,
      builder: (context) => _UserSheet(
        client: widget.client,
        server: widget.server,
        user: user,
        label: _label(user),
        databases: widget.databases,
      ),
    );
    if (action == null || !mounted) return;
    switch (action) {
      case 'password':
        final password = await askText(context, title: text.dbChangePassword, label: text.dbPassword);
        if (password != null && password.isNotEmpty && mounted) {
          await _run(adminAction('set_password', user: _ref(user), password: password));
        }
      case 'grant' || 'revoke':
        final grant = await _grantForm(action == 'grant');
        if (grant != null && mounted) {
          await _run(
            adminAction(action, user: _ref(user), privileges: grant.$1, on: grant.$2),
            destructive: action == 'revoke',
          );
        }
      case 'drop':
        if (await confirm(context, text.dbDropUserConfirm(_label(user)), action: text.dbDrop) && mounted) {
          await _run(adminAction('drop_user', user: _ref(user)), destructive: true);
        }
    }
  }

  /// What to grant (or revoke), and on what.
  Future<(List<String>, DbGrantTarget)?> _grantForm(bool grant) {
    final text = AppLocalizations.of(context);
    final privileges = widget.server.privileges;
    var chosen = <String>[];
    var kind = _kind == 'mongodb' ? 'database' : 'database';
    var database = widget.databases.isNotEmpty ? widget.databases.first : '';
    final schema = TextEditingController(text: 'public');
    final table = TextEditingController();
    final kinds = switch (_kind) {
      'postgres' => const ['database', 'schema', 'table'],
      'mongodb' => const ['global', 'database'],
      _ => const ['global', 'database', 'table'],
    };
    return showDialog<(List<String>, DbGrantTarget)>(
      context: context,
      builder: (context) => StatefulBuilder(
        builder: (context, setState) => AlertDialog(
          title: Text(grant ? text.dbGrant : text.dbRevoke),
          content: SingleChildScrollView(
            child: Column(
              mainAxisSize: MainAxisSize.min,
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                Text(
                  _kind == 'mongodb' ? text.dbRoles : text.dbPrivileges,
                  style: Theme.of(context).textTheme.labelLarge,
                ),
                const SizedBox(height: 6),
                Wrap(
                  spacing: 6,
                  runSpacing: 6,
                  children: [
                    for (final privilege in privileges)
                      FilterChip(
                        label: Text(privilege),
                        selected: chosen.contains(privilege),
                        onSelected: (on) =>
                            setState(() => on ? chosen = [...chosen, privilege] : chosen.remove(privilege)),
                      ),
                  ],
                ),
                const SizedBox(height: 12),
                DropdownButtonFormField<String>(
                  initialValue: kind,
                  decoration: InputDecoration(labelText: text.dbGrantOn),
                  items: [
                    for (final option in kinds)
                      DropdownMenuItem(
                        value: option,
                        child: Text(switch (option) {
                          'global' => text.dbGrantGlobal,
                          'schema' => text.dbGrantSchema,
                          'table' => text.dbGrantTable,
                          _ => text.dbGrantDatabase,
                        }),
                      ),
                  ],
                  onChanged: (value) => setState(() => kind = value ?? kind),
                ),
                if (kind != 'global' && widget.databases.isNotEmpty)
                  DropdownButtonFormField<String>(
                    initialValue: database,
                    decoration: InputDecoration(labelText: text.dbDatabase),
                    items: [for (final name in widget.databases) DropdownMenuItem(value: name, child: Text(name))],
                    onChanged: (value) => setState(() => database = value ?? database),
                  ),
                if (kind == 'schema' || (kind == 'table' && _kind == 'postgres'))
                  TextField(
                    controller: schema,
                    decoration: InputDecoration(labelText: text.dbSchema),
                  ),
                if (kind == 'table')
                  TextField(
                    controller: table,
                    decoration: InputDecoration(labelText: text.dbTableName),
                  ),
              ],
            ),
          ),
          actions: [
            TextButton(onPressed: () => Navigator.pop(context), child: Text(text.cancel)),
            FilledButton(
              onPressed: () {
                if (chosen.isEmpty || (kind == 'table' && table.text.trim().isEmpty)) return;
                Navigator.pop(context, (
                  chosen,
                  DbGrantTarget(
                    kind: kind,
                    database: kind == 'global' ? '' : database,
                    schema: kind == 'schema' || (kind == 'table' && _kind == 'postgres') ? schema.text.trim() : '',
                    table: table.text.trim(),
                  ),
                ));
              },
              child: Text(text.dbReview),
            ),
          ],
        ),
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    final text = AppLocalizations.of(context);
    final theme = Theme.of(context);
    final users = _users;
    return Scaffold(
      appBar: AppBar(title: Text(text.dbUsers)),
      floatingActionButton: FloatingActionButton.extended(
        key: const Key('create-user'),
        icon: const Icon(Icons.person_add_alt),
        label: Text(text.dbCreateUser),
        onPressed: _create,
      ),
      body: _error != null
          ? DbFailureView(error: _error!, client: widget.client, retry: _load)
          : users == null
          ? const Center(child: CircularProgressIndicator())
          : RefreshIndicator(
              onRefresh: _load,
              child: ListView(
                padding: EdgeInsets.only(bottom: 88 + MediaQuery.paddingOf(context).bottom),
                children: [
                  for (final (user, about) in [
                    for (final user in users)
                      (
                        user,
                        [
                          if (user.superuser) text.dbSuperuser,
                          if (!user.canLogin) text.dbNoLogin,
                          ...user.roles,
                        ].join(' · '),
                      ),
                  ])
                    ListTile(
                      key: Key('user-${user.name}'),
                      leading: Icon(user.superuser ? Icons.shield_outlined : Icons.person_outline),
                      title: Text(_label(user)),
                      subtitle: about.isEmpty
                          ? null
                          : Text(
                              about,
                              style: theme.textTheme.bodySmall?.copyWith(color: theme.colorScheme.onSurfaceVariant),
                            ),
                      trailing: const Icon(Icons.chevron_right),
                      onTap: () => _open(user),
                    ),
                  if (users.isEmpty) Padding(padding: const EdgeInsets.all(24), child: Text(text.dbNothing)),
                ],
              ),
            ),
    );
  }
}

/// A user's privileges and what can be done about them.
class _UserSheet extends StatefulWidget {
  const _UserSheet({
    required this.client,
    required this.server,
    required this.user,
    required this.label,
    required this.databases,
  });

  final DbClient client;
  final DbServer server;
  final DbUser user;
  final String label;
  final List<String> databases;

  @override
  State<_UserSheet> createState() => _UserSheetState();
}

/// Privileges shown before "Show all".
const _shownPrivileges = 12;

class _UserSheetState extends State<_UserSheet> {
  List<String>? _privileges;
  Object? _error;
  bool _all = false;
  late String _database = widget.server.defaultDatabase.isNotEmpty
      ? widget.server.defaultDatabase
      : (widget.databases.isNotEmpty ? widget.databases.first : '');

  @override
  void initState() {
    super.initState();
    _load();
  }

  Future<void> _load() async {
    setState(() {
      _privileges = null;
      _error = null;
    });
    final user = widget.user;
    try {
      final privileges = await widget.client.privileges(
        DbUserRef(
          name: user.name,
          host: user.host,
          database: widget.server.kind == 'mongodb'
              ? user.database
              : (widget.server.kind == 'postgres' ? _database : ''),
        ),
      );
      if (mounted) setState(() => _privileges = privileges);
    } catch (error) {
      if (mounted) setState(() => _error = error);
    }
  }

  @override
  Widget build(BuildContext context) {
    final text = AppLocalizations.of(context);
    final theme = Theme.of(context);
    final privileges = _privileges;
    return SafeArea(
      child: ConstrainedBox(
        constraints: BoxConstraints(maxHeight: MediaQuery.sizeOf(context).height * 0.8),
        child: ListView(
          shrinkWrap: true,
          padding: const EdgeInsets.fromLTRB(16, 0, 16, 16),
          children: [
            Text(widget.label, style: theme.textTheme.titleMedium),
            const SizedBox(height: 8),
            Wrap(
              spacing: 8,
              runSpacing: 4,
              children: [
                ActionChip(
                  avatar: const Icon(Icons.add_moderator_outlined, size: 18),
                  label: Text(text.dbGrant),
                  onPressed: () => Navigator.pop(context, 'grant'),
                ),
                ActionChip(
                  avatar: const Icon(Icons.remove_moderator_outlined, size: 18),
                  label: Text(text.dbRevoke),
                  onPressed: () => Navigator.pop(context, 'revoke'),
                ),
                ActionChip(
                  avatar: const Icon(Icons.password, size: 18),
                  label: Text(text.dbChangePassword),
                  onPressed: () => Navigator.pop(context, 'password'),
                ),
                ActionChip(
                  avatar: Icon(Icons.person_remove_outlined, size: 18, color: theme.colorScheme.error),
                  label: Text(text.dbDropUser, style: TextStyle(color: theme.colorScheme.error)),
                  onPressed: () => Navigator.pop(context, 'drop'),
                ),
              ],
            ),
            const SizedBox(height: 12),
            if (widget.server.kind == 'postgres' && widget.databases.isNotEmpty)
              DropdownButtonFormField<String>(
                initialValue: _database,
                decoration: InputDecoration(labelText: text.dbPrivilegesIn),
                items: [for (final name in widget.databases) DropdownMenuItem(value: name, child: Text(name))],
                onChanged: (value) {
                  if (value == null) return;
                  _database = value;
                  _load();
                },
              ),
            const SizedBox(height: 8),
            Text(text.dbPrivileges, style: theme.textTheme.labelLarge),
            const SizedBox(height: 4),
            if (_error != null)
              Text(dbErrorText(_error!, text), style: TextStyle(color: theme.colorScheme.error))
            else if (privileges == null)
              const LinearProgressIndicator()
            else if (privileges.isEmpty)
              Text('—', style: theme.textTheme.bodySmall)
            else ...[
              for (final privilege in _all ? privileges : privileges.take(_shownPrivileges))
                Padding(
                  padding: const EdgeInsets.symmetric(vertical: 2),
                  child: SelectableText(privilege, style: monospace(context, size: 12)),
                ),
              if (!_all && privileges.length > _shownPrivileges)
                Align(
                  alignment: Alignment.centerLeft,
                  child: TextButton(
                    onPressed: () => setState(() => _all = true),
                    child: Text(text.dbShowAll(privileges.length)),
                  ),
                ),
            ],
          ],
        ),
      ),
    );
  }
}
