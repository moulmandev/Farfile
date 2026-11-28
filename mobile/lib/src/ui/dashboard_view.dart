// The Servers tab: the watched servers live, one card each (processor,
// memory, fullest disk, load, uptime), read over SSH every few seconds
// while the tab shows; a tap shows a server in full. Every level is
// written in words, with its icon: never a colour alone.

import 'package:flutter/material.dart';
import 'package:intl/intl.dart';

import '../../l10n/app_localizations.dart';
import '../alert_text.dart';
import '../alerts_store.dart';
import '../app_controller.dart';
import '../bridge.dart';
import '../notifier.dart';
import 'alerts_view.dart';
import 'format.dart';

class DashboardTab extends StatefulWidget {
  const DashboardTab({super.key});

  @override
  State<DashboardTab> createState() => _DashboardTabState();
}

/// Registers a screen as showing the dashboard while it is mounted.
mixin _ShowsDashboard<T extends StatefulWidget> on State<T> {
  AppController? _shown;

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    final controller = AppScope.of(context);
    if (identical(controller, _shown)) return;
    _shown?.dashboard.hide();
    final code = controller.code;
    if (code != null) {
      controller.dashboard.show(code, () => [for (final server in controller.watched) server.id]);
      _shown = controller;
    }
  }

  @override
  void dispose() {
    _shown?.dashboard.hide();
    super.dispose();
  }
}

class _DashboardTabState extends State<DashboardTab> with _ShowsDashboard {
  @override
  Widget build(BuildContext context) {
    final controller = AppScope.of(context);
    final text = AppLocalizations.of(context);
    final servers = controller.watched;
    return ListenableBuilder(
      listenable: controller.dashboard,
      builder: (context, _) => RefreshIndicator(
        onRefresh: () async {
          if (servers.isEmpty) {
            final failure = await controller.sync();
            if (failure != null && context.mounted) tell(context, text.syncFailed(failure));
          } else {
            await controller.dashboard.refresh();
          }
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
            : ListView.builder(
                physics: const AlwaysScrollableScrollPhysics(),
                padding: const EdgeInsets.fromLTRB(12, 8, 12, 16),
                itemCount: servers.length,
                itemBuilder: (context, index) => ServerCard(server: servers[index]),
              ),
      ),
    );
  }
}

/// The level of a figure: `ok`, `warning`, `critical`; null when it has no
/// threshold.
Level? figureLevel(String level) => switch (level) {
  'critical' => Level.critical,
  'warning' => Level.warning,
  'ok' => Level.ok,
  _ => null,
};

/// The words of a figure's level: the alerts' words, but plain "OK" for
/// a figure within its thresholds.
String figureWord(Level level, AppLocalizations text) =>
    level == Level.ok ? text.stateOk : levelWord(level, text);

/// The worst level of a reading's figures.
Level? worstOf(ServerReading reading) {
  final levels = [
    for (final figure in [reading.cpu, reading.memory, reading.swap, reading.load])
      if (figure != null) figureLevel(figure.level),
    for (final disk in reading.disks) figureLevel(disk.level),
  ].whereType<Level>();
  if (levels.isEmpty) return null;
  return levels.reduce((a, b) => a.severity >= b.severity ? a : b);
}

/// The fullest disk, the one to watch.
DiskFigure? fullestDisk(ServerReading reading) {
  if (reading.disks.isEmpty) return null;
  return reading.disks.reduce((a, b) => b.percent > a.percent + 0.5 ? b : a);
}

/// `12,3 Go`.
String bytesText(num bytes, AppLocalizations text) {
  const step = 1024.0;
  var value = bytes.toDouble();
  final units = [text.unitB, text.unitKB, text.unitMB, text.unitGB, text.unitTB];
  var unit = 0;
  while (value >= step && unit < units.length - 1) {
    value /= step;
    unit++;
  }
  // At most one decimal, and none when it is a zero: `4 Go`, `4,5 Go`.
  final format = NumberFormat.decimalPattern(text.localeName)
    ..maximumFractionDigits = unit == 0 || value >= 100 ? 0 : 1;
  return units[unit](format.format(value));
}

String _bytes(BigInt? bytes, AppLocalizations text) => bytesText(bytes?.toDouble() ?? 0, text);

/// `3 j 4 h`, `5 h 12 min`, `12 min`.
String uptimeText(double seconds, AppLocalizations text) {
  final minutes = (seconds / 60).floor();
  final days = minutes ~/ 1440;
  final hours = minutes ~/ 60 % 24;
  if (days > 0) return text.uptimeDays('$days', '$hours');
  if (hours > 0) return text.uptimeHours('$hours', (minutes % 60).toString().padLeft(2, '0'));
  return text.uptimeMinutes('$minutes');
}

/// Why a server could not be read, in a few words.
String failureText(ServerReading reading, AppLocalizations text) {
  if (reading.state == 'unsupported') return text.readUnsupported(reading.system);
  return switch (reading.errorKind) {
    'unreachable' => text.readUnreachable,
    'login' => text.readLogin,
    'host_key' => text.readHostKey,
    'jump' => text.readJump,
    'agent' => text.readAgent,
    'no_credentials' => text.readNoCredentials,
    'not_ssh' => text.readNotSsh,
    'missing' => text.readMissing,
    _ => text.readOther(reading.error),
  };
}

/// Shows both keys, and trusts the new one when the user says so.
Future<void> askToTrust(BuildContext context, String id, ServerReading reading) async {
  final text = AppLocalizations.of(context);
  final controller = AppScope.of(context);
  final theme = Theme.of(context);
  final mono = theme.textTheme.bodySmall?.copyWith(fontFamily: 'monospace');
  final trust = await showDialog<bool>(
    context: context,
    builder: (context) => AlertDialog(
      icon: Icon(Icons.gpp_maybe_outlined, color: theme.colorScheme.error),
      title: Text(text.hostKeyTitle),
      content: SingleChildScrollView(
        child: Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Text(text.hostKeyBody),
            const SizedBox(height: 12),
            Text(text.hostKeyKnown, style: theme.textTheme.labelMedium),
            SelectableText(reading.expectedKey, style: mono),
            const SizedBox(height: 8),
            Text(text.hostKeySeen, style: theme.textTheme.labelMedium),
            SelectableText(reading.seenKey, style: mono),
          ],
        ),
      ),
      actions: [
        TextButton(onPressed: () => Navigator.pop(context, false), child: Text(text.cancel)),
        FilledButton(onPressed: () => Navigator.pop(context, true), child: Text(text.hostKeyTrust)),
      ],
    ),
  );
  if (trust == true) await controller.dashboard.trust(id, reading.seenKey);
}

/// A level in words with its icon.
class LevelBadge extends StatelessWidget {
  const LevelBadge({super.key, required this.level});

  /// None: the figure has no threshold.
  final Level? level;

  @override
  Widget build(BuildContext context) {
    final text = AppLocalizations.of(context);
    final theme = Theme.of(context);
    final level = this.level;
    if (level == null) {
      return Text(
        text.figureNotWatched,
        style: theme.textTheme.bodySmall?.copyWith(color: theme.colorScheme.onSurfaceVariant),
        overflow: TextOverflow.ellipsis,
      );
    }
    final look = LevelLook.of(level, theme.colorScheme);
    final word = figureWord(level, text);
    return Row(
      mainAxisSize: MainAxisSize.min,
      children: [
        Icon(look.icon, size: 16, color: look.color),
        const SizedBox(width: 4),
        Flexible(
          child: Text(
            word,
            style: theme.textTheme.labelMedium?.copyWith(color: look.color, fontWeight: FontWeight.w600),
            overflow: TextOverflow.ellipsis,
          ),
        ),
      ],
    );
  }
}

/// One figure: its name, its value, its level.
class FigureRow extends StatelessWidget {
  const FigureRow({super.key, required this.label, required this.value, this.level, this.hasLevel = true});

  final String label;
  final String value;
  final Level? level;

  /// False for what has no threshold at all (the uptime).
  final bool hasLevel;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    return Padding(
      padding: const EdgeInsets.symmetric(vertical: 3),
      child: Row(
        children: [
          Expanded(
            flex: 4,
            child: Text(
              label,
              style: theme.textTheme.bodyMedium?.copyWith(color: theme.colorScheme.onSurfaceVariant),
              overflow: TextOverflow.ellipsis,
            ),
          ),
          Expanded(
            flex: 5,
            child: Text(value, style: theme.textTheme.bodyMedium, overflow: TextOverflow.ellipsis),
          ),
          // Always as wide, so that the values line up from row to row.
          SizedBox(
            width: 88,
            child: Align(
              alignment: Alignment.centerRight,
              child: hasLevel ? LevelBadge(level: level) : null,
            ),
          ),
        ],
      ),
    );
  }
}

/// The rows a card shows: processor, memory, fullest disk (unless the
/// disks are listed apart), load, uptime. In full, the memory says how
/// much of how much; a card, narrower, only the share.
List<Widget> summaryRows(
  ServerReading reading,
  AppLocalizations text, {
  bool withDisk = true,
  bool full = false,
}) {
  final cpu = reading.cpu;
  final memory = reading.memory;
  final disk = withDisk ? fullestDisk(reading) : null;
  final load = reading.load;
  final uptime = reading.uptimeSeconds;
  return [
    if (cpu != null)
      FigureRow(
        label: text.figureCpu,
        value: text.valuePercent(decimal(cpu.value, text, digits: 0)),
        level: figureLevel(cpu.level),
      ),
    if (memory != null)
      FigureRow(
        label: text.figureMemory,
        value: full
            ? '${text.valuePercent(decimal(memory.value, text, digits: 0))} · '
                  '${text.valueOf(_bytes(reading.memoryUsed, text), _bytes(reading.memoryTotal, text))}'
            : text.valuePercent(decimal(memory.value, text, digits: 0)),
        level: figureLevel(memory.level),
      ),
    if (disk != null)
      FigureRow(
        label: text.figureDisk(disk.mount),
        value: text.valuePercent(decimal(disk.percent, text, digits: 0)),
        level: figureLevel(disk.level),
      ),
    if (load != null)
      FigureRow(
        label: text.figureLoad,
        value: text.valueLoadPerCore(decimal(load.value, text, digits: 2)),
        level: figureLevel(load.level),
      ),
    if (uptime != null)
      FigureRow(label: text.figureUptime, value: uptimeText(uptime, text), hasLevel: false),
  ];
}

class ServerCard extends StatelessWidget {
  const ServerCard({super.key, required this.server});

  final Connection server;

  @override
  Widget build(BuildContext context) {
    final controller = AppScope.of(context);
    final text = AppLocalizations.of(context);
    final theme = Theme.of(context);
    final reading = controller.dashboard.readings[server.id];
    final failed = reading != null && reading.state != 'ok';
    final worst = reading == null || failed ? null : worstOf(reading);

    final Widget status;
    if (reading == null) {
      status = Row(
        mainAxisSize: MainAxisSize.min,
        children: [
          const SizedBox.square(dimension: 14, child: CircularProgressIndicator(strokeWidth: 2)),
          const SizedBox(width: 8),
          Text(text.readingConnecting, style: theme.textTheme.labelMedium),
        ],
      );
    } else if (failed) {
      final look = LevelLook(Icons.error_outline, theme.colorScheme.error);
      status = Icon(look.icon, color: look.color, semanticLabel: failureText(reading, text));
    } else {
      status = LevelBadge(level: worst);
    }

    return Card(
      key: Key('server-${server.id}'),
      margin: const EdgeInsets.symmetric(vertical: 6),
      clipBehavior: Clip.antiAlias,
      child: InkWell(
        onTap: () => Navigator.of(context).push(
          MaterialPageRoute(builder: (_) => ServerDetailScreen(server: server)),
        ),
        child: Padding(
          padding: const EdgeInsets.fromLTRB(16, 12, 16, 12),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Row(
                children: [
                  Expanded(
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        Text(server.title, style: theme.textTheme.titleMedium, overflow: TextOverflow.ellipsis),
                        if (server.host.isNotEmpty)
                          Text(
                            server.host,
                            style: theme.textTheme.bodySmall?.copyWith(color: theme.colorScheme.onSurfaceVariant),
                            overflow: TextOverflow.ellipsis,
                          ),
                      ],
                    ),
                  ),
                  status,
                ],
              ),
              if (reading != null && failed) ...[
                const SizedBox(height: 8),
                Text(failureText(reading, text), style: TextStyle(color: theme.colorScheme.error)),
                if (reading.errorKind == 'host_key')
                  Align(
                    alignment: Alignment.centerLeft,
                    child: TextButton.icon(
                      icon: const Icon(Icons.key),
                      label: Text(text.readHostKeyAction),
                      onPressed: () => askToTrust(context, server.id, reading),
                    ),
                  ),
              ],
              if (reading != null && !failed) ...[
                const SizedBox(height: 8),
                ...summaryRows(reading, text),
              ],
            ],
          ),
        ),
      ),
    );
  }
}

/// A server in full: its figures, every disk, the network, and its last
/// alerts.
class ServerDetailScreen extends StatefulWidget {
  const ServerDetailScreen({super.key, required this.server});

  final Connection server;

  @override
  State<ServerDetailScreen> createState() => _ServerDetailScreenState();
}

class _ServerDetailScreenState extends State<ServerDetailScreen> with _ShowsDashboard {
  @override
  Widget build(BuildContext context) {
    final controller = AppScope.of(context);
    final text = AppLocalizations.of(context);
    final theme = Theme.of(context);
    final server = widget.server;
    return Scaffold(
      appBar: AppBar(title: Text(server.title)),
      body: ListenableBuilder(
        listenable: controller.dashboard,
        builder: (context, _) {
          final reading = controller.dashboard.readings[server.id];
          final alerts = controller.alertsOf(server.id);
          Widget heading(String title) => Padding(
            padding: const EdgeInsets.fromLTRB(16, 16, 16, 4),
            child: Text(title, style: theme.textTheme.titleSmall?.copyWith(color: theme.colorScheme.primary)),
          );
          final rows = <Widget>[];
          if (reading == null) {
            rows.add(
              Padding(
                padding: const EdgeInsets.all(16),
                child: Text(text.detailNoReading),
              ),
            );
          } else if (reading.state != 'ok') {
            rows.addAll([
              Padding(
                padding: const EdgeInsets.all(16),
                child: Text(failureText(reading, text), style: TextStyle(color: theme.colorScheme.error)),
              ),
              if (reading.errorKind == 'host_key')
                Padding(
                  padding: const EdgeInsets.symmetric(horizontal: 8),
                  child: Align(
                    alignment: Alignment.centerLeft,
                    child: TextButton.icon(
                      icon: const Icon(Icons.key),
                      label: Text(text.readHostKeyAction),
                      onPressed: () => askToTrust(context, server.id, reading),
                    ),
                  ),
                ),
            ]);
          } else {
            final swap = reading.swap;
            final load = reading.load;
            rows.addAll([
              Padding(
                padding: const EdgeInsets.symmetric(horizontal: 16),
                child: Column(
                  children: [
                    if (reading.host.isNotEmpty)
                      FigureRow(label: text.figureHost, value: reading.host, hasLevel: false),
                    if (reading.system.isNotEmpty)
                      FigureRow(label: text.figureSystem, value: reading.system, hasLevel: false),
                    if (reading.cores != null)
                      FigureRow(label: text.figureCores, value: '${reading.cores}', hasLevel: false),
                    ...summaryRows(reading, text, withDisk: false, full: true),
                    if (swap != null)
                      FigureRow(
                        label: text.figureSwap,
                        value:
                            '${text.valuePercent(decimal(swap.value, text, digits: 0))} · '
                            '${text.valueOf(_bytes(reading.swapUsed, text), _bytes(reading.swapTotal, text))}',
                        level: figureLevel(swap.level),
                      ),
                    if (load != null && reading.loadAverage.length == 3)
                      FigureRow(
                        label: text.figureLoadAverages,
                        value: text.valueLoadAverages(
                          decimal(reading.loadAverage[0], text, digits: 2),
                          decimal(reading.loadAverage[1], text, digits: 2),
                          decimal(reading.loadAverage[2], text, digits: 2),
                        ),
                        hasLevel: false,
                      ),
                    if (reading.receivedPerSecond != null && reading.sentPerSecond != null)
                      FigureRow(
                        label: text.figureNetwork,
                        value: text.valueRates(
                          bytesText(reading.receivedPerSecond!, text),
                          bytesText(reading.sentPerSecond!, text),
                        ),
                        hasLevel: false,
                      ),
                  ],
                ),
              ),
              if (reading.disks.isNotEmpty) heading(text.detailDisks),
              for (final disk in reading.disks)
                Padding(
                  key: Key('disk-${disk.mount}'),
                  padding: const EdgeInsets.fromLTRB(16, 4, 16, 8),
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: [
                      FigureRow(
                        label: text.figureDisk(disk.mount),
                        value:
                            '${text.valuePercent(decimal(disk.percent, text, digits: 0))} · '
                            '${text.valueOf(bytesText(disk.used.toDouble(), text), bytesText((disk.used + disk.available).toDouble(), text))}',
                        level: figureLevel(disk.level),
                      ),
                      LinearProgressIndicator(
                        value: (disk.percent / 100).clamp(0.0, 1.0),
                        color: figureLevel(disk.level) == null
                            ? null
                            : LevelLook.of(figureLevel(disk.level)!, theme.colorScheme).color,
                      ),
                    ],
                  ),
                ),
            ]);
          }
          return ListView(
            children: [
              ...rows,
              heading(text.detailLastAlerts),
              if (alerts.isEmpty)
                Padding(padding: const EdgeInsets.all(16), child: Text(text.serverNoAlerts))
              else
                for (final alert in alerts.take(20)) AlertTile(alert: alert),
            ],
          );
        },
      ),
    );
  }
}
