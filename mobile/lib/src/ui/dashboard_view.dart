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
import '../dashboard.dart';
import '../notifier.dart';
import 'alerts_view.dart';
import 'charts.dart';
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
                const SizedBox(height: 14),
                FigureRings(reading: reading),
                const SizedBox(height: 12),
                LoadAndUptime(reading: reading),
                ..._trend(context, controller.dashboard.histories[server.id], text),
              ],
            ],
          ),
        ),
      ),
    );
  }
}

/// The processor's last half hour, under a card.
List<Widget> _trend(BuildContext context, ServerHistory? history, AppLocalizations text) {
  if (history == null) return const [];
  final points = [for (final point in history.points) (point.at, point.cpu)];
  if (points.where((point) => point.$2 != null).length < 2) return const [];
  final theme = Theme.of(context);
  return [
    const SizedBox(height: 12),
    Text(
      text.chartCardTrend(text.figureCpu),
      style: theme.textTheme.labelSmall?.copyWith(color: theme.colorScheme.onSurfaceVariant),
    ),
    const SizedBox(height: 4),
    Sparkline(points: points, color: seriesColor(0, theme.brightness)),
  ];
}

/// Processor, memory and the fullest disk, as rings.
class FigureRings extends StatelessWidget {
  const FigureRings({super.key, required this.reading});

  final ServerReading reading;

  @override
  Widget build(BuildContext context) {
    final text = AppLocalizations.of(context);
    final cpu = reading.cpu;
    final memory = reading.memory;
    final disk = fullestDisk(reading);
    String percent(double value) => text.valuePercent(decimal(value, text, digits: 0));
    return Row(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Expanded(
          child: RingGauge(
            label: text.figureCpu,
            percent: cpu?.value,
            valueText: cpu == null ? '–' : percent(cpu.value),
            level: cpu == null ? null : figureLevel(cpu.level),
          ),
        ),
        Expanded(
          child: RingGauge(
            label: text.figureMemory,
            percent: memory?.value,
            valueText: memory == null ? '–' : percent(memory.value),
            level: memory == null ? null : figureLevel(memory.level),
          ),
        ),
        Expanded(
          child: RingGauge(
            label: text.figureDisk(disk?.mount ?? ''),
            percent: disk?.percent,
            valueText: disk == null ? '–' : percent(disk.percent),
            level: disk == null ? null : figureLevel(disk.level),
          ),
        ),
      ],
    );
  }
}

/// The load per core, with its level when in alert, and the uptime.
class LoadAndUptime extends StatelessWidget {
  const LoadAndUptime({super.key, required this.reading});

  final ServerReading reading;

  @override
  Widget build(BuildContext context) {
    final text = AppLocalizations.of(context);
    final theme = Theme.of(context);
    final load = reading.load;
    final uptime = reading.uptimeSeconds;
    final muted = theme.textTheme.bodySmall?.copyWith(color: theme.colorScheme.onSurfaceVariant);
    final level = load == null ? null : figureLevel(load.level);
    return Row(
      children: [
        if (load != null) ...[
          Text('${text.figureLoad} ', style: muted),
          Text(text.valueLoadPerCore(decimal(load.value, text, digits: 2)), style: theme.textTheme.bodySmall),
          if (level == Level.warning || level == Level.critical) ...[
            const SizedBox(width: 6),
            LevelBadge(level: level),
          ],
        ],
        const Spacer(),
        if (uptime != null) Text('${text.figureUptime} ${uptimeText(uptime, text)}', style: muted),
      ],
    );
  }
}

/// The ranges a server's charts offer, in seconds.
const chartRanges = [1800, 6 * 3600, 24 * 3600, 7 * 24 * 3600];

String rangeName(int seconds, AppLocalizations text) => switch (seconds) {
  1800 => text.rangeMinutes30,
  21600 => text.rangeHours6,
  86400 => text.rangeHours24,
  _ => text.rangeDays7,
};

/// A server in full: its figures, every disk, the network, and its last
/// alerts.
class ServerDetailScreen extends StatefulWidget {
  const ServerDetailScreen({super.key, required this.server});

  final Connection server;

  @override
  State<ServerDetailScreen> createState() => _ServerDetailScreenState();
}

class _ServerDetailScreenState extends State<ServerDetailScreen> with _ShowsDashboard {
  int _range = chartRanges.first;
  DashboardController? _dashboard;

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    final dashboard = AppScope.of(context).dashboard;
    if (!identical(dashboard, _dashboard)) {
      _dashboard = dashboard;
      dashboard.setRange(widget.server.id, _range);
    }
  }

  @override
  void dispose() {
    // The card goes back to its half hour.
    _dashboard?.setRange(widget.server.id, null);
    super.dispose();
  }

  void _choose(int range) {
    setState(() => _range = range);
    _dashboard?.setRange(widget.server.id, range);
  }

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
            final history = controller.dashboard.histories[server.id];
            rows.addAll([
              Padding(
                padding: const EdgeInsets.fromLTRB(8, 12, 8, 4),
                child: FigureRings(reading: reading),
              ),
              heading(text.detailCharts),
              Padding(
                padding: const EdgeInsets.symmetric(horizontal: 16, vertical: 4),
                child: SegmentedButton<int>(
                  key: const Key('chart-range'),
                  showSelectedIcon: false,
                  segments: [
                    for (final range in chartRanges)
                      ButtonSegment(value: range, label: Text(rangeName(range, text))),
                  ],
                  selected: {_range},
                  onSelectionChanged: (chosen) => _choose(chosen.first),
                ),
              ),
              if (history != null && !history.fromCollector && _range > 1800)
                Padding(
                  padding: const EdgeInsets.fromLTRB(16, 4, 16, 0),
                  child: Text(
                    text.chartLiveOnly,
                    style: theme.textTheme.bodySmall?.copyWith(color: theme.colorScheme.onSurfaceVariant),
                  ),
                ),
              ..._charts(context, reading, history, _range, text),
              heading(text.figureSystem),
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
                    if (reading.uptimeSeconds != null)
                      FigureRow(
                        label: text.figureUptime,
                        value: uptimeText(reading.uptimeSeconds!, text),
                        hasLevel: false,
                      ),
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
                      const SizedBox(height: 4),
                      GaugeBar(
                        percent: disk.percent,
                        level: figureLevel(disk.level),
                        warning: disk.warning > 0 ? disk.warning : null,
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

/// The charts of a server's page: processor, memory, load per core,
/// network, fullest disk, each on its own axis.
List<Widget> _charts(
  BuildContext context,
  ServerReading reading,
  ServerHistory? history,
  int range,
  AppLocalizations text,
) {
  final theme = Theme.of(context);
  final points = history?.points ?? const <HistoryPoint>[];
  final step = history?.stepSeconds ?? 5;
  final blue = seriesColor(0, theme.brightness);
  String percent(double value) => text.valuePercent(decimal(value, text, digits: 0));
  double? limit(Figure? figure) => figure != null && figureLevel(figure.level) != null ? figure.warning : null;

  Widget chart({
    required String title,
    required List<ChartSeries> series,
    required ChartScale scale,
    required String Function(double) format,
    String? value,
    double? threshold,
  }) => Padding(
    padding: const EdgeInsets.fromLTRB(16, 12, 16, 4),
    child: TimeChart(
      key: Key('chart-$title'),
      title: title,
      valueText: value,
      series: series,
      scale: scale,
      rangeSeconds: range,
      stepSeconds: step,
      format: format,
      threshold: threshold,
      thresholdText: threshold == null ? null : text.chartThreshold(format(threshold)),
    ),
  );

  List<ChartPoint> of(double? Function(HistoryPoint) pick) => [for (final point in points) (point.at, pick(point))];

  final cpu = reading.cpu;
  final memory = reading.memory;
  final load = reading.load;
  final disk = fullestDisk(reading);
  final loadLimit = limit(load);
  var loadTop = 0.5;
  for (final value in [...points.map((point) => point.load).whereType<double>(), ?loadLimit]) {
    if (value > loadTop) loadTop = value;
  }
  var rateTop = 1000.0;
  for (final point in points) {
    for (final value in [point.received, point.sent]) {
      if (value != null && value > rateTop) rateTop = value;
    }
  }
  String rate(double value) => '${bytesText(value, text)}/s';

  return [
    chart(
      title: text.figureCpu,
      value: cpu == null ? null : percent(cpu.value),
      series: [ChartSeries(label: text.figureCpu, color: blue, points: of((point) => point.cpu))],
      scale: const ChartScale.linear(100),
      format: percent,
      threshold: limit(cpu),
    ),
    chart(
      title: text.figureMemory,
      value: memory == null
          ? null
          : '${percent(memory.value)} · '
                '${text.valueOf(_bytes(reading.memoryUsed, text), _bytes(reading.memoryTotal, text))}',
      series: [ChartSeries(label: text.figureMemory, color: blue, points: of((point) => point.memory))],
      scale: const ChartScale.linear(100),
      format: percent,
      threshold: limit(memory),
    ),
    chart(
      title: text.chartLoadPerCore,
      value: load == null ? null : decimal(load.value, text, digits: 2),
      series: [ChartSeries(label: text.chartLoadPerCore, color: blue, points: of((point) => point.load))],
      scale: ChartScale.linear(niceMax(loadTop * 1.1)),
      format: (value) => decimal(value, text, digits: value < 10 ? 1 : 0),
      threshold: loadLimit,
    ),
    chart(
      title: text.figureNetwork,
      value: reading.receivedPerSecond == null || reading.sentPerSecond == null
          ? null
          : text.valueRates(bytesText(reading.receivedPerSecond!, text), bytesText(reading.sentPerSecond!, text)),
      series: [
        ChartSeries(label: text.chartReceived, color: blue, points: of((point) => point.received)),
        ChartSeries(
          label: text.chartSent,
          color: seriesColor(1, theme.brightness),
          points: of((point) => point.sent),
        ),
      ],
      scale: ChartScale.logarithmic(rateTop),
      format: rate,
    ),
    chart(
      title: text.chartFullestDisk,
      value: disk == null ? null : '${disk.mount} · ${percent(disk.percent)}',
      series: [ChartSeries(label: text.chartFullestDisk, color: blue, points: of((point) => point.disk))],
      scale: const ChartScale.linear(100),
      format: percent,
      threshold: disk != null && disk.warning > 0 ? disk.warning : null,
    ),
  ];
}
