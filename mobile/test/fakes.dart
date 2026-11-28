// Stand-ins for the Rust side and the network, so that the tests need
// neither the native library nor a server.

import 'dart:async';
import 'dart:convert';
import 'dart:io';
import 'dart:typed_data';

import 'package:farfile/src/app_controller.dart';
import 'package:farfile/src/background.dart';
import 'package:farfile/src/bridge.dart';
import 'package:farfile/src/engine.dart';
import 'package:farfile/src/notifier.dart';
import 'package:farfile/src/ntfy.dart';
import 'package:farfile/src/secrets.dart';
import 'package:flutter_rust_bridge/flutter_rust_bridge.dart' show AnyhowException;

const goodCode = 'farfile://pair#good';

const target = PushTarget(
  server: 'https://ntfy.example',
  topic: 'fftest',
  streamUrl: 'https://ntfy.example/fftest/json',
  pollUrl: 'https://ntfy.example/fftest/json?poll=1',
);

/// A line of ntfy's stream holding `alert` (as the Rust side would read
/// it), or a message of someone else when `alert` is null.
String messageLine(String id, {Map<String, Object?>? alert}) => jsonEncode({
  'id': id,
  'time': 1,
  'event': 'message',
  'topic': 'fftest',
  'message': alert == null ? 'hello' : 'alert:${jsonEncode(alert)}',
});

const keepalive = '{"id":"k","time":2,"event":"keepalive","topic":"fftest"}';

Map<String, Object?> alertJson(
  String id, {
  String server = 'LordsHelper',
  String serverId = 'p1',
  String level = 'critical',
  String metric = 'disk:/',
  int at = 1764288000000,
}) => {
  'id': id,
  'at': at,
  'server_id': serverId,
  'server': server,
  'metric': metric,
  'level': level,
  'title': '$server: $metric',
  'body': 'Threshold 95 %',
  'from': 'THEO-PC',
};

class FakeBridge implements Bridge {
  FakeBridge({this.push = target});

  PushTarget? push;
  int syncs = 0;
  bool syncFails = false;
  bool forgotten = false;
  final sentTests = <String>[];

  List<Connection> connectionList = const [
    Connection(
      id: 'p1',
      title: 'LordsHelper',
      protocol: 'sftp',
      host: 'lords.example.com',
      port: 2222,
      user: 'theo',
      region: '',
      initialPath: '/var/www',
      folder: 'Prod',
      favorite: true,
      color: 'blue',
      tags: ['web'],
      hasSecret: true,
      watched: true,
    ),
    Connection(
      id: 'p0',
      title: 'Wasabi',
      protocol: 's3',
      host: 's3.eu-west-2.wasabisys.com',
      port: 0,
      user: 'AKEXAMPLE',
      region: 'eu-west-2',
      initialPath: '',
      folder: '',
      favorite: false,
      color: '',
      tags: [],
      hasSecret: false,
      watched: false,
    ),
  ];

  @override
  PairingInfo readPairing(String code) {
    if (!code.trim().startsWith(goodCode)) {
      throw AnyhowException('not a pairing code of Farfile');
    }
    return PairingInfo(
      from: 'THEO-PC',
      store: 's3://cdn.example.com/farfile (s3.eu-west-2.wasabisys.com)',
      keyId: '0123456789abcdef',
      pushServer: push?.server,
    );
  }

  @override
  Future<SyncReport> syncNow({
    required String code,
    required String dataDir,
    required String deviceName,
    required String platform,
  }) async {
    syncs++;
    if (syncFails) throw AnyhowException('no connection');
    return SyncReport(
      changed: 3,
      uploaded: true,
      at: DateTime.now().millisecondsSinceEpoch,
      connections: connectionList.length,
      devices: await knownDevices(code, dataDir),
    );
  }

  @override
  Future<List<DeviceInfo>> knownDevices(String code, String dataDir) async =>
      syncs == 0
      ? const []
      : [
          DeviceInfo(
            id: 'a',
            name: 'Test phone',
            platform: 'android',
            seen: DateTime.now().millisecondsSinceEpoch,
            thisDevice: true,
          ),
          const DeviceInfo(id: 'b', name: 'THEO-PC', platform: 'windows', seen: 0, thisDevice: false),
        ];

  @override
  Future<List<Connection>> connections(String code, String dataDir) async =>
      syncs == 0 ? const [] : connectionList;

  @override
  Future<List<Connection>> watchedServers(String code, String dataDir) async =>
      syncs == 0 ? const [] : connectionList.where((c) => c.watched).toList();

  @override
  Future<void> forget(String dataDir) async => forgotten = true;

  @override
  PushTarget? pushTarget(String code) => push;

  @override
  AlertView? readStreamLine(String code, String line) {
    final json = jsonDecode(line) as Map<String, dynamic>;
    final message = json['message'];
    if (json['event'] != 'message' || message is! String || !message.startsWith('alert:')) {
      return null;
    }
    final alert = jsonDecode(message.substring(6)) as Map<String, dynamic>;
    return AlertView(
      id: alert['id'] as String,
      ntfyId: json['id'] as String,
      at: alert['at'] as int,
      serverId: alert['server_id'] as String,
      server: alert['server'] as String,
      metric: alert['metric'] as String,
      level: alert['level'] as String,
      title: alert['title'] as String,
      body: alert['body'] as String,
      from: alert['from'] as String,
    );
  }

  @override
  Future<void> sendTestAlert({
    required String code,
    required String deviceName,
    required String title,
    required String body,
  }) async => sentTests.add(title);

  /// What each server reads as; a server not here reads as [okReading].
  final readingsById = <String, ServerReading>{};
  final reads = <String>[];
  final trusted = <String, String>{};
  int closes = 0;

  @override
  Future<ServerReading> readServer(String code, String dataDir, String id) async {
    reads.add(id);
    if (trusted.containsKey(id)) return okReading(id);
    return readingsById[id] ?? okReading(id);
  }

  @override
  Future<void> trustHostKey({
    required String code,
    required String dataDir,
    required String id,
    required String fingerprint,
  }) async => trusted[id] = fingerprint;

  @override
  Future<void> closeDashboard() async => closes++;

  /// The ranges asked for, by server.
  final historyAsks = <String, List<int>>{};
  bool historyForgotten = false;

  @override
  Future<ServerHistory> serverHistory(String id, int rangeSeconds) async {
    historyAsks.putIfAbsent(id, () => []).add(rangeSeconds);
    return sampleHistory(rangeSeconds);
  }

  @override
  Future<void> forgetHistory() async => historyForgotten = true;

  // Files: a tree in memory, every call noted.

  /// The entries of each folder, by path.
  final remoteFiles = <String, List<FileEntry>>{};
  String filesStartPath = '/home/dev';
  final fileCalls = <String>[];

  /// Thrown by the next listing, then forgotten.
  FilesFailure? nextListFailure;

  /// What a download writes.
  String downloadContent = 'hello from the server';

  @override
  Future<String> filesStart(String code, String dataDir, String id) async => filesStartPath;

  @override
  Future<List<FileEntry>> filesList(String code, String dataDir, String id, String path) async {
    fileCalls.add('list $path');
    final failure = nextListFailure;
    if (failure != null) {
      nextListFailure = null;
      throw failure;
    }
    return remoteFiles[path] ?? [];
  }

  @override
  Future<void> filesRename(String code, String dataDir, String id, String from, String to) async {
    fileCalls.add('rename $from $to');
  }

  @override
  Future<void> filesDelete(String code, String dataDir, String id, String path, String kind) async {
    fileCalls.add('delete $path $kind');
    for (final entries in remoteFiles.values) {
      entries.removeWhere((entry) => entry.path == path);
    }
  }

  @override
  Future<void> filesCreateFolder(String code, String dataDir, String id, String path) async {
    fileCalls.add('mkdir $path');
  }

  @override
  Future<String?> filesShareLink(String code, String dataDir, String id, String path, int seconds) async {
    fileCalls.add('link $path $seconds');
    return 'https://s3.example/share?sig=1';
  }

  @override
  Stream<TransferProgress> filesDownload(
    String code,
    String dataDir,
    String id,
    String path,
    String local,
    String transferId,
  ) async* {
    fileCalls.add('download $path');
    final bytes = utf8.encode(downloadContent);
    yield TransferProgress(done: BigInt.zero, total: BigInt.from(bytes.length));
    final file = File(local);
    await file.parent.create(recursive: true);
    await file.writeAsBytes(bytes);
    yield TransferProgress(done: BigInt.from(bytes.length), total: BigInt.from(bytes.length));
  }

  @override
  Stream<TransferProgress> filesUpload(
    String code,
    String dataDir,
    String id,
    String local,
    String path,
    String transferId,
  ) async* {
    fileCalls.add('upload $local $path');
    yield TransferProgress(done: BigInt.from(3), total: BigInt.from(3));
  }

  @override
  void filesCancel(String transferId) => fileCalls.add('cancel $transferId');

  @override
  Future<void> filesClose(String? id) async => fileCalls.add('close $id');

  // Terminals: their output pushed by the tests, what is typed noted.

  final terminalStreams = <String, StreamController<TerminalEvent>>{};
  final typed = <String, List<int>>{};
  final terminalCalls = <String>[];

  @override
  Stream<TerminalEvent> terminalOpen(String code, String dataDir, String id, String terminalId, int cols, int rows) {
    terminalCalls.add('open $id $cols×$rows');
    final controller = StreamController<TerminalEvent>();
    terminalStreams[terminalId] = controller;
    return controller.stream;
  }

  @override
  void terminalWrite(String terminalId, List<int> data) => typed.putIfAbsent(terminalId, () => []).addAll(data);

  @override
  void terminalResize(String terminalId, int cols, int rows) => terminalCalls.add('resize $cols×$rows');

  @override
  void terminalClose(String terminalId) => terminalCalls.add('close $terminalId');
}

FileEntry fileEntry(String folder, String name, {String kind = 'file', int? size, int? modified}) => FileEntry(
  name: name,
  path: folder.endsWith('/') ? '$folder$name' : '$folder/$name',
  kind: kind,
  size: size == null ? null : BigInt.from(size),
  modified: modified,
  permissions: kind == 'folder' ? 'rwxr-xr-x' : 'rw-r--r--',
);

/// What a shell prints, as the Rust side sends it.
TerminalEvent output(String text) =>
    TerminalEvent(output: Uint8List.fromList(utf8.encode(text)), ended: null, status: null, message: '');

/// Half an hour of figures, one a minute, ending now: the processor
/// climbing, the memory flat, the network busy.
ServerHistory sampleHistory(int rangeSeconds, {int? now}) {
  final end = now ?? DateTime.now().millisecondsSinceEpoch ~/ 1000;
  return ServerHistory(
    points: [
      for (var minute = 30; minute >= 0; minute--)
        HistoryPoint(
          at: end - minute * 60,
          cpu: 10.0 + (30 - minute),
          memory: 70,
          disk: 35,
          load: 0.2,
          received: 2000.0 * (31 - minute),
          sent: 500,
        ),
    ],
    fromCollector: rangeSeconds > 1800,
    stepSeconds: (rangeSeconds ~/ 240).clamp(5, 1 << 30),
  );
}

Figure figure(double value, String level) =>
    Figure(value: value, level: level, warning: 85, critical: 95);

/// A Linux server read in full: the root disk nearly full, the rest fine.
ServerReading okReading(String id) => ServerReading(
  id: id,
  state: 'ok',
  errorKind: '',
  error: '',
  expectedKey: '',
  seenKey: '',
  host: 'lords',
  system: 'Debian GNU/Linux 13 (trixie)',
  uptimeSeconds: 3 * 86400 + 4 * 3600 + 60,
  cpu: figure(23, 'ok'),
  memory: figure(52, 'ok'),
  memoryUsed: BigInt.from(4) * BigInt.from(1 << 30),
  memoryTotal: BigInt.from(8) * BigInt.from(1 << 30),
  swap: null,
  swapUsed: BigInt.zero,
  swapTotal: BigInt.zero,
  load: Figure(value: 0.42, level: 'ok', warning: 2, critical: 4),
  loadAverage: Float64List.fromList([0.5, 0.84, 0.9]),
  cores: 2,
  disks: [
    DiskFigure(
      mount: '/',
      device: '/dev/sda1',
      size: BigInt.from(100) * BigInt.from(1 << 30),
      used: BigInt.from(96) * BigInt.from(1 << 30),
      available: BigInt.from(4) * BigInt.from(1 << 30),
      percent: 96,
      level: 'critical',
      warning: 85,
    ),
    DiskFigure(
      mount: '/data',
      device: '/dev/sdb1',
      size: BigInt.from(500) * BigInt.from(1 << 30),
      used: BigInt.from(100) * BigInt.from(1 << 30),
      available: BigInt.from(400) * BigInt.from(1 << 30),
      percent: 20,
      level: 'ok',
      warning: 85,
    ),
  ],
  receivedPerSecond: 2048,
  sentPerSecond: 512,
  at: 0,
);

/// Answers each `open` with the next of `script`: a list of lines (the
/// stream then ends), an error to throw, or a [StreamController] to feed
/// by hand.
class FakeLineSource implements LineSource {
  FakeLineSource([List<Object>? script]) : script = script ?? [];

  final List<Object> script;
  final opened = <Uri>[];

  /// What every poll gets, whatever the script.
  List<String> pollLines = const [];

  @override
  Future<Stream<String>> open(Uri url) async {
    opened.add(url);
    if (url.queryParameters['poll'] == '1') return Stream.fromIterable(pollLines);
    if (script.isEmpty) return const Stream.empty();
    final next = script.removeAt(0);
    if (next is List<String>) return Stream.fromIterable(next);
    if (next is StreamController<String>) return next.stream;
    throw next;
  }
}

class Harness {
  Harness._(this.dir, this.bridge, this.secrets, this.notifier, this.lines, this.background, this.engine);

  static Future<Harness> create({String? code, PushTarget? push = target}) async {
    final dir = await Directory.systemTemp.createTemp('farfile-test');
    final bridge = FakeBridge(push: push);
    final secrets = MemorySecretStore(code);
    final notifier = FakeNotifier();
    final lines = FakeLineSource();
    final background = FakeBackground();
    final engine = Engine(
      bridge: bridge,
      secrets: secrets,
      dataDir: dir,
      notifier: notifier,
      device: const DeviceName('Test phone', 'android'),
      lines: lines,
    );
    return Harness._(dir, bridge, secrets, notifier, lines, background, engine);
  }

  final Directory dir;
  final FakeBridge bridge;
  final MemorySecretStore secrets;
  final FakeNotifier notifier;
  final FakeLineSource lines;
  final FakeBackground background;
  final Engine engine;

  late final controller = AppController(engine: engine, background: background);

  Future<void> dispose() async {
    try {
      await dir.delete(recursive: true);
    } on FileSystemException {
      // Windows may still hold a file for a moment.
    }
  }
}
