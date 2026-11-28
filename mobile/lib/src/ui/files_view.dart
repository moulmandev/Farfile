// The file browser of an S3, SFTP or FTP connection: one folder at a time,
// its path as a breadcrumb, folders first; a tap opens a folder or a file
// (shown here when it is a small text or an image, else handed to another
// app); a long press offers the rest. Transfers go on in the background
// and are listed in a sheet with their progress.

import 'dart:convert';
import 'dart:io';

import 'package:file_picker/file_picker.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:intl/intl.dart';
import 'package:open_filex/open_filex.dart';
import 'package:share_plus/share_plus.dart';

import '../../l10n/app_localizations.dart';
import '../app_controller.dart';
import '../bridge.dart';
import '../remote_files.dart';
import 'connections_view.dart';
import 'database/database_screen.dart';
import 'dashboard_view.dart' show bytesText;
import 'format.dart';
import 'terminal_view.dart';

/// What a tap on a connection opens: its files for S3, SFTP and FTP (the
/// terminal is one tap further for SSH), its details for anything else.
/// Other kinds of connections (databases) get their own page here.
void openConnection(BuildContext context, Connection connection) {
  final Widget page = switch (connection.protocol) {
    's3' || 'sftp' || 'ftp' => FileBrowserScreen(connection: connection),
    'mysql' || 'postgres' || 'mongodb' => DatabaseScreen(connection: connection),
    _ => ConnectionDetails(connection: connection),
  };
  Navigator.of(context).push(MaterialPageRoute(builder: (_) => page));
}

/// What went wrong, in the user's words.
String filesFailureText(FilesFailure failure, AppLocalizations text) => switch (failure.kind) {
  'unreachable' => text.readUnreachable,
  'login' => text.readLogin,
  'host_key' => text.readHostKey,
  'jump' => text.readJump,
  'agent' => text.readAgent,
  'no_credentials' => text.readNoCredentials,
  'missing' => text.readMissing,
  'not_found' => text.filesNotFound,
  'denied' => text.filesDenied,
  'not_supported' => text.filesNotSupported,
  'cancelled' => text.transferCancelled,
  _ => text.readOther(failure.message.split('\n').first),
};

/// Shows both keys of a server whose key changed, and trusts the new one
/// when the user says so. True when trusted.
Future<bool> trustChangedKey(BuildContext context, String connectionId, FilesFailure failure) async {
  final text = AppLocalizations.of(context);
  final controller = AppScope.of(context);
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
  final code = controller.code;
  if (trust != true || code == null) return false;
  await controller.engine.bridge.trustHostKey(
    code: code,
    dataDir: controller.engine.dataDir.path,
    id: connectionId,
    fingerprint: failure.seenKey,
  );
  return true;
}

/// `/a/b` + `c` → `/a/b/c`.
String joinPath(String folder, String name) => folder.endsWith('/') ? '$folder$name' : '$folder/$name';

/// The folder holding `path`.
String parentPath(String path) {
  final trimmed = path.endsWith('/') && path.length > 1 ? path.substring(0, path.length - 1) : path;
  final at = trimmed.lastIndexOf('/');
  return at <= 0 ? '/' : trimmed.substring(0, at);
}

const _textExtensions = {
  'txt',
  'log',
  'md',
  'json',
  'xml',
  'yml',
  'yaml',
  'toml',
  'ini',
  'conf',
  'cfg',
  'env',
  'csv',
  'sh',
  'py',
  'js',
  'ts',
  'css',
  'html',
  'htm',
  'php',
  'rs',
  'go',
  'java',
  'kt',
  'dart',
  'sql',
  'properties',
  'service',
};
const _imageExtensions = {'png', 'jpg', 'jpeg', 'gif', 'webp', 'bmp'};

String _extension(String name) {
  final at = name.lastIndexOf('.');
  return at < 0 ? '' : name.substring(at + 1).toLowerCase();
}

IconData entryIcon(FileEntry entry) {
  if (entry.kind == 'folder') return Icons.folder;
  if (entry.kind == 'link') return Icons.link;
  final extension = _extension(entry.name);
  if (_imageExtensions.contains(extension)) return Icons.image_outlined;
  if (_textExtensions.contains(extension)) return Icons.description_outlined;
  if (const {'zip', 'gz', 'tgz', 'xz', 'bz2', '7z', 'rar', 'tar'}.contains(extension)) return Icons.archive_outlined;
  if (const {'mp4', 'mkv', 'webm', 'mov', 'avi'}.contains(extension)) return Icons.movie_outlined;
  if (const {'mp3', 'ogg', 'flac', 'wav', 'm4a'}.contains(extension)) return Icons.audio_file_outlined;
  if (extension == 'pdf') return Icons.picture_as_pdf_outlined;
  return Icons.insert_drive_file_outlined;
}

class FileBrowserScreen extends StatefulWidget {
  const FileBrowserScreen({super.key, required this.connection});

  final Connection connection;

  @override
  State<FileBrowserScreen> createState() => _FileBrowserScreenState();
}

class _FileBrowserScreenState extends State<FileBrowserScreen> {
  String? _start;
  String? _path;
  List<FileEntry>? _entries;
  FilesFailure? _failure;
  bool _loading = true;
  bool _searching = false;
  String _query = '';

  Connection get _connection => widget.connection;

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    if (_start == null && _loading) _begin();
  }

  Future<void> _begin() async {
    final controller = AppScope.of(context);
    final code = controller.code;
    if (code == null) return;
    try {
      final start = await controller.engine.bridge.filesStart(code, controller.engine.dataDir.path, _connection.id);
      if (!mounted) return;
      _start = start;
      await _open(start);
    } on FilesFailure catch (failure) {
      if (!mounted) return;
      setState(() {
        _failure = failure;
        _loading = false;
      });
    }
  }

  Future<void> _open(String path, {bool quiet = false}) async {
    final controller = AppScope.of(context);
    final code = controller.code;
    if (code == null) return;
    if (!quiet) {
      setState(() {
        _loading = true;
        _failure = null;
      });
    }
    try {
      final entries = await controller.engine.bridge.filesList(
        code,
        controller.engine.dataDir.path,
        _connection.id,
        path,
      );
      if (!mounted) return;
      setState(() {
        _path = path;
        _entries = entries;
        _failure = null;
        _loading = false;
        _query = '';
        _searching = false;
      });
    } on FilesFailure catch (failure) {
      if (!mounted) return;
      setState(() {
        _failure = failure;
        _loading = false;
      });
    }
  }

  Future<void> _refresh() async {
    final path = _path ?? _start;
    if (path != null) await _open(path, quiet: true);
  }

  bool get _atStart => _path == null || _path == _start || _path == '/';

  Future<void> _tap(FileEntry entry) async {
    if (entry.kind == 'folder') return _open(entry.path);
    if (entry.kind == 'link') {
      // A link to a folder opens as one; to a file, as a file.
      final controller = AppScope.of(context);
      try {
        await controller.engine.bridge.filesList(
          controller.code!,
          controller.engine.dataDir.path,
          _connection.id,
          entry.path,
        );
        return _open(entry.path);
      } on FilesFailure {
        // A file, then.
      }
    }
    if (mounted) await _view(entry);
  }

  /// Downloads a file, then shows it here when it can, else hands it to
  /// another app.
  Future<void> _view(FileEntry entry) async {
    final file = await _download(entry, quietly: true);
    if (file == null || !mounted) return;
    final extension = _extension(entry.name);
    final size = await file.length();
    if (!mounted) return;
    if (_imageExtensions.contains(extension) && size <= 20 * 1024 * 1024) {
      Navigator.of(context).push(
        MaterialPageRoute(
          builder: (_) => FilePreviewScreen(file: file, name: entry.name, image: true),
        ),
      );
      return;
    }
    if (size <= 1024 * 1024 && (_textExtensions.contains(extension) || await _looksLikeText(file))) {
      if (!mounted) return;
      Navigator.of(context).push(
        MaterialPageRoute(
          builder: (_) => FilePreviewScreen(file: file, name: entry.name),
        ),
      );
      return;
    }
    await _openElsewhere(file);
  }

  Future<bool> _looksLikeText(File file) async {
    try {
      final bytes = await file.openRead(0, 4096).fold<List<int>>([], (all, chunk) => all..addAll(chunk));
      if (bytes.contains(0)) return false;
      utf8.decode(bytes, allowMalformed: false);
      return true;
    } catch (_) {
      return false;
    }
  }

  Future<void> _openElsewhere(File file) async {
    final result = await OpenFilex.open(file.path);
    if (!mounted) return;
    if (result.type != ResultType.done) {
      final text = AppLocalizations.of(context);
      tell(context, text.filesOpenFailed);
      await _shareFile(file);
    }
  }

  Future<void> _shareFile(File file) => SharePlus.instance.share(ShareParams(files: [XFile(file.path)]));

  Future<File?> _download(FileEntry entry, {bool quietly = false}) async {
    final controller = AppScope.of(context);
    final text = AppLocalizations.of(context);
    final code = controller.code;
    if (code == null) return null;
    final file = await controller.transfers.download(code, _connection.id, entry.path, entry.name);
    if (!mounted) return file;
    if (file == null) {
      final failed = controller.transfers.transfers.firstWhere((transfer) => transfer.remotePath == entry.path);
      if (failed.state == TransferState.failed && failed.failure != null) {
        tell(context, text.transferFailed(filesFailureText(failed.failure!, text)));
      }
    } else if (!quietly) {
      ScaffoldMessenger.of(context).showSnackBar(
        SnackBar(
          content: Text(text.filesDownloaded(entry.name)),
          action: SnackBarAction(label: text.filesOpen, onPressed: () => _openElsewhere(file)),
        ),
      );
    }
    return file;
  }

  Future<void> _actions(FileEntry entry) async {
    final text = AppLocalizations.of(context);
    final s3 = _connection.protocol == 's3';
    final isFile = entry.kind != 'folder';
    final choice = await showModalBottomSheet<String>(
      context: context,
      showDragHandle: true,
      isScrollControlled: true,
      builder: (context) => SafeArea(
        child: SingleChildScrollView(
          child: Column(
            mainAxisSize: MainAxisSize.min,
            children: [
              ListTile(
                leading: Icon(entryIcon(entry)),
                title: Text(entry.name, maxLines: 1, overflow: TextOverflow.ellipsis),
                subtitle: Text(entry.path, maxLines: 1, overflow: TextOverflow.ellipsis),
              ),
              const Divider(height: 1),
              if (isFile) ...[
                ListTile(
                  leading: const Icon(Icons.open_in_new),
                  title: Text(text.filesOpen),
                  onTap: () => Navigator.pop(context, 'open'),
                ),
                ListTile(
                  leading: const Icon(Icons.share),
                  title: Text(text.filesShare),
                  onTap: () => Navigator.pop(context, 'share'),
                ),
                ListTile(
                  leading: const Icon(Icons.download),
                  title: Text(text.filesDownload),
                  onTap: () => Navigator.pop(context, 'download'),
                ),
              ],
              if (s3 && isFile)
                ListTile(
                  leading: const Icon(Icons.link),
                  title: Text(text.filesCopyLink),
                  onTap: () => Navigator.pop(context, 'link'),
                ),
              ListTile(
                leading: const Icon(Icons.drive_file_rename_outline),
                title: Text(text.filesRename),
                onTap: () => Navigator.pop(context, 'rename'),
              ),
              ListTile(
                leading: Icon(Icons.delete_outline, color: Theme.of(context).colorScheme.error),
                title: Text(text.filesDelete),
                onTap: () => Navigator.pop(context, 'delete'),
              ),
            ],
          ),
        ),
      ),
    );
    if (!mounted || choice == null) return;
    switch (choice) {
      case 'open':
        await _view(entry);
      case 'share':
        final file = await _download(entry, quietly: true);
        if (file != null) await _shareFile(file);
      case 'download':
        await _download(entry);
      case 'link':
        await _copyLink(entry);
      case 'rename':
        await _rename(entry);
      case 'delete':
        await _delete(entry);
    }
  }

  Future<void> _run(Future<void> Function(String code, String dataDir) work) async {
    final controller = AppScope.of(context);
    final text = AppLocalizations.of(context);
    final code = controller.code;
    if (code == null) return;
    try {
      await work(code, controller.engine.dataDir.path);
    } on FilesFailure catch (failure) {
      if (mounted) tell(context, filesFailureText(failure, text));
    }
  }

  Future<void> _copyLink(FileEntry entry) async {
    final controller = AppScope.of(context);
    final text = AppLocalizations.of(context);
    await _run((code, dir) async {
      final link = await controller.engine.bridge.filesShareLink(code, dir, _connection.id, entry.path, 7 * 24 * 3600);
      if (link == null) return;
      await Clipboard.setData(ClipboardData(text: link));
      if (mounted) tell(context, text.filesLinkCopied);
    });
  }

  Future<String?> _askName(String title, String initial, String action) {
    final text = AppLocalizations.of(context);
    final field = TextEditingController(text: initial);
    return showDialog<String>(
      context: context,
      builder: (context) => AlertDialog(
        title: Text(title),
        content: TextField(
          key: const Key('name-field'),
          controller: field,
          autofocus: true,
          decoration: InputDecoration(labelText: text.filesName),
          onSubmitted: (value) => Navigator.pop(context, value),
        ),
        actions: [
          TextButton(onPressed: () => Navigator.pop(context), child: Text(text.cancel)),
          FilledButton(onPressed: () => Navigator.pop(context, field.text), child: Text(action)),
        ],
      ),
    );
  }

  Future<void> _rename(FileEntry entry) async {
    final text = AppLocalizations.of(context);
    final name = (await _askName(text.filesRename, entry.name, text.filesRename))?.trim();
    if (name == null || name.isEmpty || name == entry.name || name.contains('/') || !mounted) return;
    final controller = AppScope.of(context);
    await _run(
      (code, dir) => controller.engine.bridge.filesRename(
        code,
        dir,
        _connection.id,
        entry.path,
        joinPath(parentPath(entry.path), name),
      ),
    );
    await _refresh();
  }

  Future<void> _delete(FileEntry entry) async {
    final text = AppLocalizations.of(context);
    final sure = await showDialog<bool>(
      context: context,
      builder: (context) => AlertDialog(
        title: Text(text.filesDeleteTitle(entry.name)),
        content: Text(entry.kind == 'folder' ? text.filesDeleteFolderBody : text.filesDeleteFileBody),
        actions: [
          TextButton(onPressed: () => Navigator.pop(context, false), child: Text(text.cancel)),
          FilledButton(
            style: FilledButton.styleFrom(backgroundColor: Theme.of(context).colorScheme.error),
            onPressed: () => Navigator.pop(context, true),
            child: Text(text.filesDelete),
          ),
        ],
      ),
    );
    if (sure != true || !mounted) return;
    final controller = AppScope.of(context);
    await _run((code, dir) => controller.engine.bridge.filesDelete(code, dir, _connection.id, entry.path, entry.kind));
    await _refresh();
  }

  Future<void> _add() async {
    final text = AppLocalizations.of(context);
    final choice = await showModalBottomSheet<String>(
      context: context,
      showDragHandle: true,
      builder: (context) => SafeArea(
        child: Column(
          mainAxisSize: MainAxisSize.min,
          children: [
            ListTile(
              leading: const Icon(Icons.upload_file),
              title: Text(text.filesUpload),
              onTap: () => Navigator.pop(context, 'upload'),
            ),
            ListTile(
              leading: const Icon(Icons.create_new_folder_outlined),
              title: Text(text.filesNewFolder),
              onTap: () => Navigator.pop(context, 'folder'),
            ),
          ],
        ),
      ),
    );
    if (!mounted || choice == null) return;
    if (choice == 'folder') {
      final name = (await _askName(text.filesNewFolder, '', text.filesCreate))?.trim();
      if (name == null || name.isEmpty || name.contains('/') || !mounted) return;
      final controller = AppScope.of(context);
      await _run(
        (code, dir) =>
            controller.engine.bridge.filesCreateFolder(code, dir, _connection.id, joinPath(_path ?? '/', name)),
      );
      await _refresh();
      return;
    }
    // One file or several; nothing when the user went back.
    final picked = await FilePicker.pickFiles();
    if (picked.isEmpty || !mounted) return;
    final controller = AppScope.of(context);
    final code = controller.code;
    final folder = _path;
    if (code == null || folder == null) return;
    for (final file in picked) {
      final local = file.path;
      if (local == null) continue;
      final done = await controller.transfers.upload(code, _connection.id, local, joinPath(folder, file.name));
      if (!mounted) return;
      if (done) {
        tell(context, text.filesUploaded(file.name));
        if (_path == folder) await _refresh();
      } else {
        final failed = controller.transfers.transfers.first;
        if (failed.failure != null) tell(context, text.transferFailed(filesFailureText(failed.failure!, text)));
      }
    }
  }

  void _showTransfers() {
    showModalBottomSheet<void>(
      context: context,
      showDragHandle: true,
      isScrollControlled: true,
      builder: (_) => const TransfersSheet(),
    );
  }

  void _openTerminal() {
    final controller = AppScope.of(context);
    final code = controller.code;
    if (code == null) return;
    final session = controller.terminals.open(code, _connection.id, _connection.title);
    Navigator.of(context).push(MaterialPageRoute(builder: (_) => TerminalScreen(session: session)));
  }

  @override
  Widget build(BuildContext context) {
    final controller = AppScope.of(context);
    final text = AppLocalizations.of(context);
    final theme = Theme.of(context);
    final entries = _entries;
    final query = _query.trim().toLowerCase();
    final shown = entries == null
        ? null
        : query.isEmpty
        ? entries
        : entries.where((entry) => entry.name.toLowerCase().contains(query)).toList();

    Widget body;
    if (_loading && entries == null) {
      body = const Center(child: CircularProgressIndicator());
    } else if (_failure != null && entries == null) {
      body = _FailureView(
        failure: _failure!,
        onRetry: () => _start == null ? _begin() : _open(_path ?? _start!),
        onTrust: () async {
          if (await trustChangedKey(context, _connection.id, _failure!)) {
            _start == null ? await _begin() : await _open(_path ?? _start!);
          }
        },
      );
    } else {
      body = RefreshIndicator(
        onRefresh: _refresh,
        child: shown!.isEmpty
            ? LayoutBuilder(
                builder: (context, constraints) => SingleChildScrollView(
                  physics: const AlwaysScrollableScrollPhysics(),
                  child: SizedBox(
                    height: constraints.maxHeight,
                    child: EmptyState(
                      icon: query.isEmpty ? Icons.folder_open : Icons.search_off,
                      title: query.isEmpty ? text.filesEmpty : text.filesNoMatch,
                      hint: '',
                    ),
                  ),
                ),
              )
            : ListView.builder(
                physics: const AlwaysScrollableScrollPhysics(),
                padding: const EdgeInsets.only(bottom: 88),
                itemCount: shown.length,
                itemBuilder: (context, index) => _EntryTile(
                  entry: shown[index],
                  onTap: () => _tap(shown[index]),
                  onLongPress: () => _actions(shown[index]),
                ),
              ),
      );
    }

    return PopScope(
      canPop: _atStart,
      onPopInvokedWithResult: (popped, _) {
        if (!popped && _path != null) _open(parentPath(_path!));
      },
      child: Scaffold(
        appBar: AppBar(
          title: _searching
              ? TextField(
                  key: const Key('files-search'),
                  autofocus: true,
                  decoration: InputDecoration(hintText: text.filesSearch, border: InputBorder.none),
                  onChanged: (value) => setState(() => _query = value),
                )
              : Text(_connection.title),
          actions: [
            IconButton(
              tooltip: text.filesSearch,
              icon: Icon(_searching ? Icons.close : Icons.search),
              onPressed: () => setState(() {
                _searching = !_searching;
                _query = '';
              }),
            ),
            ListenableBuilder(
              listenable: controller.transfers,
              builder: (context, _) => IconButton(
                key: const Key('transfers-button'),
                tooltip: text.filesTransfers,
                icon: Badge(isLabelVisible: controller.transfers.busy, child: const Icon(Icons.swap_vert)),
                onPressed: _showTransfers,
              ),
            ),
            if (_connection.protocol == 'sftp')
              IconButton(
                key: const Key('open-terminal'),
                tooltip: text.filesTerminal,
                icon: const Icon(Icons.terminal),
                onPressed: _openTerminal,
              ),
            IconButton(
              tooltip: text.filesDetails,
              icon: const Icon(Icons.info_outline),
              onPressed: () => Navigator.of(
                context,
              ).push(MaterialPageRoute(builder: (_) => ConnectionDetails(connection: _connection))),
            ),
          ],
          bottom: _path == null
              ? null
              : PreferredSize(
                  preferredSize: const Size.fromHeight(44),
                  child: _Breadcrumb(
                    path: _path!,
                    rootLabel: _connection.protocol == 's3' ? text.filesBuckets : text.filesRoot,
                    onOpen: _open,
                  ),
                ),
        ),
        body: Column(
          children: [
            if (_loading && entries != null) const LinearProgressIndicator(minHeight: 2),
            if (_failure != null && entries != null)
              MaterialBanner(
                content: Text(filesFailureText(_failure!, text)),
                leading: Icon(Icons.error_outline, color: theme.colorScheme.error),
                actions: [TextButton(onPressed: () => setState(() => _failure = null), child: Text(text.cancel))],
              ),
            Expanded(child: body),
          ],
        ),
        floatingActionButton: _path == null
            ? null
            : FloatingActionButton(
                key: const Key('files-add'),
                tooltip: text.filesUpload,
                onPressed: _add,
                child: const Icon(Icons.add),
              ),
      ),
    );
  }
}

class _FailureView extends StatelessWidget {
  const _FailureView({required this.failure, required this.onRetry, required this.onTrust});

  final FilesFailure failure;
  final VoidCallback onRetry;
  final VoidCallback onTrust;

  @override
  Widget build(BuildContext context) {
    final text = AppLocalizations.of(context);
    final theme = Theme.of(context);
    return Center(
      child: Padding(
        padding: const EdgeInsets.all(24),
        child: Column(
          mainAxisSize: MainAxisSize.min,
          children: [
            Icon(Icons.error_outline, size: 48, color: theme.colorScheme.error),
            const SizedBox(height: 12),
            Text(filesFailureText(failure, text), textAlign: TextAlign.center, style: theme.textTheme.titleMedium),
            const SizedBox(height: 16),
            if (failure.kind == 'host_key')
              FilledButton.icon(icon: const Icon(Icons.key), label: Text(text.readHostKeyAction), onPressed: onTrust)
            else
              FilledButton.icon(
                icon: const Icon(Icons.refresh),
                label: Text(text.terminalReconnect),
                onPressed: onRetry,
              ),
          ],
        ),
      ),
    );
  }
}

class _Breadcrumb extends StatelessWidget {
  const _Breadcrumb({required this.path, required this.rootLabel, required this.onOpen});

  final String path;
  final String rootLabel;
  final void Function(String path) onOpen;

  @override
  Widget build(BuildContext context) {
    final parts = path.split('/').where((part) => part.isNotEmpty).toList();
    final chips = <Widget>[ActionChip(label: Text(rootLabel), onPressed: () => onOpen('/'))];
    for (var index = 0; index < parts.length; index++) {
      final target = '/${parts.sublist(0, index + 1).join('/')}';
      chips.add(const Icon(Icons.chevron_right, size: 18));
      chips.add(ActionChip(label: Text(parts[index]), onPressed: () => onOpen(target)));
    }
    // Scrolled to the end, where the open folder is, when the path is long;
    // from the left when it fits.
    return SizedBox(
      height: 44,
      child: LayoutBuilder(
        builder: (context, constraints) => SingleChildScrollView(
          scrollDirection: Axis.horizontal,
          reverse: true,
          padding: const EdgeInsets.symmetric(horizontal: 8),
          child: ConstrainedBox(
            constraints: BoxConstraints(minWidth: constraints.maxWidth - 16),
            child: Row(
              children: [
                for (final chip in chips) Padding(padding: const EdgeInsets.symmetric(horizontal: 2), child: chip),
              ],
            ),
          ),
        ),
      ),
    );
  }
}

class _EntryTile extends StatelessWidget {
  const _EntryTile({required this.entry, required this.onTap, required this.onLongPress});

  final FileEntry entry;
  final VoidCallback onTap;
  final VoidCallback onLongPress;

  @override
  Widget build(BuildContext context) {
    final text = AppLocalizations.of(context);
    final theme = Theme.of(context);
    final details = <String>[
      if (entry.size != null && entry.kind != 'folder') bytesText(entry.size!.toDouble(), text),
      if (entry.modified != null)
        DateFormat.yMMMd(
          text.localeName,
        ).add_Hm().format(DateTime.fromMillisecondsSinceEpoch(entry.modified!.toInt() * 1000)),
      if (entry.permissions != null) entry.permissions!,
    ];
    return ListTile(
      key: Key('entry-${entry.name}'),
      leading: Icon(
        entryIcon(entry),
        color: entry.kind == 'folder' ? theme.colorScheme.primary : theme.colorScheme.onSurfaceVariant,
      ),
      title: Text(entry.name, maxLines: 1, overflow: TextOverflow.ellipsis),
      subtitle: details.isEmpty ? null : Text(details.join(' · '), maxLines: 1, overflow: TextOverflow.ellipsis),
      trailing: entry.kind == 'folder' ? const Icon(Icons.chevron_right) : null,
      onTap: onTap,
      onLongPress: onLongPress,
    );
  }
}

/// The transfers, newest first, with their progress and a way to stop them.
class TransfersSheet extends StatelessWidget {
  const TransfersSheet({super.key});

  @override
  Widget build(BuildContext context) {
    final controller = AppScope.of(context).transfers;
    final text = AppLocalizations.of(context);
    final theme = Theme.of(context);
    return ListenableBuilder(
      listenable: controller,
      builder: (context, _) {
        final transfers = controller.transfers;
        return SafeArea(
          child: ConstrainedBox(
            constraints: BoxConstraints(maxHeight: MediaQuery.of(context).size.height * 0.7),
            child: Column(
              mainAxisSize: MainAxisSize.min,
              children: [
                ListTile(
                  title: Text(text.filesTransfers, style: theme.textTheme.titleMedium),
                  trailing: transfers.any((transfer) => transfer.state != TransferState.running)
                      ? TextButton(onPressed: controller.clearEnded, child: Text(text.filesClearEnded))
                      : null,
                ),
                if (transfers.isEmpty)
                  Padding(padding: const EdgeInsets.all(24), child: Text(text.filesTransfersEmpty))
                else
                  Flexible(
                    child: ListView(
                      shrinkWrap: true,
                      children: [for (final transfer in transfers) _TransferTile(transfer: transfer)],
                    ),
                  ),
              ],
            ),
          ),
        );
      },
    );
  }
}

class _TransferTile extends StatelessWidget {
  const _TransferTile({required this.transfer});

  final Transfer transfer;

  @override
  Widget build(BuildContext context) {
    final controller = AppScope.of(context).transfers;
    final text = AppLocalizations.of(context);
    final theme = Theme.of(context);
    final size = transfer.total == null
        ? bytesText(transfer.done, text)
        : '${bytesText(transfer.done, text)} / ${bytesText(transfer.total!, text)}';
    final state = switch (transfer.state) {
      TransferState.running => size,
      TransferState.done => '${text.transferDone} · $size',
      TransferState.cancelled => text.transferCancelled,
      TransferState.failed => text.transferFailed(filesFailureText(transfer.failure!, text)),
    };
    return ListTile(
      leading: Icon(transfer.direction == TransferDirection.download ? Icons.download : Icons.upload),
      title: Text(transfer.name, maxLines: 1, overflow: TextOverflow.ellipsis),
      subtitle: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          if (transfer.state == TransferState.running) ...[
            const SizedBox(height: 4),
            LinearProgressIndicator(value: transfer.fraction),
            const SizedBox(height: 4),
          ],
          Text(state, style: transfer.state == TransferState.failed ? TextStyle(color: theme.colorScheme.error) : null),
        ],
      ),
      trailing: transfer.state == TransferState.running
          ? IconButton(
              tooltip: text.cancel,
              icon: const Icon(Icons.close),
              onPressed: () => controller.cancel(transfer),
            )
          : null,
    );
  }
}

/// A small text file or an image, shown in the app.
class FilePreviewScreen extends StatelessWidget {
  const FilePreviewScreen({super.key, required this.file, required this.name, this.image = false});

  final File file;
  final String name;
  final bool image;

  @override
  Widget build(BuildContext context) {
    final text = AppLocalizations.of(context);
    return Scaffold(
      appBar: AppBar(
        title: Text(name),
        actions: [
          IconButton(
            tooltip: text.filesShare,
            icon: const Icon(Icons.share),
            onPressed: () => SharePlus.instance.share(ShareParams(files: [XFile(file.path)])),
          ),
          IconButton(
            tooltip: text.filesOpen,
            icon: const Icon(Icons.open_in_new),
            onPressed: () => OpenFilex.open(file.path),
          ),
        ],
      ),
      body: image
          ? InteractiveViewer(maxScale: 8, child: Center(child: Image.file(file)))
          : FutureBuilder<String>(
              future: file.readAsString().catchError((_) => text.filesPreviewBinary),
              builder: (context, snapshot) => snapshot.hasData
                  ? SingleChildScrollView(
                      padding: const EdgeInsets.all(12),
                      child: SingleChildScrollView(
                        scrollDirection: Axis.horizontal,
                        child: SelectableText(
                          snapshot.data!,
                          style: const TextStyle(fontFamily: 'monospace', fontSize: 13),
                        ),
                      ),
                    )
                  : const Center(child: CircularProgressIndicator()),
            ),
    );
  }
}
