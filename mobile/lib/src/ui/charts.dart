// What the dashboard draws with: rings for a share, a small curve on each
// card, time charts with their axes on a server's page, and gauges for the
// disks. As on the desktop:
// - a figure within its thresholds wears the series blue; amber and red are
//   only for a figure in alert, and always come with their icon and word;
// - lines are 2 px with a 10 % wash under a single series, the grid is a
//   hairline, the newest point a dot ringed with the surface colour;
// - one axis per chart; two series (the network) get a legend; text never
//   wears a series colour.
// The series colours are the desktop's, checked for colour blindness on
// the phone's light and dark cards.

import 'dart:math' as math;

import 'package:flutter/material.dart';
import 'package:intl/intl.dart' show DateFormat;

import '../../l10n/app_localizations.dart';
import '../alerts_store.dart';
import '../notifier.dart';
import 'format.dart';

/// The colour of the `index`-th series of a chart.
Color seriesColor(int index, Brightness brightness) {
  const dark = [Color(0xFF3987E5), Color(0xFFD95926)];
  const light = [Color(0xFF2A78D6), Color(0xFFEB6834)];
  final list = brightness == Brightness.dark ? dark : light;
  return list[index % list.length];
}

/// The colour of a figure: the series blue within its thresholds, that of
/// its level otherwise.
Color figureColor(Level? level, ThemeData theme) => switch (level) {
  Level.warning || Level.critical => LevelLook.of(level!, theme.colorScheme).color,
  _ => seriesColor(0, theme.brightness),
};

/// A share in a ring, with its value inside and its name under it; the
/// level's icon and word under that when the figure is in alert.
class RingGauge extends StatelessWidget {
  const RingGauge({
    super.key,
    required this.label,
    required this.percent,
    required this.valueText,
    this.level,
    this.size = 68,
  });

  final String label;

  /// 0 to 100; none when it is not known.
  final double? percent;
  final String valueText;
  final Level? level;
  final double size;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final text = AppLocalizations.of(context);
    final level = this.level;
    final alert = level == Level.warning || level == Level.critical;
    return Semantics(
      label: '$label $valueText${alert ? ', ${levelWord(level!, text)}' : ''}',
      excludeSemantics: true,
      child: Column(
        mainAxisSize: MainAxisSize.min,
        children: [
          SizedBox.square(
            dimension: size,
            child: CustomPaint(
              painter: _RingPainter(
                fraction: percent == null ? null : (percent! / 100).clamp(0.0, 1.0),
                color: figureColor(level, theme),
                track: theme.colorScheme.surfaceContainerHighest,
              ),
              child: Center(
                child: Text(
                  valueText,
                  style: theme.textTheme.titleSmall?.copyWith(fontWeight: FontWeight.w600),
                  maxLines: 1,
                ),
              ),
            ),
          ),
          const SizedBox(height: 6),
          Text(
            label,
            style: theme.textTheme.labelMedium?.copyWith(color: theme.colorScheme.onSurfaceVariant),
            maxLines: 1,
            overflow: TextOverflow.ellipsis,
          ),
          if (alert)
            Row(
              mainAxisSize: MainAxisSize.min,
              children: [
                Icon(LevelLook.of(level!, theme.colorScheme).icon, size: 14, color: figureColor(level, theme)),
                const SizedBox(width: 3),
                Text(
                  levelWord(level, text),
                  style: theme.textTheme.labelSmall?.copyWith(fontWeight: FontWeight.w600),
                ),
              ],
            ),
        ],
      ),
    );
  }
}

class _RingPainter extends CustomPainter {
  _RingPainter({required this.fraction, required this.color, required this.track});

  final double? fraction;
  final Color color;
  final Color track;

  @override
  void paint(Canvas canvas, Size size) {
    final stroke = size.shortestSide * 0.11;
    final rect = (Offset.zero & size).deflate(stroke / 2);
    final paint = Paint()
      ..style = PaintingStyle.stroke
      ..strokeWidth = stroke
      ..strokeCap = StrokeCap.round;
    canvas.drawArc(rect, 0, math.pi * 2, false, paint..color = track);
    final fraction = this.fraction;
    if (fraction != null && fraction > 0) {
      canvas.drawArc(rect, -math.pi / 2, math.pi * 2 * fraction, false, paint..color = color);
    }
  }

  @override
  bool shouldRepaint(_RingPainter old) =>
      old.fraction != fraction || old.color != color || old.track != track;
}

/// A bar for a share, with a tick where its warning starts.
class GaugeBar extends StatelessWidget {
  const GaugeBar({super.key, required this.percent, this.level, this.warning});

  final double percent;
  final Level? level;

  /// The warning threshold, in percent; none without one.
  final double? warning;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    return SizedBox(
      height: 12,
      child: CustomPaint(
        painter: _BarPainter(
          fraction: (percent / 100).clamp(0.0, 1.0),
          warning: warning == null ? null : (warning! / 100).clamp(0.0, 1.0),
          color: figureColor(level, theme),
          track: theme.colorScheme.surfaceContainerHighest,
          tick: theme.colorScheme.onSurfaceVariant,
        ),
        size: Size.infinite,
      ),
    );
  }
}

class _BarPainter extends CustomPainter {
  _BarPainter({
    required this.fraction,
    required this.warning,
    required this.color,
    required this.track,
    required this.tick,
  });

  final double fraction;
  final double? warning;
  final Color color;
  final Color track;
  final Color tick;

  @override
  void paint(Canvas canvas, Size size) {
    const height = 8.0;
    final top = (size.height - height) / 2;
    final whole = RRect.fromLTRBR(0, top, size.width, top + height, const Radius.circular(height / 2));
    canvas.drawRRect(whole, Paint()..color = track);
    if (fraction > 0) {
      final width = math.max(size.width * fraction, height);
      canvas.drawRRect(
        RRect.fromLTRBR(0, top, width, top + height, const Radius.circular(height / 2)),
        Paint()..color = color,
      );
    }
    final warning = this.warning;
    if (warning != null && warning < 1) {
      final x = size.width * warning;
      canvas.drawLine(Offset(x, 0), Offset(x, size.height), Paint()
        ..color = tick
        ..strokeWidth = 1);
    }
  }

  @override
  bool shouldRepaint(_BarPainter old) =>
      old.fraction != fraction || old.warning != warning || old.color != color;
}

/// A point of a series: a moment (Unix seconds) and its value, if read.
typedef ChartPoint = (int, double?);

class ChartSeries {
  const ChartSeries({required this.label, required this.color, required this.points});

  final String label;
  final Color color;
  final List<ChartPoint> points;
}

/// How values map to heights.
class ChartScale {
  const ChartScale.linear(this.max) : log = false;

  /// Bytes a second, on a logarithmic scale from 100 B/s.
  const ChartScale.logarithmic(this.max) : log = true;

  final double max;
  final bool log;

  static const _floor = 100.0;

  double fraction(double value) {
    if (log) {
      final low = math.log(_floor) / math.ln10;
      final high = math.log(math.max(max, _floor * 10)) / math.ln10;
      return ((math.log(math.max(value, _floor)) / math.ln10 - low) / (high - low)).clamp(0.0, 1.0);
    }
    return max > 0 ? (value / max).clamp(0.0, 1.0) : 0.0;
  }

  /// Where the grid lines go: the bottom, the middle and the top; on the
  /// logarithmic scale, round binary amounts (1 KB/s, 32 KB/s, 1 MB/s…),
  /// which bytes read as.
  List<double> ticks() {
    if (log) {
      final top = math.max(max, _floor * 10);
      final ticks = <double>[];
      for (var unit = 1024.0; unit <= top; unit *= 1024) {
        for (final step in [1.0, 32.0]) {
          if (unit * step <= top) ticks.add(unit * step);
        }
      }
      return ticks;
    }
    return [0, max / 2, max];
  }
}

/// A round maximum above `value`, whose half is round too: 1, 2, 4, 5 and
/// their tens.
double niceMax(double value) {
  if (value <= 0) return 1;
  final power = math.pow(10, (math.log(value) / math.ln10).floor()).toDouble();
  for (final step in [1.0, 2.0, 4.0, 5.0, 10.0]) {
    if (value <= step * power) return step * power;
  }
  return 10 * power;
}

/// A time chart: its title and newest value above, grid lines with their
/// values on the left, three moments underneath, the warning threshold as a
/// labelled line, and a crosshair that reads every series where the finger
/// is.
class TimeChart extends StatefulWidget {
  const TimeChart({
    super.key,
    required this.title,
    required this.series,
    required this.scale,
    required this.rangeSeconds,
    required this.stepSeconds,
    required this.format,
    this.valueText,
    this.threshold,
    this.thresholdText,
    this.height = 132,
    this.now,
  });

  final String title;
  final List<ChartSeries> series;
  final ChartScale scale;
  final int rangeSeconds;
  final int stepSeconds;
  final String Function(double) format;

  /// The newest value, beside the title.
  final String? valueText;
  final double? threshold;
  final String? thresholdText;
  final double height;

  /// Unix seconds; now by default (tests give their own).
  final int? now;

  @override
  State<TimeChart> createState() => _TimeChartState();
}

class _TimeChartState extends State<TimeChart> {
  /// Where the finger is, as a share of the plot's width.
  double? _touch;

  static const _axis = 36.0;
  static const _bottom = 20.0;

  /// The left edge of the plot, as the last frame drew it.
  final _left = ValueNotifier<double>(_axis);

  void _point(Offset local, double width) {
    final left = _left.value;
    setState(() => _touch = ((local.dx - left) / (width - left)).clamp(0.0, 1.0));
  }

  @override
  void dispose() {
    _left.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final text = AppLocalizations.of(context);
    final now = widget.now ?? DateTime.now().millisecondsSinceEpoch ~/ 1000;
    final empty = widget.series.every((series) => series.points.every((point) => point.$2 == null));
    final locale = text.localeName;
    final timeFormat = widget.rangeSeconds > 2 * 86400 ? DateFormat.MMMd(locale) : DateFormat.Hm(locale);
    final labels = [
      for (final share in [1.0, 0.5, 0.0])
        timeFormat.format(
          DateTime.fromMillisecondsSinceEpoch((now - widget.rangeSeconds * share).round() * 1000),
        ),
    ];

    return Semantics(
      label: '${widget.title}${widget.valueText == null ? '' : ' ${widget.valueText}'}',
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Row(
            crossAxisAlignment: CrossAxisAlignment.baseline,
            textBaseline: TextBaseline.alphabetic,
            children: [
              Expanded(child: Text(widget.title, style: theme.textTheme.titleSmall)),
              if (widget.valueText != null)
                Text(widget.valueText!, style: theme.textTheme.titleSmall?.copyWith(fontWeight: FontWeight.w600)),
            ],
          ),
          if (widget.series.length > 1)
            Padding(
              padding: const EdgeInsets.only(top: 4),
              child: Wrap(
                spacing: 16,
                children: [
                  for (final series in widget.series)
                    Row(
                      mainAxisSize: MainAxisSize.min,
                      children: [
                        Container(width: 14, height: 3, decoration: BoxDecoration(
                          color: series.color,
                          borderRadius: BorderRadius.circular(2),
                        )),
                        const SizedBox(width: 6),
                        Text(series.label, style: theme.textTheme.labelMedium),
                      ],
                    ),
                ],
              ),
            ),
          const SizedBox(height: 6),
          SizedBox(
            height: widget.height,
            child: LayoutBuilder(
              builder: (context, constraints) => GestureDetector(
                onTapDown: (details) => _point(details.localPosition, constraints.maxWidth),
                onHorizontalDragStart: (details) => _point(details.localPosition, constraints.maxWidth),
                onHorizontalDragUpdate: (details) => _point(details.localPosition, constraints.maxWidth),
                onHorizontalDragEnd: (_) => setState(() => _touch = null),
                onTapUp: (_) => Future.delayed(const Duration(seconds: 2), () {
                  if (mounted) setState(() => _touch = null);
                }),
                child: CustomPaint(
                  size: Size(constraints.maxWidth, widget.height),
                  painter: _TimePainter(
                    series: widget.series,
                    scale: widget.scale,
                    now: now,
                    range: widget.rangeSeconds,
                    gap: math.max(widget.stepSeconds * 3, 180),
                    threshold: widget.threshold,
                    thresholdText: widget.thresholdText,
                    format: widget.format,
                    timeFormat: widget.rangeSeconds > 2 * 86400
                        ? DateFormat('d MMM HH:mm', locale)
                        : DateFormat.Hm(locale),
                    labels: labels,
                    touch: _touch,
                    empty: empty ? text.chartNoData : null,
                    theme: theme,
                    axis: _axis,
                    bottom: _bottom,
                    left: _left,
                  ),
                ),
              ),
            ),
          ),
        ],
      ),
    );
  }
}

class _TimePainter extends CustomPainter {
  _TimePainter({
    required this.series,
    required this.scale,
    required this.now,
    required this.range,
    required this.gap,
    required this.threshold,
    required this.thresholdText,
    required this.format,
    required this.timeFormat,
    required this.labels,
    required this.touch,
    required this.empty,
    required this.theme,
    required this.axis,
    required this.bottom,
    required this.left,
  });

  final ValueNotifier<double> left;
  final List<ChartSeries> series;
  final ChartScale scale;
  final int now;
  final int range;
  final int gap;
  final double? threshold;
  final String? thresholdText;
  final String Function(double) format;
  final DateFormat timeFormat;
  final List<String> labels;
  final double? touch;
  final String? empty;
  final ThemeData theme;
  final double axis;
  final double bottom;

  TextStyle get _small => theme.textTheme.labelSmall!.copyWith(color: theme.colorScheme.onSurfaceVariant);

  void _text(Canvas canvas, String value, Offset at, {TextStyle? style, double align = 0}) {
    final painter = TextPainter(
      text: TextSpan(text: value, style: style ?? _small),
      textDirection: TextDirection.ltr,
      maxLines: 1,
    )..layout();
    painter.paint(canvas, at - Offset(painter.width * align, painter.height / 2));
  }

  @override
  void paint(Canvas canvas, Size size) {
    final ticks = scale.ticks();
    var axis = this.axis;
    for (final tick in ticks) {
      final painter = TextPainter(
        text: TextSpan(text: format(tick), style: _small),
        textDirection: TextDirection.ltr,
      )..layout();
      axis = math.max(axis, painter.width + 10);
    }
    final plot = Rect.fromLTRB(axis, 6, size.width, size.height - bottom);
    this.left.value = plot.left;
    final grid = Paint()
      ..color = theme.colorScheme.outlineVariant.withValues(alpha: 0.6)
      ..strokeWidth = 1;
    for (final tick in ticks) {
      final y = plot.bottom - plot.height * scale.fraction(tick);
      canvas.drawLine(Offset(plot.left, y), Offset(plot.right, y), grid);
      _text(canvas, format(tick), Offset(axis - 6, y), align: 1);
    }
    for (final (index, label) in labels.indexed) {
      final x = plot.left + plot.width * index / 2;
      final painter = TextPainter(
        text: TextSpan(text: label, style: _small),
        textDirection: TextDirection.ltr,
      )..layout();
      final left = switch (index) {
        0 => x,
        1 => x - painter.width / 2,
        _ => x - painter.width,
      };
      painter.paint(canvas, Offset(left, plot.bottom + 4));
    }

    final threshold = this.threshold;
    if (threshold != null && !scale.log && threshold < scale.max) {
      final y = plot.bottom - plot.height * scale.fraction(threshold);
      canvas.drawLine(
        Offset(plot.left, y),
        Offset(plot.right, y),
        Paint()
          ..color = LevelLook.of(Level.warning, theme.colorScheme).color
          ..strokeWidth = 1,
      );
      if (thresholdText != null) {
        _text(canvas, thresholdText!, Offset(plot.right, y - 8), align: 1);
      }
    }

    if (empty != null) {
      _text(canvas, empty!, plot.center, align: 0.5);
      return;
    }

    double x(int at) => plot.right - plot.width * ((now - at) / range).clamp(0.0, 1.0);
    double y(double value) => plot.bottom - plot.height * scale.fraction(value);
    final surface = theme.colorScheme.surfaceContainerLow;

    canvas.save();
    canvas.clipRect(plot.inflate(6));
    for (final line in series) {
      final stroke = Paint()
        ..color = line.color
        ..style = PaintingStyle.stroke
        ..strokeWidth = 2
        ..strokeJoin = StrokeJoin.round
        ..strokeCap = StrokeCap.round;
      final wash = Paint()..color = line.color.withValues(alpha: 0.10);
      var segment = <Offset>[];
      int? previous;
      void flush() {
        if (segment.length >= 2) {
          final path = Path()..addPolygon(segment, false);
          if (series.length == 1) {
            final area = Path()
              ..addPolygon([
                Offset(segment.first.dx, plot.bottom),
                ...segment,
                Offset(segment.last.dx, plot.bottom),
              ], true);
            canvas.drawPath(area, wash);
          }
          canvas.drawPath(path, stroke);
        } else if (segment.length == 1) {
          canvas.drawCircle(segment.first, 2, Paint()..color = line.color);
        }
        segment = [];
      }

      Offset? last;
      for (final (at, value) in line.points) {
        if (value == null || now - at > range) continue;
        if (previous != null && at - previous > gap) flush();
        previous = at;
        last = Offset(x(at), y(value));
        segment.add(last);
      }
      flush();
      if (last != null) {
        // The newest point, ringed with the surface.
        canvas.drawCircle(last, 6, Paint()..color = surface);
        canvas.drawCircle(last, 4, Paint()..color = line.color);
      }
    }
    canvas.restore();

    final touch = this.touch;
    if (touch == null) return;
    final at = (now - range * (1 - touch)).round();
    final found = <(ChartSeries, ChartPoint)>[];
    for (final line in series) {
      ChartPoint? best;
      for (final point in line.points) {
        if (point.$2 == null) continue;
        if (best == null || (point.$1 - at).abs() < (best.$1 - at).abs()) best = point;
      }
      if (best != null && (best.$1 - at).abs() <= gap) found.add((line, best));
    }
    if (found.isEmpty) return;
    final when = found.first.$2.$1;
    final cross = x(when);
    canvas.drawLine(
      Offset(cross, plot.top),
      Offset(cross, plot.bottom),
      Paint()
        ..color = theme.colorScheme.onSurfaceVariant
        ..strokeWidth = 1,
    );
    for (final (line, point) in found) {
      final dot = Offset(cross, y(point.$2!));
      canvas.drawCircle(dot, 6, Paint()..color = surface);
      canvas.drawCircle(dot, 4, Paint()..color = line.color);
    }

    // The values there, in a box away from the finger.
    final rows = [
      timeFormat.format(DateTime.fromMillisecondsSinceEpoch(when * 1000)),
      for (final (line, point) in found)
        found.length > 1 ? '${line.label}  ${format(point.$2!)}' : format(point.$2!),
    ];
    final painters = [
      for (final (index, row) in rows.indexed)
        TextPainter(
          text: TextSpan(
            text: row,
            style: index == 0
                ? _small
                : theme.textTheme.labelMedium!.copyWith(fontWeight: FontWeight.w600),
          ),
          textDirection: TextDirection.ltr,
        )..layout(),
    ];
    final width = painters.map((painter) => painter.width).reduce(math.max) + 16;
    final height = painters.fold<double>(0, (sum, painter) => sum + painter.height) + 12;
    final left = cross > plot.center.dx ? cross - width - 10 : cross + 10;
    final box = RRect.fromLTRBR(left, plot.top, left + width, plot.top + height, const Radius.circular(8));
    canvas.drawRRect(box, Paint()..color = theme.colorScheme.inverseSurface);
    var top = plot.top + 6;
    for (final painter in painters) {
      final style = painter.text!.style!.copyWith(color: theme.colorScheme.onInverseSurface);
      final recolored = TextPainter(
        text: TextSpan(text: (painter.text! as TextSpan).text, style: style),
        textDirection: TextDirection.ltr,
      )..layout();
      recolored.paint(canvas, Offset(left + 8, top));
      top += painter.height;
    }
  }

  @override
  bool shouldRepaint(_TimePainter old) => true;
}

/// A small curve under a card: one series over the last half hour, no
/// axes, a wash under it, the newest point ringed.
class Sparkline extends StatelessWidget {
  const Sparkline({
    super.key,
    required this.points,
    required this.color,
    this.max = 100,
    this.height = 36,
    this.rangeSeconds = 1800,
    this.now,
  });

  final List<ChartPoint> points;
  final Color color;
  final double max;
  final double height;
  final int rangeSeconds;
  final int? now;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    return SizedBox(
      height: height,
      width: double.infinity,
      child: CustomPaint(
        painter: _SparkPainter(
          points: points,
          color: color,
          scale: ChartScale.linear(max),
          now: now ?? DateTime.now().millisecondsSinceEpoch ~/ 1000,
          range: rangeSeconds,
          baseline: theme.colorScheme.outlineVariant,
          surface: theme.colorScheme.surfaceContainerLow,
        ),
      ),
    );
  }
}

class _SparkPainter extends CustomPainter {
  _SparkPainter({
    required this.points,
    required this.color,
    required this.scale,
    required this.now,
    required this.range,
    required this.baseline,
    required this.surface,
  });

  final List<ChartPoint> points;
  final Color color;
  final ChartScale scale;
  final int now;
  final int range;
  final Color baseline;
  final Color surface;

  @override
  void paint(Canvas canvas, Size size) {
    final plot = Rect.fromLTRB(0, 5, size.width - 5, size.height - 1);
    canvas.drawLine(plot.bottomLeft, Offset(size.width, plot.bottom), Paint()
      ..color = baseline
      ..strokeWidth = 1);
    // Until half an hour was read, the curve spans what there is.
    final known = points.where((point) => point.$2 != null).toList();
    if (known.isEmpty) return;
    final span = math.max(math.min(range, now - known.first.$1), 30);
    final offsets = [
      for (final (at, value) in known)
        if (now - at <= span)
          Offset(
            plot.right - plot.width * ((now - at) / span).clamp(0.0, 1.0),
            plot.bottom - plot.height * scale.fraction(value!),
          ),
    ];
    if (offsets.length >= 2) {
      canvas.drawPath(
        Path()..addPolygon([Offset(offsets.first.dx, plot.bottom), ...offsets, Offset(offsets.last.dx, plot.bottom)], true),
        Paint()..color = color.withValues(alpha: 0.10),
      );
      canvas.drawPath(
        Path()..addPolygon(offsets, false),
        Paint()
          ..color = color
          ..style = PaintingStyle.stroke
          ..strokeWidth = 2
          ..strokeJoin = StrokeJoin.round
          ..strokeCap = StrokeCap.round,
      );
    }
    if (offsets.isNotEmpty) {
      canvas.drawCircle(offsets.last, 6, Paint()..color = surface);
      canvas.drawCircle(offsets.last, 4, Paint()..color = color);
    }
  }

  @override
  bool shouldRepaint(_SparkPainter old) => true;
}
