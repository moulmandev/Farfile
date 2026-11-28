// The transfers of the file browser and the SSH terminals: state that
// outlives a screen (a download goes on while the user browses elsewhere;
// a terminal keeps running behind another one).

import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'package:flutter/foundation.dart';
import 'package:xterm/xterm.dart';

import 'bridge.dart';
import 'engine.dart';

enum TransferDirection { download, upload }

enum TransferState { running, done, failed, cancelled }

/// One download or upload.
class Transfer {
  Transfer({
    required this.id,
    required this.connectionId,
    required this.name,
    required this.direction,
    required this.remotePath,
    required this.localPath,
  });

  final String id;
  final String connectionId;
  final String name;
  final TransferDirection direction;
  final String remotePath;
  final String localPath;
  int done = 0;
  int? total;
  TransferState state = TransferState.running;
  FilesFailure? failure;

  double? get fraction => total == null || total == 0 ? null : (done / total!).clamp(0.0, 1.0);
}

class TransfersController extends ChangeNotifier {
  TransfersController({required this.engine});

  final Engine engine;

  /// The newest first.
  final transfers = <Transfer>[];
  var _next = 0;

  bool get busy => transfers.any((transfer) => transfer.state == TransferState.running);

  /// Where downloads go: a folder of the app's own, by connection.
  Directory downloadsOf(String connectionId) => Directory('${engine.dataDir.path}/downloads/${_safe(connectionId)}');

  static String _safe(String text) => text.replaceAll(RegExp(r'[^A-Za-z0-9._-]'), '_');

  /// Downloads `path` and returns the local file once done (null when it
  /// failed or was cancelled: the transfer says why).
  Future<File?> download(String code, String connectionId, String path, String name) {
    final local = '${downloadsOf(connectionId).path}/${_safe(name)}';
    return _run(
      code,
      Transfer(
        id: 'd${_next++}-${DateTime.now().microsecondsSinceEpoch}',
        connectionId: connectionId,
        name: name,
        direction: TransferDirection.download,
        remotePath: path,
        localPath: local,
      ),
    );
  }

  /// Uploads `local` to `path`; true once done.
  Future<bool> upload(String code, String connectionId, String local, String path) async {
    final name = path.split('/').last;
    final done = await _run(
      code,
      Transfer(
        id: 'u${_next++}-${DateTime.now().microsecondsSinceEpoch}',
        connectionId: connectionId,
        name: name,
        direction: TransferDirection.upload,
        remotePath: path,
        localPath: local,
      ),
    );
    return done != null;
  }

  Future<File?> _run(String code, Transfer transfer) async {
    transfers.insert(0, transfer);
    notifyListeners();
    final dir = engine.dataDir.path;
    final stream = transfer.direction == TransferDirection.download
        ? engine.bridge.filesDownload(
            code,
            dir,
            transfer.connectionId,
            transfer.remotePath,
            transfer.localPath,
            transfer.id,
          )
        : engine.bridge.filesUpload(
            code,
            dir,
            transfer.connectionId,
            transfer.localPath,
            transfer.remotePath,
            transfer.id,
          );
    try {
      await for (final progress in stream) {
        transfer.done = progress.done.toInt();
        transfer.total = progress.total?.toInt();
        notifyListeners();
      }
      transfer.state = TransferState.done;
      if (transfer.total != null) transfer.done = transfer.total!;
    } on FilesFailure catch (failure) {
      transfer.failure = failure;
      transfer.state = failure.kind == 'cancelled' ? TransferState.cancelled : TransferState.failed;
    } catch (error) {
      transfer.failure = FilesFailure(kind: 'other', message: describeError(error), expectedKey: '', seenKey: '');
      transfer.state = TransferState.failed;
    }
    notifyListeners();
    return transfer.state == TransferState.done ? File(transfer.localPath) : null;
  }

  void cancel(Transfer transfer) {
    if (transfer.state == TransferState.running) engine.bridge.filesCancel(transfer.id);
  }

  /// Forgets the transfers that ended.
  void clearEnded() {
    transfers.removeWhere((transfer) => transfer.state != TransferState.running);
    notifyListeners();
  }
}

enum TerminalStatus { connecting, running, ended, failed }

/// One shell: the screen's emulator, fed by the Rust side.
class TerminalSession {
  TerminalSession._(this.controller, this.id, this.connectionId, this.title);

  final TerminalsController controller;
  final String id;
  final String connectionId;
  final String title;
  final terminal = Terminal(maxLines: 5000);
  TerminalStatus status = TerminalStatus.connecting;
  FilesFailure? failure;

  /// How it ended: `exited`, `closed` or `failed`.
  String? ended;
  int? exitStatus;
  StreamSubscription<TerminalEvent>? _events;

  /// Applied to what is typed before it goes (the Ctrl and Alt of the
  /// screen's extra keys).
  String Function(String data)? modifiers;
  final _decoder = const Utf8Decoder(allowMalformed: true);

  Bridge get _bridge => controller.engine.bridge;

  void _start(String code) {
    status = TerminalStatus.connecting;
    failure = null;
    ended = null;
    // Keys and pastes go to the shell; new sizes too.
    terminal.onOutput = (data) => _bridge.terminalWrite(id, utf8.encode(modifiers?.call(data) ?? data));
    terminal.onResize = (cols, rows, _, _) {
      if (status == TerminalStatus.running) _bridge.terminalResize(id, cols, rows);
    };
    final stream = _bridge.terminalOpen(
      code,
      controller.engine.dataDir.path,
      connectionId,
      id,
      terminal.viewWidth,
      terminal.viewHeight,
    );
    var pending = <int>[];
    _events = stream.listen(
      (event) {
        if (status == TerminalStatus.connecting) {
          status = TerminalStatus.running;
          // The screen may have taken its size while the shell started.
          _bridge.terminalResize(id, terminal.viewWidth, terminal.viewHeight);
        }
        if (event.output.isNotEmpty) {
          // A character may be split between two packets.
          pending = [...pending, ...event.output];
          final text = _decodeComplete(pending);
          pending = text.$2;
          if (text.$1.isNotEmpty) terminal.write(text.$1);
        }
        if (event.ended != null) {
          ended = event.ended;
          exitStatus = event.status;
          status = event.ended == 'failed' ? TerminalStatus.failed : TerminalStatus.ended;
          if (event.ended == 'failed') {
            failure = FilesFailure(kind: 'other', message: event.message, expectedKey: '', seenKey: '');
          }
        }
        controller._changed();
      },
      onError: (Object error) {
        status = TerminalStatus.failed;
        failure = error is FilesFailure
            ? error
            : FilesFailure(kind: 'other', message: describeError(error), expectedKey: '', seenKey: '');
        controller._changed();
      },
      onDone: () {
        if (status == TerminalStatus.connecting || status == TerminalStatus.running) {
          status = TerminalStatus.ended;
        }
        controller._changed();
      },
    );
    controller._changed();
  }

  /// Text decoded up to the last whole character, and the bytes left.
  (String, List<int>) _decodeComplete(List<int> bytes) {
    var end = bytes.length;
    // Back off over an unfinished UTF-8 sequence at the end.
    for (var back = 1; back <= 3 && back <= bytes.length; back++) {
      final byte = bytes[bytes.length - back];
      if (byte & 0xC0 == 0x80) continue;
      final need = byte >= 0xF0
          ? 4
          : byte >= 0xE0
          ? 3
          : byte >= 0xC0
          ? 2
          : 1;
      if (need > back) end = bytes.length - back;
      break;
    }
    return (_decoder.convert(bytes.sublist(0, end)), bytes.sublist(end));
  }

  /// Sends text as if typed (the extra keys, a paste).
  void send(String text) {
    if (status == TerminalStatus.running) _bridge.terminalWrite(id, utf8.encode(text));
  }

  /// Starts the shell again after it ended or failed.
  Future<void> reconnect() async {
    await _events?.cancel();
    final code = controller.code;
    if (code != null) _start(code);
  }

  Future<void> close() async {
    _bridge.terminalClose(id);
    await _events?.cancel();
    controller._remove(this);
  }
}

class TerminalsController extends ChangeNotifier {
  TerminalsController({required this.engine});

  final Engine engine;
  final sessions = <TerminalSession>[];
  String? code;
  var _next = 0;

  /// Opens a shell on the connection `id`.
  TerminalSession open(String code, String connectionId, String title) {
    this.code = code;
    final count = sessions.where((session) => session.connectionId == connectionId).length;
    final session = TerminalSession._(
      this,
      't${_next++}-${DateTime.now().microsecondsSinceEpoch}',
      connectionId,
      count == 0 ? title : '$title (${count + 1})',
    );
    sessions.add(session);
    session._start(code);
    return session;
  }

  void _remove(TerminalSession session) {
    sessions.remove(session);
    _changed();
  }

  /// Every shell ends: the phone was unpaired.
  Future<void> closeAll() async {
    for (final session in [...sessions]) {
      await session.close();
    }
  }

  void _changed() => notifyListeners();
}
