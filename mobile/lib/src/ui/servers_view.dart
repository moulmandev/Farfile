// The servers watched on the desktop's dashboard, with how each is doing
// according to the last alerts received about it.

import 'package:flutter/material.dart';

import '../../l10n/app_localizations.dart';
import '../alerts_store.dart';
import '../app_controller.dart';
import '../notifier.dart';
import 'alerts_view.dart';
import 'format.dart';

class ServersTab extends StatelessWidget {
  const ServersTab({super.key});

  @override
  Widget build(BuildContext context) {
    final controller = AppScope.of(context);
    final text = AppLocalizations.of(context);
    final theme = Theme.of(context);
    final servers = controller.watched;
    return RefreshIndicator(
      onRefresh: () async {
        final failure = await controller.sync();
        if (failure != null && context.mounted) tell(context, text.syncFailed(failure));
      },
      child: servers.isEmpty
          ? LayoutBuilder(
              builder: (context, constraints) => SingleChildScrollView(
                physics: const AlwaysScrollableScrollPhysics(),
                child: SizedBox(
                  height: constraints.maxHeight,
                  child: EmptyState(
                    icon: Icons.dns_outlined,
                    title: text.serversEmpty,
                    hint: text.serversEmptyHint,
                  ),
                ),
              ),
            )
          : ListView.separated(
              physics: const AlwaysScrollableScrollPhysics(),
              itemCount: servers.length,
              separatorBuilder: (_, _) => const Divider(height: 1),
              itemBuilder: (context, index) {
                final server = servers[index];
                final serverAlerts = controller.alertsOf(server.id);
                final state = stateOf(server.id, serverAlerts);
                final (look, word) = switch (state) {
                  ServerState.critical => (
                    LevelLook.of(Level.critical, theme.colorScheme),
                    levelWord(Level.critical, text),
                  ),
                  ServerState.warning => (
                    LevelLook.of(Level.warning, theme.colorScheme),
                    levelWord(Level.warning, text),
                  ),
                  ServerState.ok => (
                    LevelLook.of(Level.ok, theme.colorScheme),
                    text.stateOk,
                  ),
                  ServerState.unknown => (
                    LevelLook(Icons.help_outline, theme.colorScheme.outline),
                    text.stateUnknown,
                  ),
                };
                final last = serverAlerts.isEmpty ? null : serverAlerts.first;
                return ListTile(
                  leading: Icon(look.icon, color: look.color, semanticLabel: word),
                  title: Text(server.title),
                  subtitle: Text.rich(
                    TextSpan(
                      children: [
                        TextSpan(
                          text: word,
                          style: TextStyle(
                            color: look.color,
                            fontWeight: FontWeight.w600,
                          ),
                        ),
                        if (last != null)
                          TextSpan(text: ' · ${ago(last.time, text)}'),
                        if (server.host.isNotEmpty) TextSpan(text: ' · ${server.host}'),
                      ],
                    ),
                  ),
                  trailing: const Icon(Icons.chevron_right),
                  onTap: () => Navigator.of(context).push(
                    MaterialPageRoute(
                      builder: (_) =>
                          ServerAlertsScreen(serverId: server.id, title: server.title),
                    ),
                  ),
                );
              },
            ),
    );
  }
}
