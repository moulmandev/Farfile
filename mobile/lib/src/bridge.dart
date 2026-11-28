// What the app asks of its Rust side (mobile/rust, through
// flutter_rust_bridge), behind an interface: the widgets and the background
// code take a [Bridge], the app gives them [RustBridge], and the tests a fake
// that needs no native library.

import 'package:flutter_rust_bridge/flutter_rust_bridge.dart'
    show AnyhowException;

import 'rust/api/alerts.dart' as alerts;
import 'rust/api/dashboard.dart' as dashboard;
import 'rust/api/sync.dart' as sync;
import 'rust/frb_generated.dart';

export 'rust/api/alerts.dart' show AlertView, PushTarget;
export 'rust/api/dashboard.dart' show DiskFigure, Figure, HistoryPoint, ServerHistory, ServerReading;
export 'rust/api/sync.dart'
    show Connection, DeviceInfo, PairingInfo, SyncReport;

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
  final text = error.toString();
  for (final prefix in ['Exception: ', 'HttpException: ', 'SocketException: ']) {
    if (text.startsWith(prefix)) return text.substring(prefix.length);
  }
  return text;
}
