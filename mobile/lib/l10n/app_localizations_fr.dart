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

  @override
  String get figureCpu => 'Processeur';

  @override
  String get figureMemory => 'Mémoire';

  @override
  String get figureSwap => 'Swap';

  @override
  String figureDisk(String mount) {
    return 'Disque $mount';
  }

  @override
  String get figureLoad => 'Charge';

  @override
  String get figureLoadAverages => 'Charge 1, 5, 15 min';

  @override
  String get figureUptime => 'Allumé depuis';

  @override
  String get figureNetwork => 'Réseau';

  @override
  String get figureSystem => 'Système';

  @override
  String get figureHost => 'Nom de la machine';

  @override
  String get figureCores => 'Cœurs';

  @override
  String valuePercent(String value) {
    return '$value %';
  }

  @override
  String valueOf(String used, String total) {
    return '$used sur $total';
  }

  @override
  String valueLoadPerCore(String value) {
    return '$value par cœur';
  }

  @override
  String valueLoadAverages(String one, String five, String fifteen) {
    return '$one · $five · $fifteen';
  }

  @override
  String valueRates(String received, String sent) {
    return '↓ $received/s · ↑ $sent/s';
  }

  @override
  String uptimeDays(String days, String hours) {
    return '$days j $hours h';
  }

  @override
  String uptimeHours(String hours, String minutes) {
    return '$hours h $minutes min';
  }

  @override
  String uptimeMinutes(String minutes) {
    return '$minutes min';
  }

  @override
  String unitB(String value) {
    return '$value o';
  }

  @override
  String unitKB(String value) {
    return '$value Ko';
  }

  @override
  String unitMB(String value) {
    return '$value Mo';
  }

  @override
  String unitGB(String value) {
    return '$value Go';
  }

  @override
  String unitTB(String value) {
    return '$value To';
  }

  @override
  String get figureNotWatched => 'sans seuil';

  @override
  String get readingConnecting => 'Connexion…';

  @override
  String get readUnreachable => 'Serveur injoignable';

  @override
  String get readLogin => 'Connexion refusée : mot de passe ou clé incorrects';

  @override
  String get readHostKey => 'La clé du serveur a changé';

  @override
  String get readHostKeyAction => 'Vérifier…';

  @override
  String get readJump =>
      'Passe par un serveur de rebond : pas encore possible depuis le téléphone';

  @override
  String get readAgent =>
      'Se connecte avec l\'agent SSH de l\'ordinateur : impossible depuis le téléphone';

  @override
  String get readNoCredentials =>
      'Ni mot de passe ni clé synchronisés pour ce serveur';

  @override
  String get readNotSsh => 'Ce n\'est pas une connexion SSH';

  @override
  String get readMissing => 'Connexion introuvable : synchronisez ce téléphone';

  @override
  String readOther(String error) {
    return 'Lecture impossible : $error';
  }

  @override
  String readUnsupported(String system) {
    return 'Système non pris en charge : le tableau de bord lit les serveurs Linux ($system)';
  }

  @override
  String get hostKeyTitle => 'La clé du serveur a changé';

  @override
  String get hostKeyBody =>
      'Le serveur présente une autre clé que celle connue. C\'est normal s\'il a été réinstallé ; sinon, quelqu\'un pourrait se faire passer pour lui. Comparez avec la clé du serveur avant de lui faire confiance.';

  @override
  String get hostKeyKnown => 'Clé connue';

  @override
  String get hostKeySeen => 'Clé présentée';

  @override
  String get hostKeyTrust => 'Faire confiance à la nouvelle clé';

  @override
  String get detailDisks => 'Disques';

  @override
  String get detailLastAlerts => 'Dernières alertes';

  @override
  String get detailNoReading => 'Pas encore de lecture';

  @override
  String metricDisk(String mount) {
    return 'disque $mount';
  }

  @override
  String get metricMemory => 'mémoire';

  @override
  String get metricCpu => 'processeur';

  @override
  String get metricSwap => 'swap';

  @override
  String get metricLoad => 'charge';

  @override
  String alertAtPercent(String what, String value) {
    return '$what à $value %';
  }

  @override
  String alertLoadPerCore(String value) {
    return 'charge de $value par cœur';
  }

  @override
  String get alertOffline => 'ne répond plus';

  @override
  String alertBack(String what) {
    return '$what : retour à la normale';
  }

  @override
  String alertLimit(String limit) {
    return 'seuil : $limit';
  }

  @override
  String get rangeMinutes30 => '30 min';

  @override
  String get rangeHours6 => '6 h';

  @override
  String get rangeHours24 => '24 h';

  @override
  String get rangeDays7 => '7 j';

  @override
  String get chartLoadPerCore => 'Charge par cœur';

  @override
  String get chartFullestDisk => 'Disque le plus plein';

  @override
  String get chartReceived => 'reçu';

  @override
  String get chartSent => 'envoyé';

  @override
  String chartThreshold(String value) {
    return 'seuil $value';
  }

  @override
  String get chartNoData => 'Pas encore de mesure sur cette période';

  @override
  String get chartLiveOnly =>
      'Ce serveur ne garde pas d\'historique hors connexion : les courbes se dessinent au fil des mesures du téléphone.';

  @override
  String chartCardTrend(String figure) {
    return '$figure · 30 min';
  }

  @override
  String get detailCharts => 'Courbes';

  @override
  String get filesEmpty => 'Ce dossier est vide';

  @override
  String get filesSearch => 'Chercher dans ce dossier';

  @override
  String get filesNoMatch => 'Rien ne correspond';

  @override
  String get filesOpen => 'Ouvrir';

  @override
  String get filesShare => 'Partager';

  @override
  String get filesDownload => 'Télécharger';

  @override
  String get filesRename => 'Renommer';

  @override
  String get filesDelete => 'Supprimer';

  @override
  String get filesCopyLink => 'Copier un lien de partage';

  @override
  String get filesLinkCopied => 'Lien copié, valable 7 jours';

  @override
  String get filesUpload => 'Envoyer des fichiers';

  @override
  String get filesNewFolder => 'Nouveau dossier';

  @override
  String get filesName => 'Nom';

  @override
  String get filesCreate => 'Créer';

  @override
  String filesDeleteTitle(String name) {
    return 'Supprimer « $name » ?';
  }

  @override
  String get filesDeleteFolderBody =>
      'Le dossier et tout ce qu\'il contient seront supprimés du serveur.';

  @override
  String get filesDeleteFileBody => 'Le fichier sera supprimé du serveur.';

  @override
  String get filesTransfers => 'Transferts';

  @override
  String get filesTransfersEmpty => 'Aucun transfert';

  @override
  String get filesClearEnded => 'Effacer les terminés';

  @override
  String get transferDone => 'Terminé';

  @override
  String get transferCancelled => 'Annulé';

  @override
  String transferFailed(String error) {
    return 'Échec : $error';
  }

  @override
  String filesDownloaded(String name) {
    return '« $name » téléchargé';
  }

  @override
  String filesUploaded(String name) {
    return '« $name » envoyé';
  }

  @override
  String get filesNotFound => 'Ce fichier ou dossier n\'existe plus';

  @override
  String get filesDenied => 'Le serveur refuse l\'accès à ce compte';

  @override
  String get filesNotSupported =>
      'Cette connexion n\'est pas un serveur de fichiers';

  @override
  String get filesOpenFailed => 'Aucune app ne sait ouvrir ce fichier';

  @override
  String get filesRoot => 'Racine';

  @override
  String get filesBuckets => 'Buckets';

  @override
  String get filesDetails => 'Détails';

  @override
  String get filesTerminal => 'Terminal';

  @override
  String get filesPreviewBinary =>
      'Ce fichier ne s\'affiche pas ici : ouvrez-le avec une autre app.';

  @override
  String get terminalConnecting => 'Connexion…';

  @override
  String get terminalEnded => 'Session terminée';

  @override
  String terminalExited(String status) {
    return 'Session terminée (code $status)';
  }

  @override
  String get terminalReconnect => 'Reconnecter';

  @override
  String get terminalNew => 'Nouveau terminal';

  @override
  String get terminalCopy => 'Copier la sélection';

  @override
  String get terminalPaste => 'Coller';

  @override
  String get terminalClose => 'Fermer le terminal';

  @override
  String get terminalBigger => 'Agrandir le texte';

  @override
  String get terminalSmaller => 'Réduire le texte';

  @override
  String get terminalSessions => 'Terminaux ouverts';
}
