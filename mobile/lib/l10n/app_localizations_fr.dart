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

  @override
  String get close => 'Fermer';

  @override
  String get ok => 'OK';

  @override
  String get dbSearch => 'Chercher';

  @override
  String get dbThroughSsh => 'Par SSH';

  @override
  String get dbNothing => 'Rien ici';

  @override
  String get dbConsole => 'Console';

  @override
  String get dbUsers => 'Utilisateurs';

  @override
  String get dbCreateDatabase => 'Nouvelle base';

  @override
  String get dbName => 'Nom';

  @override
  String get dbFirstCollection => 'Première collection';

  @override
  String get dbDrop => 'Supprimer';

  @override
  String dbDropDatabaseConfirm(String name) {
    return 'Supprimer la base « $name » et tout ce qu\'elle contient ? C\'est définitif.';
  }

  @override
  String get dbCreateCollection => 'Nouvelle collection';

  @override
  String get dbCreateTable => 'Nouvelle table';

  @override
  String get dbRenameTable => 'Renommer';

  @override
  String get dbTruncateTable => 'Vider';

  @override
  String get dbDropTable => 'Supprimer la table';

  @override
  String get dbNewName => 'Nouveau nom';

  @override
  String dbTruncateConfirm(String name) {
    return 'Vider « $name » ? Toutes ses lignes seront supprimées, la table reste.';
  }

  @override
  String dbDropTableConfirm(String name) {
    return 'Supprimer « $name » et toutes ses données ? C\'est définitif.';
  }

  @override
  String get dbView => 'vue';

  @override
  String get dbData => 'Données';

  @override
  String get dbStructure => 'Structure';

  @override
  String get dbDocuments => 'Documents';

  @override
  String get dbIndexes => 'Index';

  @override
  String get dbNoPrimaryKey =>
      'Cette table n\'a pas de clé primaire : ses lignes ne peuvent pas être modifiées d\'ici.';

  @override
  String get dbAddRow => 'Ajouter une ligne';

  @override
  String get dbReview => 'Vérifier';

  @override
  String get dbOrderByKey => 'Par clé primaire';

  @override
  String get dbSort => 'Tri';

  @override
  String get dbRefresh => 'Actualiser';

  @override
  String get dbNoRows => 'Aucune ligne';

  @override
  String get dbPrevious => 'Précédents';

  @override
  String get dbNext => 'Suivants';

  @override
  String get dbNewRow => 'Nouvelle ligne';

  @override
  String get dbEditRow => 'Modifier la ligne';

  @override
  String get dbDeleteRow => 'Supprimer la ligne';

  @override
  String get dbKeep => 'Garder';

  @override
  String get dbValue => 'Valeur';

  @override
  String get dbDefault => 'Par défaut';

  @override
  String get dbAddDocument => 'Ajouter un document';

  @override
  String get dbFilter => 'Filtre';

  @override
  String get dbNoDocuments => 'Aucun document';

  @override
  String get dbNewDocument => 'Nouveau document';

  @override
  String get dbEditDocument => 'Modifier le document';

  @override
  String get dbDeleteDocument => 'Supprimer le document';

  @override
  String get dbEditColumnAction => 'Modifier';

  @override
  String get dbRenameColumn => 'Renommer la colonne';

  @override
  String get dbDropColumn => 'Supprimer la colonne';

  @override
  String dbDropColumnConfirm(String name) {
    return 'Supprimer la colonne « $name » et ses valeurs ?';
  }

  @override
  String get dbPrimaryKey => 'Clé primaire';

  @override
  String get dbPrimaryKeyAction => 'Clé primaire…';

  @override
  String get dbColumns => 'Colonnes';

  @override
  String get dbAddColumn => 'Ajouter une colonne';

  @override
  String get dbAutoIncrement => 'auto-incrément';

  @override
  String get dbFields => 'Champs (échantillon)';

  @override
  String get dbAddIndex => 'Ajouter un index';

  @override
  String get dbUnique => 'unique';

  @override
  String dbDropIndexConfirm(String name) {
    return 'Supprimer l\'index « $name » ?';
  }

  @override
  String get dbForeignKeys => 'Clés étrangères';

  @override
  String get dbAddForeignKey => 'Ajouter une clé étrangère';

  @override
  String dbDropForeignKeyConfirm(String name) {
    return 'Supprimer la clé étrangère « $name » ?';
  }

  @override
  String get dbOptions => 'Options';

  @override
  String get dbDefinition => 'Définition';

  @override
  String get dbColumnName => 'Nom de la colonne';

  @override
  String get dbColumnType => 'Type';

  @override
  String get dbColumnTypes => 'Types courants';

  @override
  String get dbColumnDefault => 'Valeur par défaut (SQL)';

  @override
  String get dbNullable => 'Peut être NULL';

  @override
  String get dbRemove => 'Retirer';

  @override
  String get dbTableNeedsColumns =>
      'Donnez un nom à la table et au moins une colonne.';

  @override
  String get dbTableName => 'Nom de la table';

  @override
  String dbEditColumn(String name) {
    return 'Modifier « $name »';
  }

  @override
  String get dbIndexName => 'Nom de l\'index';

  @override
  String get dbIndexFields => 'Champs (-champ pour décroissant)';

  @override
  String get dbIndexColumns => 'Colonnes';

  @override
  String get dbForeignKeyName => 'Nom de la clé';

  @override
  String get dbReferencedTable => 'Table référencée';

  @override
  String get dbReferencedColumns => 'Colonnes référencées';

  @override
  String get dbOnDelete => 'À la suppression';

  @override
  String get dbServerDefault => 'Comportement du serveur';

  @override
  String get dbChooseDatabase => 'Choisir une base';

  @override
  String get dbHistory => 'Historique';

  @override
  String get dbNoHistory => 'Aucune requête encore';

  @override
  String get dbCancelQuery => 'Arrêter la requête';

  @override
  String get dbRun => 'Exécuter';

  @override
  String get dbShare => 'Partager';

  @override
  String get dbMoreRows => 'd\'autres lignes non lues';

  @override
  String get dbCreateUser => 'Nouvel utilisateur';

  @override
  String get dbUserName => 'Nom d\'utilisateur';

  @override
  String get dbUserHost => 'Hôte';

  @override
  String get dbUserHostHint => '% pour partout, localhost pour le serveur seul';

  @override
  String get dbAuthDatabase => 'Base d\'authentification';

  @override
  String get dbPassword => 'Mot de passe';

  @override
  String get dbChangePassword => 'Changer le mot de passe';

  @override
  String get dbDropUser => 'Supprimer l\'utilisateur';

  @override
  String dbDropUserConfirm(String name) {
    return 'Supprimer l\'utilisateur « $name » ?';
  }

  @override
  String get dbGrant => 'Accorder';

  @override
  String get dbRevoke => 'Retirer';

  @override
  String get dbRoles => 'Rôles';

  @override
  String get dbPrivileges => 'Privilèges';

  @override
  String get dbPrivilegesIn => 'Privilèges dans';

  @override
  String get dbGrantOn => 'Sur';

  @override
  String get dbGrantGlobal => 'Tout le serveur';

  @override
  String get dbGrantDatabase => 'Une base';

  @override
  String get dbGrantSchema => 'Un schéma';

  @override
  String get dbGrantTable => 'Une table';

  @override
  String get dbDatabase => 'Base';

  @override
  String get dbSchema => 'Schéma';

  @override
  String get dbSuperuser => 'super-utilisateur';

  @override
  String get dbNoLogin => 'sans connexion';

  @override
  String get dbRetry => 'Réessayer';

  @override
  String get dbApplied => 'Appliqué';

  @override
  String get dbContinue => 'Continuer';

  @override
  String get dbReviewTransaction =>
      'Ils s\'exécuteront ensemble : en cas d\'erreur, rien n\'est changé.';

  @override
  String get dbReviewNoTransaction =>
      'Certains ne peuvent pas s\'annuler : ils s\'exécutent un par un.';

  @override
  String get dbLogin => 'Identifiant ou mot de passe refusé par la base';

  @override
  String dbTls(String message) {
    return 'Chiffrement impossible : $message';
  }

  @override
  String get dbHostKey => 'La clé du serveur SSH du tunnel a changé';

  @override
  String get dbSshLogin => 'Le serveur SSH du tunnel a refusé la connexion';

  @override
  String dbTunnel(String message) {
    return 'Le serveur SSH n\'atteint pas la base : $message';
  }

  @override
  String dbStatement(String message, String code) {
    return '$message ($code)';
  }

  @override
  String get dbCancelled => 'Requête arrêtée';

  @override
  String get dbTunnelJump =>
      'La connexion SSH du tunnel passe par un rebond : pas encore possible depuis le téléphone';

  @override
  String get dbTunnelAgent =>
      'La connexion SSH du tunnel se connecte avec l\'agent SSH de l\'ordinateur : impossible depuis le téléphone';

  @override
  String get dbTunnelNoCredentials =>
      'Ni mot de passe ni clé synchronisés pour la connexion SSH du tunnel';

  @override
  String get dbTunnelMissing =>
      'La connexion SSH du tunnel n\'est pas synchronisée sur ce téléphone';

  @override
  String get dbTunnelNotSsh => 'Le tunnel doit passer par une connexion SSH';

  @override
  String dbReviewTitle(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count instructions',
      one: '1 instruction',
    );
    return '$_temp0';
  }

  @override
  String dbRows(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '≈ $count lignes',
      one: '1 ligne',
    );
    return '$_temp0';
  }

  @override
  String dbPending(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count changements en attente',
      one: '1 changement en attente',
    );
    return '$_temp0';
  }

  @override
  String dbPage(int from, int to, String total) {
    return '$from–$to $total';
  }

  @override
  String dbAbout(int count) {
    return 'sur ≈ $count';
  }

  @override
  String dbRowsShown(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count lignes',
      one: '1 ligne',
    );
    return '$_temp0';
  }

  @override
  String dbDocumentsShown(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count documents',
      one: '1 document',
    );
    return '$_temp0';
  }

  @override
  String dbAffected(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count lignes touchées',
      one: '1 ligne touchée',
      zero: 'aucune ligne touchée',
    );
    return '$_temp0';
  }

  @override
  String dbDuration(int ms) {
    return '$ms ms';
  }

  @override
  String get dbReviewOne => 'En cas d\'erreur, rien n\'est changé.';

  @override
  String get dbReviewOneNoTransaction =>
      'Il prend effet aussitôt : il ne peut pas être annulé.';

  @override
  String dbShowAll(int count) {
    return 'Tout afficher ($count)';
  }
}
