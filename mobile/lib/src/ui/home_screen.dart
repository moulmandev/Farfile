// The paired app: alerts, servers and connections, settings in the bar.

import 'package:flutter/material.dart';

import '../../l10n/app_localizations.dart';
import '../app_controller.dart';
import 'alerts_view.dart';
import 'connections_view.dart';
import 'pairing_screen.dart';
import 'dashboard_view.dart';
import 'settings_screen.dart';

class HomeScreen extends StatefulWidget {
  const HomeScreen({super.key});

  @override
  State<HomeScreen> createState() => _HomeScreenState();
}

class _HomeScreenState extends State<HomeScreen> {
  int _tab = 0;
  AppController? _controller;

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    final controller = AppScope.of(context);
    if (!identical(controller, _controller)) {
      _controller?.pendingCode.removeListener(_onCode);
      _controller = controller..pendingCode.addListener(_onCode);
      // A link that came before this screen was built.
      if (controller.pendingCode.value != null) {
        WidgetsBinding.instance.addPostFrameCallback((_) => _onCode());
      }
    }
  }

  @override
  void dispose() {
    _controller?.pendingCode.removeListener(_onCode);
    super.dispose();
  }

  /// A pairing code opened from a link while already paired: offer to pair
  /// with that computer instead.
  void _onCode() {
    final code = _controller?.pendingCode.value;
    if (code == null || !mounted) return;
    _controller!.pendingCode.value = null;
    Navigator.of(context).push(
      MaterialPageRoute(builder: (_) => PairingScreen(initialCode: code)),
    );
  }

  @override
  Widget build(BuildContext context) {
    final text = AppLocalizations.of(context);
    final titles = [text.tabAlerts, text.tabServers, text.tabConnections];
    return Scaffold(
      appBar: AppBar(
        title: Text(titles[_tab]),
        actions: [
          IconButton(
            tooltip: text.settings,
            icon: const Icon(Icons.settings_outlined),
            onPressed: () => Navigator.of(context).push(
              MaterialPageRoute(builder: (_) => const SettingsScreen()),
            ),
          ),
        ],
      ),
      body: switch (_tab) {
        0 => const AlertsTab(),
        1 => const DashboardTab(),
        _ => const ConnectionsTab(),
      },
      bottomNavigationBar: NavigationBar(
        selectedIndex: _tab,
        onDestinationSelected: (index) => setState(() => _tab = index),
        destinations: [
          NavigationDestination(
            icon: const Icon(Icons.notifications_outlined),
            selectedIcon: const Icon(Icons.notifications),
            label: text.tabAlerts,
          ),
          NavigationDestination(
            icon: const Icon(Icons.dns_outlined),
            selectedIcon: const Icon(Icons.dns),
            label: text.tabServers,
          ),
          NavigationDestination(
            icon: const Icon(Icons.cable_outlined),
            selectedIcon: const Icon(Icons.cable),
            label: text.tabConnections,
          ),
        ],
      ),
    );
  }
}
