// The state of the app's screens, and what they can do. One instance for
// the app's life, given to the widgets through [AppScope].

import 'dart:async';

import 'package:flutter/widgets.dart';

import '../l10n/app_localizations.dart';
import 'alerts_store.dart';
import 'background.dart';
import 'bridge.dart';
import 'dashboard.dart';
import 'engine.dart';
import 'notifier.dart';
import 'ntfy.dart';
import 'prefs.dart';
import 'remote_files.dart';

class AppController extends ChangeNotifier with WidgetsBindingObserver {
  AppController({required this.engine, required this.background});

  final Engine engine;
  final BackgroundAlerts background;

  /// The live figures of the watched servers.
  late final dashboard = DashboardController(engine: engine);

  /// The downloads and uploads of the file browser.
  late final transfers = TransfersController(engine: engine);

  /// The SSH terminals open.
  late final terminals = TerminalsController(engine: engine);

  bool loaded = false;
  String? code;
  PairingInfo? pairing;
  PushTarget? push;
  Prefs prefs = Prefs();
  List<StoredAlert> alerts = const [];
  List<Connection> connections = const [];
  List<Connection> watched = const [];
  List<DeviceInfo> devices = const [];
  bool syncing = false;

  /// Pairing is under way: the pairing screen stays until it is done.
  bool pairingNow = false;

  /// A code opened from a link while the app runs, waiting for the pairing
  /// screen to show it.
  final pendingCode = ValueNotifier<String?>(null);

  AlertListener? _listener;
  bool _foreground = true;
  AppLocalizations? _text;

  bool get paired => code != null;

  /// The text of notifications shown while the app runs.
  set text(AppLocalizations value) => _text = value;

  Future<void> load() async {
    WidgetsBinding.instance.addObserver(this);
    background.listen(_onBackgroundMessage);
    code = await engine.code();
    final code_ = code;
    if (code_ != null) {
      try {
        pairing = engine.bridge.readPairing(code_);
        push = engine.bridge.pushTarget(code_);
      } catch (_) {
        // A code this version cannot read any more: pair again.
        code = null;
      }
    }
    await _reload();
    loaded = true;
    notifyListeners();
    if (paired) {
      await _startListening();
      unawaited(engine.syncIfStale(code!).then((_) => _reload()));
    }
  }

  /// Stops listening and following the app's life.
  Future<void> close() async {
    WidgetsBinding.instance.removeObserver(this);
    background.unlisten(_onBackgroundMessage);
    await _stopListening();
  }

  @override
  void dispose() {
    unawaited(close());
    pendingCode.dispose();
    dashboard.dispose();
    super.dispose();
  }

  /// Reads what is kept on the phone again.
  Future<void> _reload() async {
    prefs = await engine.prefs();
    alerts = (await engine.alerts.load()).alerts;
    final code = this.code;
    if (code != null) {
      final dir = engine.dataDir.path;
      try {
        connections = await engine.bridge.connections(code, dir);
        watched = await engine.bridge.watchedServers(code, dir);
        devices = await engine.bridge.knownDevices(code, dir);
      } catch (_) {
        // Nothing kept yet: the lists stay empty until a synchronisation.
      }
    } else {
      connections = const [];
      watched = const [];
      devices = const [];
    }
    notifyListeners();
  }

  void _onBackgroundMessage(Object message) => unawaited(_reload());

  @override
  void didChangeAppLifecycleState(AppLifecycleState state) {
    final foreground = state == AppLifecycleState.resumed;
    if (foreground == _foreground) return;
    _foreground = foreground;
    dashboard.foreground = foreground;
    if (foreground) {
      unawaited(_reload());
      unawaited(_startListening());
    } else if (!background.listensLive || !prefs.backgroundAlerts) {
      // iOS ends the connection anyway; Android without the service too.
      unawaited(_stopListening());
    }
  }

  /// Listens while the app is open, unless the Android service already
  /// does (it would show each alert twice).
  Future<void> _startListening() async {
    final code = this.code;
    if (code == null) return;
    if (background.listensLive && prefs.backgroundAlerts) {
      if (!await background.running) await background.enable(_textOrSystem());
      return;
    }
    if (_listener?.running ?? false) {
      _listener!.retryNow();
      return;
    }
    final data = await engine.alerts.load();
    _listener = engine.listener(
      code,
      // In front, the list shows them; a notification still tells of them
      // from another screen, as other apps do.
      notify: true,
      lastId: data.lastNtfyId,
      text: _text,
      onAlert: (_) => unawaited(_reload()),
    )?..start();
  }

  Future<void> _stopListening() async {
    final listener = _listener;
    _listener = null;
    await listener?.stop();
  }

  AppLocalizations _textOrSystem() => _text ?? textForSystem();

  /// Reads a code without keeping it; throws when it is not one.
  PairingInfo readPairing(String code) => engine.bridge.readPairing(code.trim());

  /// Pairs with the computer of `code`: keeps the code, synchronises, and
  /// starts receiving alerts. Returns why the first synchronisation failed,
  /// null when it worked (the phone is paired either way).
  Future<String?> pair(String code, AppLocalizations text) async {
    code = code.trim();
    final info = engine.bridge.readPairing(code);
    pairingNow = true;
    notifyListeners();
    try {
      if (paired) await _unpairQuietly();
      await engine.secrets.writeCode(code);
      this.code = code;
      pairing = info;
      push = engine.bridge.pushTarget(code);

      String? failure;
      try {
        await engine.sync(code);
      } catch (error) {
        failure = describeError(error);
      }
      await engine.notifier.init(text);
      await engine.notifier.requestPermission();
      if (push != null) {
        // What came in the last hours, without a notification for each.
        try {
          await engine.poll(code, notify: false);
        } catch (_) {
          // The stream catches up anyway.
        }
      }
      await _reload();
      await _startListening();
      return failure;
    } finally {
      pairingNow = false;
      notifyListeners();
    }
  }

  /// Synchronises now; returns why it failed, null when it worked.
  Future<String?> sync() async {
    final code = this.code;
    if (code == null || syncing) return null;
    syncing = true;
    notifyListeners();
    try {
      await engine.sync(code);
      return null;
    } catch (error) {
      return describeError(error);
    } finally {
      syncing = false;
      await _reload();
    }
  }

  /// Asks ntfy for what came while away (pull to refresh); returns why it
  /// failed, null when it worked.
  Future<String?> refreshAlerts() async {
    final code = this.code;
    if (code == null || push == null) return null;
    try {
      await engine.poll(code, notify: false);
      return null;
    } catch (error) {
      return describeError(error);
    } finally {
      await _reload();
    }
  }

  Future<void> setBackgroundAlerts(bool on, AppLocalizations text) async {
    prefs.backgroundAlerts = on;
    await prefs.save(engine.dataDir);
    if (on) {
      await engine.notifier.init(text);
      await engine.notifier.requestPermission();
      if (paired && push != null) {
        await background.enable(text);
        if (background.listensLive) await _stopListening();
      }
    } else {
      await background.disable();
      if (_foreground) await _startListening();
    }
    notifyListeners();
  }

  /// Sends a test alert through ntfy; returns why it failed, null when it
  /// was sent.
  Future<String?> sendTest(AppLocalizations text) async {
    final code = this.code;
    if (code == null) return null;
    try {
      await engine.bridge.sendTestAlert(
        code: code,
        deviceName: engine.device.name,
        title: text.testTitle,
        body: text.testBody(engine.device.name),
      );
      return null;
    } catch (error) {
      return describeError(error);
    }
  }

  /// Forgets the pairing and everything it brought.
  Future<void> unpair() async {
    await _unpairQuietly();
    await _reload();
  }

  Future<void> _unpairQuietly() async {
    await _stopListening();
    await dashboard.forget();
    await terminals.closeAll();
    try {
      await engine.bridge.filesClose(null);
    } catch (_) {
      // Nothing open.
    }
    await background.disable();
    await engine.unpair();
    code = null;
    pairing = null;
    push = null;
    alerts = const [];
    notifyListeners();
  }

  /// The alerts about one server, newest first.
  List<StoredAlert> alertsOf(String serverId) =>
      [for (final alert in alerts) if (alert.serverId == serverId) alert];
}

/// Gives the controller to the widgets below.
class AppScope extends InheritedNotifier<AppController> {
  const AppScope({
    super.key,
    required AppController controller,
    required super.child,
  }) : super(notifier: controller);

  static AppController of(BuildContext context) =>
      context.dependOnInheritedWidgetOfExactType<AppScope>()!.notifier!;
}
