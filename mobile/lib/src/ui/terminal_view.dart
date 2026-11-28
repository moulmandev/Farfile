// The SSH terminal: a full screen emulator (xterm), a row of the keys a
// phone keyboard lacks (Esc, Tab, Ctrl, Alt, arrows and a few symbols),
// copy, paste, larger or smaller text (also with two fingers), several
// shells to switch between, and the screen kept on while one shows.

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:wakelock_plus/wakelock_plus.dart';
import 'package:xterm/xterm.dart';

import '../../l10n/app_localizations.dart';
import '../app_controller.dart';
import '../remote_files.dart';
import 'files_view.dart' show filesFailureText, trustChangedKey;

class TerminalScreen extends StatefulWidget {
  const TerminalScreen({super.key, required this.session});

  final TerminalSession session;

  @override
  State<TerminalScreen> createState() => _TerminalScreenState();
}

class _TerminalScreenState extends State<TerminalScreen> {
  final _view = TerminalController();
  double _fontSize = 13;
  bool _ctrl = false;
  bool _alt = false;

  /// Two fingers on the screen: their start distance and the size then.
  final _pointers = <int, Offset>{};
  double? _pinchStart;
  double _pinchFont = 13;

  TerminalSession get _session => widget.session;

  @override
  void initState() {
    super.initState();
    WakelockPlus.enable().catchError((_) {});
    _session.modifiers = _modify;
  }

  @override
  void dispose() {
    _session.modifiers = null;
    WakelockPlus.disable().catchError((_) {});
    _view.dispose();
    super.dispose();
  }

  /// Ctrl and Alt from the extra keys apply to the next key typed.
  String _modify(String data) {
    if (!_ctrl && !_alt) return data;
    var out = data;
    if (_ctrl && out.length == 1) {
      final code = out.toUpperCase().codeUnitAt(0);
      if (code >= 0x40 && code <= 0x5F) out = String.fromCharCode(code & 0x1F);
    }
    if (_alt) out = '\x1b$out';
    setState(() {
      _ctrl = false;
      _alt = false;
    });
    return out;
  }

  void _key(TerminalKey key) {
    // Cleared first: the key's sequence then goes through [_modify].
    final (ctrl, alt) = (_ctrl, _alt);
    if (ctrl || alt) setState(() => _ctrl = _alt = false);
    _session.terminal.keyInput(key, ctrl: ctrl, alt: alt);
  }

  Future<void> _copy() async {
    final selection = _view.selection;
    if (selection == null) return;
    await Clipboard.setData(ClipboardData(text: _session.terminal.buffer.getText(selection)));
    _view.clearSelection();
    if (mounted) {
      final text = AppLocalizations.of(context);
      ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(text.copied)));
    }
  }

  Future<void> _paste() async {
    final data = await Clipboard.getData(Clipboard.kTextPlain);
    final text = data?.text;
    if (text != null && text.isNotEmpty) _session.terminal.paste(text);
  }

  void _setFont(double size) => setState(() => _fontSize = size.clamp(8, 28));

  void _pointerDown(PointerDownEvent event) {
    _pointers[event.pointer] = event.position;
    if (_pointers.length == 2) {
      final points = _pointers.values.toList();
      _pinchStart = (points[0] - points[1]).distance;
      _pinchFont = _fontSize;
    }
  }

  void _pointerMove(PointerMoveEvent event) {
    if (!_pointers.containsKey(event.pointer)) return;
    _pointers[event.pointer] = event.position;
    final start = _pinchStart;
    if (_pointers.length == 2 && start != null && start > 0) {
      final points = _pointers.values.toList();
      _setFont(_pinchFont * (points[0] - points[1]).distance / start);
    }
  }

  void _pointerUp(PointerEvent event) {
    _pointers.remove(event.pointer);
    if (_pointers.length < 2) _pinchStart = null;
  }

  void _switchTo(TerminalSession session) {
    if (identical(session, _session)) return;
    Navigator.of(context).pushReplacement(MaterialPageRoute(builder: (_) => TerminalScreen(session: session)));
  }

  void _newTerminal() {
    final controller = AppScope.of(context);
    final code = controller.code;
    if (code == null) return;
    final title = _session.title.replaceAll(RegExp(r' \(\d+\)$'), '');
    final session = controller.terminals.open(code, _session.connectionId, title);
    _switchTo(session);
  }

  Future<void> _close() async {
    await _session.close();
    if (mounted) Navigator.of(context).pop();
  }

  @override
  Widget build(BuildContext context) {
    final controller = AppScope.of(context);
    final text = AppLocalizations.of(context);
    return ListenableBuilder(
      listenable: controller.terminals,
      builder: (context, _) {
        final sessions = controller.terminals.sessions;
        return Scaffold(
          backgroundColor: TerminalThemes.defaultTheme.background,
          appBar: AppBar(
            title: sessions.length > 1
                ? PopupMenuButton<TerminalSession>(
                    key: const Key('terminal-sessions'),
                    tooltip: text.terminalSessions,
                    onSelected: _switchTo,
                    itemBuilder: (context) => [
                      for (final session in sessions)
                        CheckedPopupMenuItem(
                          value: session,
                          checked: identical(session, _session),
                          child: Text(session.title),
                        ),
                    ],
                    child: Row(
                      mainAxisSize: MainAxisSize.min,
                      children: [
                        Flexible(child: Text(_session.title, overflow: TextOverflow.ellipsis)),
                        const Icon(Icons.arrow_drop_down),
                      ],
                    ),
                  )
                : Text(_session.title),
            actions: [
              IconButton(tooltip: text.terminalPaste, icon: const Icon(Icons.content_paste), onPressed: _paste),
              PopupMenuButton<String>(
                key: const Key('terminal-menu'),
                onSelected: (choice) => switch (choice) {
                  'copy' => _copy(),
                  'bigger' => _setFont(_fontSize + 1),
                  'smaller' => _setFont(_fontSize - 1),
                  'new' => _newTerminal(),
                  'reconnect' => _session.reconnect(),
                  _ => _close(),
                },
                itemBuilder: (context) => [
                  PopupMenuItem(value: 'copy', child: Text(text.terminalCopy)),
                  PopupMenuItem(value: 'bigger', child: Text(text.terminalBigger)),
                  PopupMenuItem(value: 'smaller', child: Text(text.terminalSmaller)),
                  PopupMenuItem(value: 'new', child: Text(text.terminalNew)),
                  if (_session.status == TerminalStatus.ended || _session.status == TerminalStatus.failed)
                    PopupMenuItem(value: 'reconnect', child: Text(text.terminalReconnect)),
                  PopupMenuItem(value: 'close', child: Text(text.terminalClose)),
                ],
              ),
            ],
          ),
          body: SafeArea(
            child: Column(
              children: [
                if (_session.status != TerminalStatus.running) _StatusBar(session: _session),
                Expanded(
                  child: Listener(
                    onPointerDown: _pointerDown,
                    onPointerMove: _pointerMove,
                    onPointerUp: _pointerUp,
                    onPointerCancel: _pointerUp,
                    child: TerminalView(
                      _session.terminal,
                      key: Key('terminal-${_session.id}'),
                      controller: _view,
                      autofocus: true,
                      textStyle: TerminalStyle(fontSize: _fontSize),
                      padding: const EdgeInsets.all(4),
                    ),
                  ),
                ),
                _ExtraKeys(
                  ctrl: _ctrl,
                  alt: _alt,
                  onCtrl: () => setState(() => _ctrl = !_ctrl),
                  onAlt: () => setState(() => _alt = !_alt),
                  onKey: _key,
                  onText: (value) => _session.send(_modify(value)),
                ),
              ],
            ),
          ),
        );
      },
    );
  }
}

class _StatusBar extends StatelessWidget {
  const _StatusBar({required this.session});

  final TerminalSession session;

  @override
  Widget build(BuildContext context) {
    final text = AppLocalizations.of(context);
    final theme = Theme.of(context);
    final failure = session.failure;
    final (message, busy) = switch (session.status) {
      TerminalStatus.connecting => (text.terminalConnecting, true),
      TerminalStatus.failed => (failure == null ? text.terminalEnded : filesFailureText(failure, text), false),
      _ => (session.exitStatus == null ? text.terminalEnded : text.terminalExited('${session.exitStatus}'), false),
    };
    return Material(
      color: theme.colorScheme.surfaceContainerHigh,
      child: Padding(
        padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 6),
        child: Row(
          children: [
            if (busy) const SizedBox.square(dimension: 16, child: CircularProgressIndicator(strokeWidth: 2)),
            if (busy) const SizedBox(width: 8),
            Expanded(child: Text(message, key: const Key('terminal-status'))),
            if (failure?.kind == 'host_key')
              TextButton(
                onPressed: () async {
                  if (await trustChangedKey(context, session.connectionId, failure!)) await session.reconnect();
                },
                child: Text(text.readHostKeyAction),
              )
            else if (!busy)
              TextButton(onPressed: session.reconnect, child: Text(text.terminalReconnect)),
          ],
        ),
      ),
    );
  }
}

/// The keys a phone keyboard lacks.
class _ExtraKeys extends StatelessWidget {
  const _ExtraKeys({
    required this.ctrl,
    required this.alt,
    required this.onCtrl,
    required this.onAlt,
    required this.onKey,
    required this.onText,
  });

  final bool ctrl;
  final bool alt;
  final VoidCallback onCtrl;
  final VoidCallback onAlt;
  final void Function(TerminalKey key) onKey;
  final void Function(String text) onText;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    Widget key(String label, VoidCallback onPressed, {bool on = false, String? semantics}) => Padding(
      padding: const EdgeInsets.symmetric(horizontal: 2),
      child: Semantics(
        label: semantics,
        button: true,
        child: TextButton(
          key: Key('key-$label'),
          style: TextButton.styleFrom(
            minimumSize: const Size(44, 40),
            padding: const EdgeInsets.symmetric(horizontal: 8),
            backgroundColor: on ? theme.colorScheme.primaryContainer : null,
            foregroundColor: on ? theme.colorScheme.onPrimaryContainer : Colors.white,
          ),
          onPressed: onPressed,
          child: Text(label, style: const TextStyle(fontFamily: 'monospace', fontSize: 15)),
        ),
      ),
    );
    return Material(
      color: const Color(0xFF202124),
      child: SingleChildScrollView(
        scrollDirection: Axis.horizontal,
        padding: const EdgeInsets.symmetric(horizontal: 4, vertical: 2),
        child: Row(
          children: [
            key('Esc', () => onKey(TerminalKey.escape)),
            key('Tab', () => onKey(TerminalKey.tab)),
            key('Ctrl', onCtrl, on: ctrl),
            key('Alt', onAlt, on: alt),
            key('←', () => onKey(TerminalKey.arrowLeft), semantics: 'Left'),
            key('↑', () => onKey(TerminalKey.arrowUp), semantics: 'Up'),
            key('↓', () => onKey(TerminalKey.arrowDown), semantics: 'Down'),
            key('→', () => onKey(TerminalKey.arrowRight), semantics: 'Right'),
            for (final symbol in ['|', '~', '/', '-']) key(symbol, () => onText(symbol)),
          ],
        ),
      ),
    );
  }
}
