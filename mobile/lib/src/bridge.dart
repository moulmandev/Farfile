// What the app asks of its Rust side (mobile/rust, through
// flutter_rust_bridge), behind an interface: the widgets and the background
// code take a [Bridge], the app gives them [RustBridge], and the tests a fake
// that needs no native library.

import 'package:flutter_rust_bridge/flutter_rust_bridge.dart'
    show AnyhowException;

import 'rust/api/alerts.dart' as alerts;
import 'rust/api/dashboard.dart' as dashboard;
import 'rust/api/files.dart' as files;
import 'rust/api/sync.dart' as sync;
import 'rust/api/terminal.dart' as terminal;
import 'rust/frb_generated.dart';

export 'rust/api/alerts.dart' show AlertView, PushTarget;
export 'rust/api/dashboard.dart' show DiskFigure, Figure, HistoryPoint, ServerHistory, ServerReading;
export 'rust/api/files.dart' show FileEntry, FilesFailure, TransferProgress;
export 'rust/api/sync.dart'
    show Connection, DeviceInfo, PairingInfo, SyncReport;
export 'rust/api/terminal.dart' show TerminalEvent;

abstract class Bridge {
  /// Reads a pairing code; throws when it is not one.
  sync.PairingInfo readPairing(String code);

  /// One round of synchronisation with the store of the pairing.
  Future<sync.SyncReport> syncNow({
    required String code,
    required String dataDir,
    required String deviceName,
    required String platform,
  });

  Future<List<sync.DeviceInfo>> knownDevices(String code, String dataDir);

  Future<List<sync.Connection>> connections(String code, String dataDir);

  Future<List<sync.Connection>> watchedServers(String code, String dataDir);

  /// Forgets what the Rust side keeps in the data folder.
  Future<void> forget(String dataDir);

  /// Where the alerts come from; null when they are off in the pairing.
  alerts.PushTarget? pushTarget(String code);

  /// One line of ntfy's stream or of a poll; null when it is not an alert
  /// of this pairing.
  alerts.AlertView? readStreamLine(String code, String line);

  Future<void> sendTestAlert({
    required String code,
    required String deviceName,
    required String title,
    required String body,
  });

  /// Reads a watched server over SSH. Failures to reach it come back in
  /// the reading ([ServerReading.state] `error`).
  Future<dashboard.ServerReading> readServer(String code, String dataDir, String id);

  /// Trusts the key a server now shows, after the user saw both.
  Future<void> trustHostKey({
    required String code,
    required String dataDir,
    required String id,
    required String fingerprint,
  });

  /// Closes the SSH sessions of the dashboard.
  Future<void> closeDashboard();

  /// A server's figures over the last `rangeSeconds`, for its charts: what
  /// this phone read, and what the server's collector kept. Call after
  /// [readServer], whose session it uses.
  Future<dashboard.ServerHistory> serverHistory(String id, int rangeSeconds);

  /// Forgets the figures read: the phone was unpaired.
  Future<void> forgetHistory();

  // Files on S3, SFTP and FTP connections. Failures throw [FilesFailure].

  /// Where the browser of a connection starts.
  Future<String> filesStart(String code, String dataDir, String id);

  Future<List<files.FileEntry>> filesList(
    String code,
    String dataDir,
    String id,
    String path,
  );

  Future<void> filesRename(
    String code,
    String dataDir,
    String id,
    String from,
    String to,
  );

  /// `kind`: `folder`, `file` or `link`; a folder goes with its content.
  Future<void> filesDelete(
    String code,
    String dataDir,
    String id,
    String path,
    String kind,
  );

  Future<void> filesCreateFolder(
    String code,
    String dataDir,
    String id,
    String path,
  );

  /// A link anyone can open for `seconds`; null where there is none (only
  /// S3 has them).
  Future<String?> filesShareLink(
    String code,
    String dataDir,
    String id,
    String path,
    int seconds,
  );

  /// Downloads `path` to `local`; the stream ends when it is done, or
  /// fails with [FilesFailure] (kind `cancelled` after [filesCancel]).
  Stream<files.TransferProgress> filesDownload(
    String code,
    String dataDir,
    String id,
    String path,
    String local,
    String transferId,
  );

  Stream<files.TransferProgress> filesUpload(
    String code,
    String dataDir,
    String id,
    String local,
    String path,
    String transferId,
  );

  void filesCancel(String transferId);

  /// Closes the browsing connection of a server (all when null).
  Future<void> filesClose(String? id);

  // SSH terminals.

  /// Starts a shell of `cols` × `rows` named `terminalId`: its output
  /// comes through the stream, which fails at once with [FilesFailure]
  /// when the server cannot be reached or refuses the login.
  Stream<terminal.TerminalEvent> terminalOpen(
    String code,
    String dataDir,
    String id,
    String terminalId,
    int cols,
    int rows,
  );

  void terminalWrite(String terminalId, List<int> data);

  void terminalResize(String terminalId, int cols, int rows);

  void terminalClose(String terminalId);
}

/// The real thing. [ensureRust] must have run in the isolate first.
class RustBridge implements Bridge {
  const RustBridge();

  @override
  sync.PairingInfo readPairing(String code) => sync.readPairing(code: code);

  @override
  Future<sync.SyncReport> syncNow({
    required String code,
    required String dataDir,
    required String deviceName,
    required String platform,
  }) => sync.syncNow(
    code: code,
    dataDir: dataDir,
    deviceName: deviceName,
    platform: platform,
  );

  @override
  Future<List<sync.DeviceInfo>> knownDevices(String code, String dataDir) =>
      sync.knownDevices(code: code, dataDir: dataDir);

  @override
  Future<List<sync.Connection>> connections(String code, String dataDir) =>
      sync.connections(code: code, dataDir: dataDir);

  @override
  Future<List<sync.Connection>> watchedServers(String code, String dataDir) =>
      sync.watchedServers(code: code, dataDir: dataDir);

  @override
  Future<void> forget(String dataDir) => sync.forget(dataDir: dataDir);

  @override
  alerts.PushTarget? pushTarget(String code) => alerts.pushTarget(code: code);

  @override
  alerts.AlertView? readStreamLine(String code, String line) =>
      alerts.readStreamLine(code: code, line: line);

  @override
  Future<void> sendTestAlert({
    required String code,
    required String deviceName,
    required String title,
    required String body,
  }) => alerts.sendTestAlert(
    code: code,
    deviceName: deviceName,
    title: title,
    body: body,
  );

  @override
  Future<dashboard.ServerReading> readServer(String code, String dataDir, String id) =>
      dashboard.readServer(code: code, dataDir: dataDir, id: id);

  @override
  Future<void> trustHostKey({
    required String code,
    required String dataDir,
    required String id,
    required String fingerprint,
  }) => dashboard.trustHostKey(
    code: code,
    dataDir: dataDir,
    id: id,
    fingerprint: fingerprint,
  );

  @override
  Future<void> closeDashboard() => dashboard.closeDashboard();

  @override
  Future<dashboard.ServerHistory> serverHistory(String id, int rangeSeconds) =>
      dashboard.serverHistory(id: id, rangeSeconds: rangeSeconds);

  @override
  Future<void> forgetHistory() => dashboard.forgetHistory();

  @override
  Future<String> filesStart(String code, String dataDir, String id) =>
      files.filesStart(code: code, dataDir: dataDir, id: id);

  @override
  Future<List<files.FileEntry>> filesList(
    String code,
    String dataDir,
    String id,
    String path,
  ) => files.filesList(code: code, dataDir: dataDir, id: id, path: path);

  @override
  Future<void> filesRename(
    String code,
    String dataDir,
    String id,
    String from,
    String to,
  ) => files.filesRename(
    code: code,
    dataDir: dataDir,
    id: id,
    from: from,
    to: to,
  );

  @override
  Future<void> filesDelete(
    String code,
    String dataDir,
    String id,
    String path,
    String kind,
  ) => files.filesDelete(
    code: code,
    dataDir: dataDir,
    id: id,
    path: path,
    kindName: kind,
  );

  @override
  Future<void> filesCreateFolder(
    String code,
    String dataDir,
    String id,
    String path,
  ) =>
      files.filesCreateFolder(code: code, dataDir: dataDir, id: id, path: path);

  @override
  Future<String?> filesShareLink(
    String code,
    String dataDir,
    String id,
    String path,
    int seconds,
  ) => files.filesShareLink(
    code: code,
    dataDir: dataDir,
    id: id,
    path: path,
    seconds: BigInt.from(seconds),
  );

  @override
  Stream<files.TransferProgress> filesDownload(
    String code,
    String dataDir,
    String id,
    String path,
    String local,
    String transferId,
  ) => files.filesDownload(
    code: code,
    dataDir: dataDir,
    id: id,
    path: path,
    local: local,
    transferId: transferId,
  );

  @override
  Stream<files.TransferProgress> filesUpload(
    String code,
    String dataDir,
    String id,
    String local,
    String path,
    String transferId,
  ) => files.filesUpload(
    code: code,
    dataDir: dataDir,
    id: id,
    local: local,
    path: path,
    transferId: transferId,
  );

  @override
  void filesCancel(String transferId) =>
      files.filesCancel(transferId: transferId);

  @override
  Future<void> filesClose(String? id) => files.filesClose(id: id);

  @override
  Stream<terminal.TerminalEvent> terminalOpen(
    String code,
    String dataDir,
    String id,
    String terminalId,
    int cols,
    int rows,
  ) => terminal.terminalOpen(
    code: code,
    dataDir: dataDir,
    id: id,
    terminalId: terminalId,
    cols: cols,
    rows: rows,
  );

  @override
  void terminalWrite(String terminalId, List<int> data) =>
      terminal.terminalWrite(terminalId: terminalId, data: data);

  @override
  void terminalResize(String terminalId, int cols, int rows) =>
      terminal.terminalResize(terminalId: terminalId, cols: cols, rows: rows);

  @override
  void terminalClose(String terminalId) =>
      terminal.terminalClose(terminalId: terminalId);
}

/// Loads the Rust library in this isolate, once. The app, its Android
/// service and its iOS background task each run in an isolate of their
/// own, and each must call it before using the bridge.
Future<void> ensureRust() async {
  if (RustLib.instance.initialized) return;
  await RustLib.init();
}

/// An error in a few words for the user: the message of a Rust error
/// rather than its type.
String describeError(Object error) {
  if (error is AnyhowException) return error.message.split('\n').first;
  if (error is files.FilesFailure) return error.message.split('\n').first;
  final text = error.toString();
  for (final prefix in ['Exception: ', 'HttpException: ', 'SocketException: ']) {
    if (text.startsWith(prefix)) return text.substring(prefix.length);
  }
  return text;
}
