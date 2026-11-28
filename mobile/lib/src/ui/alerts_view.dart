// The alerts received, newest first.

import 'package:flutter/material.dart';

import '../../l10n/app_localizations.dart';
import '../alert_text.dart';
import '../alerts_store.dart';
import '../app_controller.dart';
import '../notifier.dart';
import 'format.dart';

/// The tab of every alert, pulled down to ask ntfy for what was missed.
class AlertsTab extends StatelessWidget {
  const AlertsTab({super.key});

  @override
  Widget build(BuildContext context) {
    final controller = AppScope.of(context);
    final text = AppLocalizations.of(context);
    return RefreshIndicator(
      onRefresh: () async {
        final failure = await controller.refreshAlerts();
        if (failure != null && context.mounted) {
          tell(context, text.refreshFailed(failure));
        }
      },
      child: AlertsList(
        alerts: controller.alerts,
        empty: controller.push == null
            ? EmptyState(icon: Icons.notifications_off, title: text.alertsOff)
            : EmptyState(
                icon: Icons.notifications_none,
                title: text.alertsEmpty,
                hint: text.alertsEmptyHint,
              ),
      ),
    );
  }
}

/// A list of alerts; `empty` when there are none. Always scrollable, so
/// that pulling it down works even empty.
class AlertsList extends StatelessWidget {
  const AlertsList({super.key, required this.alerts, required this.empty, this.now});

  final List<StoredAlert> alerts;
  final Widget empty;

  /// The clock of the relative times; for tests.
  final DateTime? now;

  @override
  Widget build(BuildContext context) {
    if (alerts.isEmpty) {
      return LayoutBuilder(
        builder: (context, constraints) => SingleChildScrollView(
          physics: const AlwaysScrollableScrollPhysics(),
          child: SizedBox(height: constraints.maxHeight, child: empty),
        ),
      );
    }
    return ListView.separated(
      physics: const AlwaysScrollableScrollPhysics(),
      itemCount: alerts.length,
      separatorBuilder: (_, _) => const Divider(height: 1),
      itemBuilder: (context, index) => AlertTile(alert: alerts[index], now: now),
    );
  }
}

class AlertTile extends StatelessWidget {
  const AlertTile({super.key, required this.alert, this.now});

  final StoredAlert alert;
  final DateTime? now;

  @override
  Widget build(BuildContext context) {
    final text = AppLocalizations.of(context);
    final theme = Theme.of(context);
    final level = alert.levelKind;
    final look = LevelLook.of(level, theme.colorScheme);
    final word = levelWord(level, text);
    final heading = alertTitle(alert);
    final body = alertBody(alert, text);
    final from = alert.from == 'server'
        ? text.alertFromServer
        : alert.from.isEmpty
        ? null
        : text.alertFrom(alert.from);
    return ListTile(
      leading: Icon(look.icon, color: look.color, semanticLabel: word),
      title: Text(heading),
      subtitle: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          const SizedBox(height: 2),
          Text.rich(
            TextSpan(
              children: [
                TextSpan(
                  text: word,
                  style: TextStyle(color: look.color, fontWeight: FontWeight.w600),
                ),
                TextSpan(text: ' · ${ago(alert.time, text, now: now)}'),
                if (alert.title.isNotEmpty && alert.server.isNotEmpty)
                  TextSpan(text: ' · ${alert.server}'),
              ],
            ),
          ),
          if (body.isNotEmpty) Text(body),
          if (from != null)
            Text(
              from,
              style: theme.textTheme.bodySmall?.copyWith(
                color: theme.colorScheme.onSurfaceVariant,
              ),
            ),
        ],
      ),
      isThreeLine: true,
    );
  }
}

/// The alerts of one server.
class ServerAlertsScreen extends StatelessWidget {
  const ServerAlertsScreen({super.key, required this.serverId, required this.title});

  final String serverId;
  final String title;

  @override
  Widget build(BuildContext context) {
    final controller = AppScope.of(context);
    final text = AppLocalizations.of(context);
    return Scaffold(
      appBar: AppBar(title: Text(text.serverAlertsTitle(title))),
      body: AlertsList(
        alerts: controller.alertsOf(serverId),
        empty: EmptyState(icon: Icons.notifications_none, title: text.serverNoAlerts),
      ),
    );
  }
}
