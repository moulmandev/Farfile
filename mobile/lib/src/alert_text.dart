// The words of an alert. A computer sends its own, in its language; a
// server's collector sends none, only the figures: the phone writes them,
// in the phone's language. Used by the list and by the notifications.

import 'package:intl/intl.dart';

import '../l10n/app_localizations.dart';
import 'alerts_store.dart';

/// A number in the language's way: `2,5` in French.
String decimal(num value, AppLocalizations text, {int digits = 1}) {
  final format = NumberFormat.decimalPatternDigits(
    locale: text.localeName,
    decimalDigits: digits,
  );
  return format.format(value);
}

/// What an alert is about, in the middle of a sentence: `disque /`,
/// `mémoire`; null for what the phone has no words for.
String? metricWords(String metric, AppLocalizations text) {
  if (metric.startsWith('disk:')) return text.metricDisk(metric.substring(5));
  return switch (metric) {
    'memory' => text.metricMemory,
    'cpu' => text.metricCpu,
    'swap' => text.metricSwap,
    'load' => text.metricLoad,
    _ => null,
  };
}

/// A figure as the alert gives it: `96 %` for a share, `2,5 par cœur` for
/// the load.
String _value(String metric, double value, AppLocalizations text) => metric == 'load'
    ? text.valueLoadPerCore(decimal(value, text, digits: 1))
    : text.valuePercent(decimal(value, text, digits: 0));

/// The heading of an alert: its own title, else the server's name.
String alertTitle(StoredAlert alert) =>
    alert.title.isNotEmpty ? alert.title : alert.server;

/// The sentence of an alert: its own text, else one written from its
/// figures (`disque / à 96 % · seuil : 95 %`, `mémoire : retour à la
/// normale`).
String alertBody(StoredAlert alert, AppLocalizations text) {
  if (alert.body.isNotEmpty || alert.title.isNotEmpty) return alert.body;
  if (alert.metric == 'offline') return text.alertOffline;
  final what = metricWords(alert.metric, text);
  if (what == null) return '';
  if (alert.levelKind == Level.ok) return text.alertBack(what);
  final value = alert.value;
  if (value == null) return what;
  final sentence = alert.metric == 'load'
      ? text.alertLoadPerCore(decimal(value, text, digits: 1))
      : text.alertAtPercent(what, decimal(value, text, digits: 0));
  final limit = alert.limit;
  if (limit == null) return sentence;
  return '$sentence · ${text.alertLimit(_value(alert.metric, limit, text))}';
}
