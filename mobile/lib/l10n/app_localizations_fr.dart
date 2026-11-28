// ignore: unused_import
import 'package:intl/intl.dart' as intl;
import 'app_localizations.dart';

// ignore_for_file: type=lint

/// The translations for French (`fr`).
class AppLocalizationsFr extends AppLocalizations {
  AppLocalizationsFr([String locale = 'fr']) : super(locale);

  @override
  String get appTitle => 'Farfile';

  @override
  String get pairTitle => 'Associer à un ordinateur';

  @override
  String get pairIntro =>
      'Sur l\'ordinateur, ouvrez Farfile puis « Synchronisation et téléphone… » dans le menu ⓘ en bas de la liste : un QR code s\'affiche. Scannez-le pour retrouver ici vos connexions et recevoir les alertes de vos serveurs.';

  @override
  String get pairScan => 'Scanner le QR code';

  @override
  String get pairPaste => 'Coller un code';

  @override
  String get pairCodeLabel => 'Code d\'association';

  @override
  String get pairRead => 'Lire le code';

  @override
  String pairInvalid(String error) {
    return 'Ce code n\'est pas valable : $error';
  }

  @override
  String get pairConfirmTitle => 'Associer ce téléphone ?';

  @override
  String get pairFrom => 'Ordinateur';

  @override
  String get pairStore => 'Réglages gardés dans';

  @override
  String get pairAlerts => 'Alertes';

  @override
  String pairAlertsOn(String server) {
    return 'Oui, par $server';
  }

  @override
  String get pairAlertsOff => 'Désactivées sur l\'ordinateur';

  @override
  String get pairKey => 'Clé';

  @override
  String get pairConfirm => 'Associer';

  @override
  String get cancel => 'Annuler';

  @override
  String get pairSecretWarning =>
      'Ce code donne accès à vos réglages et à vos mots de passe : ne le montrez à personne.';

  @override
  String get pairWorking => 'Association et première synchronisation…';

  @override
  String pairSyncFailed(String error) {
    return 'Téléphone associé, mais la première synchronisation a échoué : $error';
  }

  @override
  String get scanTitle => 'Scanner le QR code';

  @override
  String get scanHint =>
      'Visez le QR code affiché par Farfile sur l\'ordinateur.';

  @override
  String get scanNotACode =>
      'Ce QR code n\'est pas un code d\'association de Farfile.';

  @override
  String scanNoCamera(String error) {
    return 'Caméra indisponible : $error';
  }

  @override
  String get tabAlerts => 'Alertes';

  @override
  String get tabServers => 'Serveurs';

  @override
  String get tabConnections => 'Connexions';

  @override
  String get settings => 'Réglages';

  @override
  String get alertsEmpty => 'Aucune alerte reçue';

  @override
  String get alertsEmptyHint =>
      'Les alertes de vos serveurs surveillés arriveront ici. Tirez vers le bas pour vérifier.';

  @override
  String get alertsOff =>
      'Les alertes sont désactivées dans cette association : activez-les sur l\'ordinateur, puis associez de nouveau ce téléphone.';

  @override
  String get levelCritical => 'Critique';

  @override
  String get levelWarning => 'Attention';

  @override
  String get levelOk => 'Rétabli';

  @override
  String get levelInfo => 'Info';

  @override
  String alertFrom(String from) {
    return 'Vu par $from';
  }

  @override
  String get alertFromServer => 'Vu par le serveur lui-même';

  @override
  String refreshFailed(String error) {
    return 'Vérification impossible : $error';
  }

  @override
  String get serversEmpty => 'Aucun serveur surveillé';

  @override
  String get serversEmptyHint =>
      'Ajoutez des serveurs au tableau de bord de Farfile sur l\'ordinateur : ils apparaîtront ici après la synchronisation.';

  @override
  String get stateOk => 'OK';

  @override
  String get stateUnknown => 'Aucune alerte reçue';

  @override
  String serverAlertsTitle(String server) {
    return 'Alertes de $server';
  }

  @override
  String get serverNoAlerts => 'Aucune alerte reçue pour ce serveur.';

  @override
  String get connectionsEmpty => 'Aucune connexion synchronisée';

  @override
  String get connectionsEmptyHint =>
      'Les connexions enregistrées sur l\'ordinateur apparaîtront ici après la synchronisation.';

  @override
  String get connectionsSearch => 'Rechercher';

  @override
  String get connectionsNoMatch => 'Aucune connexion ne correspond.';

  @override
  String get noFolder => 'Sans dossier';

  @override
  String get favorite => 'Favori';

  @override
  String get detailProtocol => 'Protocole';

  @override
  String get detailEndpoint => 'Point d\'accès';

  @override
  String get detailHost => 'Hôte';

  @override
  String get detailPort => 'Port';

  @override
  String get detailAccessKey => 'Clé d\'accès';

  @override
  String get detailUser => 'Utilisateur';

  @override
  String get detailRegion => 'Région';

  @override
  String get detailPath => 'Dossier de départ';

  @override
  String get detailFolder => 'Dossier';

  @override
  String get detailTags => 'Étiquettes';

  @override
  String get detailSecret => 'Mot de passe ou clé secrète';

  @override
  String get secretSynced => 'Synchronisé, gardé chiffré sur ce téléphone';

  @override
  String get secretNotSynced => 'Non synchronisé';

  @override
  String get detailWatched => 'Surveillé sur le tableau de bord';

  @override
  String get yes => 'Oui';

  @override
  String get no => 'Non';

  @override
  String get copy => 'Copier';

  @override
  String get copied => 'Copié';

  @override
  String get defaultPort => 'par défaut';

  @override
  String get settingsPairing => 'Association';

  @override
  String get settingsSync => 'Synchronisation';

  @override
  String get syncNever => 'Jamais synchronisé';

  @override
  String syncLast(String when) {
    return 'Dernière synchronisation $when';
  }

  @override
  String syncChanged(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count changements reçus',
      one: '1 changement reçu',
      zero: 'Rien de nouveau',
    );
    return '$_temp0';
  }

  @override
  String syncFailed(String error) {
    return 'Échec : $error';
  }

  @override
  String get syncNow => 'Synchroniser maintenant';

  @override
  String get syncing => 'Synchronisation…';

  @override
  String get settingsDevices => 'Appareils associés';

  @override
  String get thisDevice => 'Ce téléphone';

  @override
  String deviceSeen(String when) {
    return 'Vu $when';
  }

  @override
  String get settingsAlerts => 'Alertes';

  @override
  String get backgroundAlerts => 'Recevoir les alertes en arrière-plan';

  @override
  String get backgroundAlertsAndroid =>
      'Garde une connexion au serveur d\'alertes, signalée par une notification permanente.';

  @override
  String get backgroundAlertsIos =>
      'iOS vérifie de temps en temps, quand il le décide ; les alertes arrivent en direct quand l\'app est ouverte.';

  @override
  String get alertsServer => 'Serveur d\'alertes';

  @override
  String get sendTest => 'Envoyer une alerte de test';

  @override
  String get testTitle => 'Alerte de test';

  @override
  String testBody(String device) {
    return 'Si vous lisez ceci, les alertes arrivent sur $device.';
  }

  @override
  String get testSent => 'Alerte de test envoyée';

  @override
  String testFailed(String error) {
    return 'Envoi impossible : $error';
  }

  @override
  String get notificationsDenied =>
      'Les notifications de Farfile sont désactivées : autorisez-les dans les réglages du système pour recevoir les alertes.';

  @override
  String get unpair => 'Dissocier ce téléphone';

  @override
  String get unpairConfirmTitle => 'Dissocier ce téléphone ?';

  @override
  String get unpairConfirmBody =>
      'Les connexions, mots de passe et alertes gardés sur ce téléphone seront effacés. Rien ne change sur l\'ordinateur ni dans le stockage synchronisé.';

  @override
  String get unpairConfirm => 'Dissocier';

  @override
  String get serviceTitle => 'Farfile surveille vos serveurs';

  @override
  String get serviceText => 'Connecté au serveur d\'alertes';

  @override
  String get channelCritical => 'Alertes critiques';

  @override
  String get channelWarning => 'Alertes';

  @override
  String get channelInfo => 'Retours à la normale et informations';

  @override
  String get timeJustNow => 'à l\'instant';

  @override
  String timeMinutes(int count) {
    return 'il y a $count min';
  }

  @override
  String timeHours(int count) {
    return 'il y a $count h';
  }

  @override
  String timeDays(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: 'il y a $count jours',
      one: 'hier',
    );
    return '$_temp0';
  }
}
