// The synchronised connections, by folder, with a search; read-only for now.

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import '../../l10n/app_localizations.dart';
import '../app_controller.dart';
import '../bridge.dart';
import 'format.dart';
import 'files_view.dart' show openConnection;

class ConnectionsTab extends StatefulWidget {
  const ConnectionsTab({super.key});

  @override
  State<ConnectionsTab> createState() => _ConnectionsTabState();
}

class _ConnectionsTabState extends State<ConnectionsTab> {
  String _query = '';

  bool _matches(Connection connection) {
    if (_query.isEmpty) return true;
    final words = _query.toLowerCase().split(RegExp(r'\s+'));
    final haystack = [
      connection.title,
      connection.host,
      connection.user,
      connection.folder,
      connection.protocol,
      ...connection.tags.map((tag) => '#$tag'),
    ].join(' ').toLowerCase();
    return words.every(haystack.contains);
  }

  @override
  Widget build(BuildContext context) {
    final controller = AppScope.of(context);
    final text = AppLocalizations.of(context);
    final all = controller.connections;
    if (all.isEmpty) {
      return RefreshIndicator(
        onRefresh: () => controller.sync(),
        child: LayoutBuilder(
          builder: (context, constraints) => SingleChildScrollView(
            physics: const AlwaysScrollableScrollPhysics(),
            child: SizedBox(
              height: constraints.maxHeight,
              child: EmptyState(
                icon: Icons.cloud_off,
                title: text.connectionsEmpty,
                hint: text.connectionsEmptyHint,
              ),
            ),
          ),
        ),
      );
    }
    final shown = all.where(_matches).toList();
    // Favourites first within each folder, the folders in their order.
    final folders = <String, List<Connection>>{};
    for (final connection in shown) {
      folders.putIfAbsent(connection.folder, () => []).add(connection);
    }
    final rows = <Widget>[
      Padding(
        padding: const EdgeInsets.fromLTRB(16, 12, 16, 4),
        child: TextField(
          decoration: InputDecoration(
            prefixIcon: const Icon(Icons.search),
            hintText: text.connectionsSearch,
            border: const OutlineInputBorder(),
            isDense: true,
          ),
          onChanged: (value) => setState(() => _query = value.trim()),
        ),
      ),
      if (shown.isEmpty)
        Padding(
          padding: const EdgeInsets.all(32),
          child: Text(text.connectionsNoMatch, textAlign: TextAlign.center),
        ),
      for (final entry in folders.entries) ...[
        _FolderHeader(entry.key.isEmpty ? text.noFolder : entry.key),
        for (final connection in [
          ...entry.value.where((c) => c.favorite),
          ...entry.value.where((c) => !c.favorite),
        ])
          _ConnectionTile(connection: connection),
      ],
    ];
    return RefreshIndicator(
      onRefresh: () => controller.sync(),
      child: ListView(
        physics: const AlwaysScrollableScrollPhysics(),
        children: rows,
      ),
    );
  }
}

class _FolderHeader extends StatelessWidget {
  const _FolderHeader(this.name);

  final String name;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    return Padding(
      padding: const EdgeInsets.fromLTRB(16, 16, 16, 4),
      child: Text(
        name,
        style: theme.textTheme.titleSmall?.copyWith(color: theme.colorScheme.primary),
      ),
    );
  }
}

String _summary(Connection connection) {
  final port = connection.port == 0 ? '' : ':${connection.port}';
  final host = '${connection.host}$port';
  final where = connection.protocol == 's3' || connection.user.isEmpty
      ? host
      : '${connection.user}@$host';
  final kind = switch (connection.protocol) {
    'mysql' => 'MySQL',
    'postgres' => 'PostgreSQL',
    'mongodb' => 'MongoDB',
    final other => other.toUpperCase(),
  };
  return '$kind · $where';
}

class _ConnectionTile extends StatelessWidget {
  const _ConnectionTile({required this.connection});

  final Connection connection;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final text = AppLocalizations.of(context);
    final color = hostColor(connection.color, theme.brightness);
    return ListTile(
      leading: Stack(
        clipBehavior: Clip.none,
        children: [
          Icon(switch (connection.protocol) {
            's3' => Icons.cloud_outlined,
            'ftp' => Icons.folder_shared_outlined,
            'mysql' || 'postgres' || 'mongodb' => Icons.storage_outlined,
            _ => Icons.terminal,
          }),
          if (color != null)
            Positioned(
              right: -4,
              bottom: -4,
              child: Container(
                width: 10,
                height: 10,
                decoration: BoxDecoration(
                  color: color,
                  shape: BoxShape.circle,
                  border: Border.all(color: theme.colorScheme.surface, width: 1.5),
                ),
              ),
            ),
        ],
      ),
      title: Text(connection.title),
      subtitle: Text(_summary(connection), maxLines: 1, overflow: TextOverflow.ellipsis),
      trailing: connection.favorite
          ? Icon(Icons.star, color: theme.colorScheme.tertiary, semanticLabel: text.favorite)
          : null,
      onTap: () => openConnection(context, connection),
    );
  }
}

/// Everything synchronised about a connection, each value with a copy
/// button.
class ConnectionDetails extends StatelessWidget {
  const ConnectionDetails({super.key, required this.connection});

  final Connection connection;

  @override
  Widget build(BuildContext context) {
    final text = AppLocalizations.of(context);
    final c = connection;
    final s3 = c.protocol == 's3';
    Widget row(String label, String value, {bool copy = true}) => ListTile(
      title: Text(label),
      subtitle: SelectableText(value.isEmpty ? '—' : value),
      trailing: copy && value.isNotEmpty
          ? IconButton(
              tooltip: text.copy,
              icon: const Icon(Icons.copy),
              onPressed: () async {
                await Clipboard.setData(ClipboardData(text: value));
                if (context.mounted) tell(context, text.copied);
              },
            )
          : null,
    );
    return Scaffold(
      appBar: AppBar(title: Text(c.title)),
      body: ListView(
        children: [
          row(text.detailProtocol, c.protocol.toUpperCase(), copy: false),
          row(s3 ? text.detailEndpoint : text.detailHost, c.host),
          if (!s3) row(text.detailPort, c.port == 0 ? text.defaultPort : '${c.port}', copy: c.port != 0),
          row(s3 ? text.detailAccessKey : text.detailUser, c.user),
          if (s3) row(text.detailRegion, c.region),
          row(text.detailPath, c.initialPath),
          row(text.detailFolder, c.folder.isEmpty ? text.noFolder : c.folder, copy: false),
          if (c.tags.isNotEmpty) row(text.detailTags, c.tags.map((tag) => '#$tag').join(' '), copy: false),
          row(text.detailSecret, c.hasSecret ? text.secretSynced : text.secretNotSynced, copy: false),
          row(text.detailWatched, c.watched ? text.yes : text.no, copy: false),
        ],
      ),
    );
  }
}
