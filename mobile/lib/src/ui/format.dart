// Small pieces shared by the screens: times, levels and colours.

import 'package:flutter/material.dart';

import '../../l10n/app_localizations.dart';
import '../alerts_store.dart';

/// "just now", "5 min ago", "yesterday", or the date beyond a week.
String ago(DateTime time, AppLocalizations text, {DateTime? now}) {
  final elapsed = (now ?? DateTime.now()).difference(time);
  if (elapsed.inMinutes < 1) return text.timeJustNow;
  if (elapsed.inHours < 1) return text.timeMinutes(elapsed.inMinutes);
  if (elapsed.inDays < 1) return text.timeHours(elapsed.inHours);
  if (elapsed.inDays < 7) return text.timeDays(elapsed.inDays);
  final local = time.toLocal();
  String two(int value) => value.toString().padLeft(2, '0');
  return '${local.year}-${two(local.month)}-${two(local.day)} ${two(local.hour)}:${two(local.minute)}';
}

/// How a level looks: an icon and a colour, always shown with its word.
class LevelLook {
  const LevelLook(this.icon, this.color);

  final IconData icon;
  final Color color;

  static LevelLook of(Level level, ColorScheme scheme) {
    final dark = scheme.brightness == Brightness.dark;
    return switch (level) {
      Level.critical => LevelLook(Icons.error, scheme.error),
      Level.warning => LevelLook(
        Icons.warning_amber_rounded,
        dark ? const Color(0xFFF5A742) : const Color(0xFFB45F00),
      ),
      Level.ok => LevelLook(
        Icons.check_circle,
        dark ? const Color(0xFF4CC38A) : const Color(0xFF15804C),
      ),
      Level.info => LevelLook(Icons.info, scheme.primary),
    };
  }
}

/// The colours of the desktop's connections, tuned per theme as there.
Color? hostColor(String name, Brightness brightness) {
  final dark = brightness == Brightness.dark;
  final (int onDark, int onLight) = switch (name) {
    'red' => (0xFFF26D6D, 0xFFD13434),
    'orange' => (0xFFF59342, 0xFFC85A00),
    'yellow' => (0xFFE8C54A, 0xFF9C7400),
    'green' => (0xFF4CC38A, 0xFF158A52),
    'teal' => (0xFF3CC2CF, 0xFF0A818E),
    'blue' => (0xFF5CA8FF, 0xFF1D6AD8),
    'purple' => (0xFFB38BFA, 0xFF7A48D8),
    'pink' => (0xFFF07CC0, 0xFFC02F86),
    _ => (0, 0),
  };
  if (onDark == 0) return null;
  return Color(dark ? onDark : onLight);
}

/// A message at the foot of the screen.
void tell(BuildContext context, String message) {
  ScaffoldMessenger.of(context)
    ..hideCurrentSnackBar()
    ..showSnackBar(SnackBar(content: Text(message)));
}

/// A screen with nothing to show yet.
class EmptyState extends StatelessWidget {
  const EmptyState({
    super.key,
    required this.icon,
    required this.title,
    this.hint,
  });

  final IconData icon;
  final String title;
  final String? hint;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    return Center(
      child: Padding(
        padding: const EdgeInsets.all(32),
        child: Column(
          mainAxisSize: MainAxisSize.min,
          children: [
            Icon(icon, size: 48, color: theme.colorScheme.outline),
            const SizedBox(height: 16),
            Text(
              title,
              style: theme.textTheme.titleMedium,
              textAlign: TextAlign.center,
            ),
            if (hint != null) ...[
              const SizedBox(height: 8),
              Text(
                hint!,
                style: theme.textTheme.bodyMedium?.copyWith(
                  color: theme.colorScheme.onSurfaceVariant,
                ),
                textAlign: TextAlign.center,
              ),
            ],
          ],
        ),
      ),
    );
  }
}
