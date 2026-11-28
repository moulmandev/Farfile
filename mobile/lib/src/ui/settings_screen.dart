// The pairing, the synchronisation, the devices, and how alerts come.

import 'package:flutter/foundation.dart';
import 'package:flutter/material.dart';

import '../../l10n/app_localizations.dart';
import '../app_controller.dart';
import 'format.dart';

class SettingsScreen extends StatelessWidget {
  const SettingsScreen({super.key});

  @override
  Widget build(BuildContext context) {
    final controller = AppScope.of(context);
    final text = AppLocalizations.of(context);
    final theme = Theme.of(context);
    final info = controller.pairing;
    final prefs = controller.prefs;
    final push = controller.push;
    final ios = defaultTargetPlatform == TargetPlatform.iOS;

    Widget header(String title) => Padding(
      padding: const EdgeInsets.fromLTRB(16, 24, 16, 8),
      child: Text(
        title,
        style: theme.textTheme.titleSmall?.copyWith(color: theme.colorScheme.primary),
      ),
    );

    final String syncLine;
    if (prefs.lastSyncAt == 0) {
      syncLine = text.syncNever;
    } else {
      final when = text.syncLast(
        ago(DateTime.fromMillisecondsSinceEpoch(prefs.lastSyncAt), text),
      );
      final error = prefs.lastSyncError;
      syncLine = error == null
          ? '$when · ${text.syncChanged(prefs.lastSyncChanged)}'
          : '$when · ${text.syncFailed(error)}';
    }

    return Scaffold(
      appBar: AppBar(title: Text(text.settings)),
      body: ListView(
        children: [
          header(text.settingsPairing),
          if (info != null) ...[
            ListTile(
              leading: const Icon(Icons.computer),
              title: Text(text.pairFrom),
              subtitle: Text(info.from.isEmpty ? '—' : info.from),
            ),
            ListTile(
              leading: const Icon(Icons.inventory_2_outlined),
              title: Text(text.pairStore),
              subtitle: Text(info.store),
            ),
            ListTile(
              leading: const Icon(Icons.key),
              title: Text(text.pairKey),
              subtitle: Text(info.keyId),
            ),
          ],

          header(text.settingsSync),
          ListTile(
            leading: Icon(
              prefs.lastSyncError == null ? Icons.sync : Icons.sync_problem,
              color: prefs.lastSyncError == null ? null : theme.colorScheme.error,
            ),
            title: Text(controller.syncing ? text.syncing : syncLine),
          ),
          Padding(
            padding: const EdgeInsets.symmetric(horizontal: 16),
            child: FilledButton.tonalIcon(
              onPressed: controller.syncing
                  ? null
                  : () async {
                      final failure = await controller.sync();
                      if (failure != null && context.mounted) {
                        tell(context, text.syncFailed(failure));
                      }
                    },
              icon: controller.syncing
                  ? const SizedBox.square(
                      dimension: 18,
                      child: CircularProgressIndicator(strokeWidth: 2),
                    )
                  : const Icon(Icons.sync),
              label: Text(text.syncNow),
            ),
          ),

          if (controller.devices.isNotEmpty) ...[
            header(text.settingsDevices),
            for (final device in controller.devices)
              ListTile(
                leading: Icon(switch (device.platform) {
                  'android' || 'ios' => Icons.smartphone,
                  _ => Icons.computer,
                }),
                title: Text(device.thisDevice ? '${device.name} (${text.thisDevice})' : device.name),
                subtitle: device.seen == 0
                    ? null
                    : Text(
                        text.deviceSeen(
                          ago(DateTime.fromMillisecondsSinceEpoch(device.seen), text),
                        ),
                      ),
              ),
          ],

          header(text.settingsAlerts),
          if (push == null)
            ListTile(
              leading: const Icon(Icons.notifications_off),
              title: Text(text.alertsOff),
            )
          else ...[
            SwitchListTile(
              secondary: const Icon(Icons.notifications_active_outlined),
              title: Text(text.backgroundAlerts),
              subtitle: Text(ios ? text.backgroundAlertsIos : text.backgroundAlertsAndroid),
              value: prefs.backgroundAlerts,
              onChanged: (on) => controller.setBackgroundAlerts(on, text),
            ),
            ListTile(
              leading: const Icon(Icons.dns_outlined),
              title: Text(text.alertsServer),
              subtitle: Text(push.server),
            ),
            Padding(
              padding: const EdgeInsets.symmetric(horizontal: 16),
              child: OutlinedButton.icon(
                onPressed: () async {
                  final failure = await controller.sendTest(text);
                  if (context.mounted) {
                    tell(context, failure == null ? text.testSent : text.testFailed(failure));
                  }
                },
                icon: const Icon(Icons.send),
                label: Text(text.sendTest),
              ),
            ),
          ],

          const SizedBox(height: 32),
          Padding(
            padding: const EdgeInsets.symmetric(horizontal: 16),
            child: TextButton.icon(
              style: TextButton.styleFrom(foregroundColor: theme.colorScheme.error),
              onPressed: () => _unpair(context),
              icon: const Icon(Icons.link_off),
              label: Text(text.unpair),
            ),
          ),
          const SizedBox(height: 32),
        ],
      ),
    );
  }

  Future<void> _unpair(BuildContext context) async {
    final text = AppLocalizations.of(context);
    final controller = AppScope.of(context);
    final yes = await showDialog<bool>(
      context: context,
      builder: (context) => AlertDialog(
        title: Text(text.unpairConfirmTitle),
        content: Text(text.unpairConfirmBody),
        actions: [
          TextButton(
            onPressed: () => Navigator.pop(context, false),
            child: Text(text.cancel),
          ),
          FilledButton(
            style: FilledButton.styleFrom(
              backgroundColor: Theme.of(context).colorScheme.error,
              foregroundColor: Theme.of(context).colorScheme.onError,
            ),
            onPressed: () => Navigator.pop(context, true),
            child: Text(text.unpairConfirm),
          ),
        ],
      ),
    );
    if (yes != true || !context.mounted) return;
    final navigator = Navigator.of(context);
    await controller.unpair();
    navigator.popUntil((route) => route.isFirst);
  }
}
