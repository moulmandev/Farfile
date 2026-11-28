// The app: its themes, its languages, and which screen comes first.

import 'dart:async';

import 'package:flutter/material.dart';
import 'package:flutter_localizations/flutter_localizations.dart';

import '../../l10n/app_localizations.dart';
import '../app_controller.dart';
import 'home_screen.dart';
import 'pairing_screen.dart';

/// The blue of the desktop's icon.
const seed = Color(0xFF3B5BDB);

class FarfileApp extends StatefulWidget {
  const FarfileApp({super.key, required this.controller, this.links});

  final AppController controller;

  /// The `farfile://pair#…` links opened while the app runs, and the one
  /// that started it.
  final Stream<Uri>? links;

  @override
  State<FarfileApp> createState() => _FarfileAppState();
}

class _FarfileAppState extends State<FarfileApp> {
  StreamSubscription<Uri>? _links;

  @override
  void initState() {
    super.initState();
    _links = widget.links?.listen((uri) {
      final link = uri.toString();
      if (link.startsWith('farfile:')) widget.controller.pendingCode.value = link;
    });
  }

  @override
  void dispose() {
    _links?.cancel();
    super.dispose();
  }

  ThemeData _theme(Brightness brightness) => ThemeData(
    colorScheme: ColorScheme.fromSeed(seedColor: seed, brightness: brightness),
    useMaterial3: true,
  );

  @override
  Widget build(BuildContext context) {
    return AppScope(
      controller: widget.controller,
      child: MaterialApp(
        onGenerateTitle: (context) => AppLocalizations.of(context).appTitle,
        theme: _theme(Brightness.light),
        darkTheme: _theme(Brightness.dark),
        localizationsDelegates: const [
          AppLocalizations.delegate,
          GlobalMaterialLocalizations.delegate,
          GlobalWidgetsLocalizations.delegate,
          GlobalCupertinoLocalizations.delegate,
        ],
        supportedLocales: AppLocalizations.supportedLocales,
        // The system's language when the app speaks it, else English.
        localeResolutionCallback: (locale, supported) {
          for (final candidate in supported) {
            if (candidate.languageCode == locale?.languageCode) return candidate;
          }
          return const Locale('en');
        },
        home: const _Root(),
      ),
    );
  }
}

/// The pairing screen until paired, then the home screen.
class _Root extends StatelessWidget {
  const _Root();

  @override
  Widget build(BuildContext context) {
    final controller = AppScope.of(context);
    controller.text = AppLocalizations.of(context);
    if (!controller.loaded) {
      return const Scaffold(body: Center(child: CircularProgressIndicator()));
    }
    if (!controller.paired || controller.pairingNow) {
      return const PairingScreen(watchLinks: true);
    }
    return const HomeScreen();
  }
}
