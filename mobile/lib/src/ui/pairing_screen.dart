// The first screen: joining the computer's synchronisation, from its QR
// code or from the code pasted.

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:mobile_scanner/mobile_scanner.dart';

import '../../l10n/app_localizations.dart';
import '../app_controller.dart';
import '../bridge.dart';
import 'format.dart';

class PairingScreen extends StatefulWidget {
  const PairingScreen({
    super.key,
    this.initialCode,
    this.scanner,
    this.watchLinks = false,
  });

  /// A code that came from a link: shown for confirmation at once.
  final String? initialCode;

  /// Takes the codes of the links opened while it shows (see
  /// [AppController.pendingCode]): the first screen does, not the one
  /// opened over the home screen, which has its code already.
  final bool watchLinks;

  /// Opens the camera and gives back what it read; replaced in tests.
  final Future<String?> Function(BuildContext context)? scanner;

  @override
  State<PairingScreen> createState() => _PairingScreenState();
}

class _PairingScreenState extends State<PairingScreen> {
  final _field = TextEditingController();
  bool _pasting = false;
  bool _working = false;
  String? _error;
  AppController? _controller;

  @override
  void initState() {
    super.initState();
    final code = widget.initialCode;
    if (code != null) {
      WidgetsBinding.instance.addPostFrameCallback((_) => _confirm(code));
    }
  }

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    if (!widget.watchLinks) return;
    final controller = AppScope.of(context);
    if (identical(controller, _controller)) return;
    _controller?.pendingCode.removeListener(_onLink);
    _controller = controller..pendingCode.addListener(_onLink);
    if (controller.pendingCode.value != null) {
      WidgetsBinding.instance.addPostFrameCallback((_) => _onLink());
    }
  }

  @override
  void dispose() {
    _controller?.pendingCode.removeListener(_onLink);
    _field.dispose();
    super.dispose();
  }

  void _onLink() {
    final code = _controller?.pendingCode.value;
    if (code == null || !mounted || _working) return;
    _controller!.pendingCode.value = null;
    _confirm(code);
  }

  Future<void> _scan() async {
    final scan = widget.scanner ?? _openScanner;
    final code = await scan(context);
    if (code != null && mounted) await _confirm(code);
  }

  static Future<String?> _openScanner(BuildContext context) =>
      Navigator.of(context).push<String>(
        MaterialPageRoute(builder: (_) => const ScanScreen()),
      );

  /// Shows what the code says, and pairs once confirmed.
  Future<void> _confirm(String code) async {
    final controller = AppScope.of(context);
    final text = AppLocalizations.of(context);
    final PairingInfo info;
    try {
      info = controller.readPairing(code);
    } catch (error) {
      setState(() {
        _pasting = true;
        _field.text = code;
        _error = text.pairInvalid(describeError(error));
      });
      return;
    }
    setState(() => _error = null);
    final yes = await showDialog<bool>(
      context: context,
      builder: (context) => _ConfirmDialog(info: info),
    );
    if (yes != true || !mounted) return;
    setState(() => _working = true);
    final navigator = Navigator.of(context);
    final messenger = ScaffoldMessenger.of(context);
    final failure = await controller.pair(code, text);
    if (failure != null) {
      messenger.showSnackBar(
        SnackBar(content: Text(text.pairSyncFailed(failure))),
      );
    }
    // Shown first, the screen made way for the home screen; opened over it
    // (a link while paired), it goes back to it.
    if (!mounted) return;
    setState(() => _working = false);
    if (navigator.canPop()) navigator.pop();
  }

  @override
  Widget build(BuildContext context) {
    final text = AppLocalizations.of(context);
    final theme = Theme.of(context);
    return Scaffold(
      appBar: AppBar(title: Text(text.pairTitle)),
      body: _working
          ? Center(
              child: Column(
                mainAxisSize: MainAxisSize.min,
                children: [
                  const CircularProgressIndicator(),
                  const SizedBox(height: 16),
                  Text(text.pairWorking),
                ],
              ),
            )
          : ListView(
              padding: const EdgeInsets.all(24),
              children: [
                Icon(
                  Icons.phonelink_lock,
                  size: 56,
                  color: theme.colorScheme.primary,
                ),
                const SizedBox(height: 16),
                Text(text.pairIntro, style: theme.textTheme.bodyLarge),
                const SizedBox(height: 24),
                FilledButton.icon(
                  onPressed: _scan,
                  icon: const Icon(Icons.qr_code_scanner),
                  label: Text(text.pairScan),
                ),
                const SizedBox(height: 12),
                OutlinedButton.icon(
                  onPressed: () => setState(() => _pasting = !_pasting),
                  icon: const Icon(Icons.content_paste),
                  label: Text(text.pairPaste),
                ),
                if (_pasting) ...[
                  const SizedBox(height: 16),
                  TextField(
                    key: const Key('pairing-code'),
                    controller: _field,
                    minLines: 2,
                    maxLines: 5,
                    autocorrect: false,
                    enableSuggestions: false,
                    decoration: InputDecoration(
                      labelText: text.pairCodeLabel,
                      hintText: 'farfile://pair#…',
                      errorText: _error,
                      errorMaxLines: 4,
                      border: const OutlineInputBorder(),
                      suffixIcon: IconButton(
                        tooltip: text.pairPaste,
                        icon: const Icon(Icons.content_paste_go),
                        onPressed: () async {
                          final data = await Clipboard.getData('text/plain');
                          if (data?.text != null) _field.text = data!.text!;
                        },
                      ),
                    ),
                  ),
                  const SizedBox(height: 12),
                  FilledButton.tonal(
                    onPressed: () => _confirm(_field.text),
                    child: Text(text.pairRead),
                  ),
                ] else if (_error != null) ...[
                  const SizedBox(height: 16),
                  Text(_error!, style: TextStyle(color: theme.colorScheme.error)),
                ],
                const SizedBox(height: 24),
                Row(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Icon(
                      Icons.lock_outline,
                      size: 18,
                      color: theme.colorScheme.onSurfaceVariant,
                    ),
                    const SizedBox(width: 8),
                    Expanded(
                      child: Text(
                        text.pairSecretWarning,
                        style: theme.textTheme.bodySmall?.copyWith(
                          color: theme.colorScheme.onSurfaceVariant,
                        ),
                      ),
                    ),
                  ],
                ),
              ],
            ),
    );
  }
}

class _ConfirmDialog extends StatelessWidget {
  const _ConfirmDialog({required this.info});

  final PairingInfo info;

  @override
  Widget build(BuildContext context) {
    final text = AppLocalizations.of(context);
    final push = info.pushServer;
    Widget line(String label, String value) => Padding(
      padding: const EdgeInsets.only(bottom: 12),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Text(label, style: Theme.of(context).textTheme.labelMedium),
          SelectableText(value),
        ],
      ),
    );
    return AlertDialog(
      title: Text(text.pairConfirmTitle),
      content: SingleChildScrollView(
        child: Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            line(text.pairFrom, info.from.isEmpty ? '—' : info.from),
            line(text.pairStore, info.store),
            line(
              text.pairAlerts,
              push == null ? text.pairAlertsOff : text.pairAlertsOn(push),
            ),
            line(text.pairKey, info.keyId),
          ],
        ),
      ),
      actions: [
        TextButton(
          onPressed: () => Navigator.pop(context, false),
          child: Text(text.cancel),
        ),
        FilledButton(
          onPressed: () => Navigator.pop(context, true),
          child: Text(text.pairConfirm),
        ),
      ],
    );
  }
}

/// The camera, until it reads a pairing code.
class ScanScreen extends StatefulWidget {
  const ScanScreen({super.key});

  @override
  State<ScanScreen> createState() => _ScanScreenState();
}

class _ScanScreenState extends State<ScanScreen> {
  final _camera = MobileScannerController(formats: const [BarcodeFormat.qrCode]);
  bool _done = false;
  DateTime _toldAt = DateTime(0);

  @override
  void dispose() {
    _camera.dispose();
    super.dispose();
  }

  void _found(BarcodeCapture capture) {
    if (_done) return;
    for (final barcode in capture.barcodes) {
      final value = barcode.rawValue?.trim();
      if (value == null || value.isEmpty) continue;
      if (value.startsWith('farfile:')) {
        _done = true;
        Navigator.of(context).pop(value);
        return;
      }
      // Another QR code: say so, but not at every frame.
      final now = DateTime.now();
      if (now.difference(_toldAt) > const Duration(seconds: 3)) {
        _toldAt = now;
        tell(context, AppLocalizations.of(context).scanNotACode);
      }
    }
  }

  @override
  Widget build(BuildContext context) {
    final text = AppLocalizations.of(context);
    return Scaffold(
      appBar: AppBar(title: Text(text.scanTitle)),
      body: Stack(
        fit: StackFit.expand,
        children: [
          MobileScanner(
            controller: _camera,
            onDetect: _found,
            errorBuilder: (context, error) => EmptyState(
              icon: Icons.no_photography,
              title: text.scanNoCamera(error.errorDetails?.message ?? error.errorCode.name),
            ),
          ),
          Align(
            alignment: Alignment.bottomCenter,
            child: Container(
              width: double.infinity,
              color: Colors.black54,
              padding: const EdgeInsets.all(16),
              child: SafeArea(
                top: false,
                child: Text(
                  text.scanHint,
                  style: const TextStyle(color: Colors.white),
                  textAlign: TextAlign.center,
                ),
              ),
            ),
          ),
        ],
      ),
    );
  }
}
