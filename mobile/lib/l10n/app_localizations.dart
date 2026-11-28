import 'dart:async';

import 'package:flutter/foundation.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_localizations/flutter_localizations.dart';
import 'package:intl/intl.dart' as intl;

import 'app_localizations_de.dart';
import 'app_localizations_en.dart';
import 'app_localizations_es.dart';
import 'app_localizations_fr.dart';

// ignore_for_file: type=lint

/// Callers can lookup localized strings with an instance of AppLocalizations
/// returned by `AppLocalizations.of(context)`.
///
/// Applications need to include `AppLocalizations.delegate()` in their app's
/// `localizationDelegates` list, and the locales they support in the app's
/// `supportedLocales` list. For example:
///
/// ```dart
/// import 'l10n/app_localizations.dart';
///
/// return MaterialApp(
///   localizationsDelegates: AppLocalizations.localizationsDelegates,
///   supportedLocales: AppLocalizations.supportedLocales,
///   home: MyApplicationHome(),
/// );
/// ```
///
/// ## Update pubspec.yaml
///
/// Please make sure to update your pubspec.yaml to include the following
/// packages:
///
/// ```yaml
/// dependencies:
///   # Internationalization support.
///   flutter_localizations:
///     sdk: flutter
///   intl: any # Use the pinned version from flutter_localizations
///
///   # Rest of dependencies
/// ```
///
/// ## iOS Applications
///
/// iOS applications define key application metadata, including supported
/// locales, in an Info.plist file that is built into the application bundle.
/// To configure the locales supported by your app, you’ll need to edit this
/// file.
///
/// First, open your project’s ios/Runner.xcworkspace Xcode workspace file.
/// Then, in the Project Navigator, open the Info.plist file under the Runner
/// project’s Runner folder.
///
/// Next, select the Information Property List item, select Add Item from the
/// Editor menu, then select Localizations from the pop-up menu.
///
/// Select and expand the newly-created Localizations item then, for each
/// locale your application supports, add a new item and select the locale
/// you wish to add from the pop-up menu in the Value field. This list should
/// be consistent with the languages listed in the AppLocalizations.supportedLocales
/// property.
abstract class AppLocalizations {
  AppLocalizations(String locale)
    : localeName = intl.Intl.canonicalizedLocale(locale.toString());

  final String localeName;

  static AppLocalizations of(BuildContext context) {
    return Localizations.of<AppLocalizations>(context, AppLocalizations)!;
  }

  static const LocalizationsDelegate<AppLocalizations> delegate =
      _AppLocalizationsDelegate();

  /// A list of this localizations delegate along with the default localizations
  /// delegates.
  ///
  /// Returns a list of localizations delegates containing this delegate along with
  /// GlobalMaterialLocalizations.delegate, GlobalCupertinoLocalizations.delegate,
  /// and GlobalWidgetsLocalizations.delegate.
  ///
  /// Additional delegates can be added by appending to this list in
  /// MaterialApp. This list does not have to be used at all if a custom list
  /// of delegates is preferred or required.
  static const List<LocalizationsDelegate<dynamic>> localizationsDelegates =
      <LocalizationsDelegate<dynamic>>[
        delegate,
        GlobalMaterialLocalizations.delegate,
        GlobalCupertinoLocalizations.delegate,
        GlobalWidgetsLocalizations.delegate,
      ];

  /// A list of this localizations delegate's supported locales.
  static const List<Locale> supportedLocales = <Locale>[
    Locale('de'),
    Locale('en'),
    Locale('es'),
    Locale('fr'),
  ];

  /// No description provided for @appTitle.
  ///
  /// In fr, this message translates to:
  /// **'Farfile'**
  String get appTitle;

  /// No description provided for @pairTitle.
  ///
  /// In fr, this message translates to:
  /// **'Associer à un ordinateur'**
  String get pairTitle;

  /// No description provided for @pairIntro.
  ///
  /// In fr, this message translates to:
  /// **'Sur l\'ordinateur, ouvrez Farfile puis « Synchronisation et téléphone… » dans le menu ⓘ en bas de la liste : un QR code s\'affiche. Scannez-le pour retrouver ici vos connexions et recevoir les alertes de vos serveurs.'**
  String get pairIntro;

  /// No description provided for @pairScan.
  ///
  /// In fr, this message translates to:
  /// **'Scanner le QR code'**
  String get pairScan;

  /// No description provided for @pairPaste.
  ///
  /// In fr, this message translates to:
  /// **'Coller un code'**
  String get pairPaste;

  /// No description provided for @pairCodeLabel.
  ///
  /// In fr, this message translates to:
  /// **'Code d\'association'**
  String get pairCodeLabel;

  /// No description provided for @pairRead.
  ///
  /// In fr, this message translates to:
  /// **'Lire le code'**
  String get pairRead;

  /// No description provided for @pairInvalid.
  ///
  /// In fr, this message translates to:
  /// **'Ce code n\'est pas valable : {error}'**
  String pairInvalid(String error);

  /// No description provided for @pairConfirmTitle.
  ///
  /// In fr, this message translates to:
  /// **'Associer ce téléphone ?'**
  String get pairConfirmTitle;

  /// No description provided for @pairFrom.
  ///
  /// In fr, this message translates to:
  /// **'Ordinateur'**
  String get pairFrom;

  /// No description provided for @pairStore.
  ///
  /// In fr, this message translates to:
  /// **'Réglages gardés dans'**
  String get pairStore;

  /// No description provided for @pairAlerts.
  ///
  /// In fr, this message translates to:
  /// **'Alertes'**
  String get pairAlerts;

  /// No description provided for @pairAlertsOn.
  ///
  /// In fr, this message translates to:
  /// **'Oui, par {server}'**
  String pairAlertsOn(String server);

  /// No description provided for @pairAlertsOff.
  ///
  /// In fr, this message translates to:
  /// **'Désactivées sur l\'ordinateur'**
  String get pairAlertsOff;

  /// No description provided for @pairKey.
  ///
  /// In fr, this message translates to:
  /// **'Clé'**
  String get pairKey;

  /// No description provided for @pairConfirm.
  ///
  /// In fr, this message translates to:
  /// **'Associer'**
  String get pairConfirm;

  /// No description provided for @cancel.
  ///
  /// In fr, this message translates to:
  /// **'Annuler'**
  String get cancel;

  /// No description provided for @pairSecretWarning.
  ///
  /// In fr, this message translates to:
  /// **'Ce code donne accès à vos réglages et à vos mots de passe : ne le montrez à personne.'**
  String get pairSecretWarning;

  /// No description provided for @pairWorking.
  ///
  /// In fr, this message translates to:
  /// **'Association et première synchronisation…'**
  String get pairWorking;

  /// No description provided for @pairSyncFailed.
  ///
  /// In fr, this message translates to:
  /// **'Téléphone associé, mais la première synchronisation a échoué : {error}'**
  String pairSyncFailed(String error);

  /// No description provided for @scanTitle.
  ///
  /// In fr, this message translates to:
  /// **'Scanner le QR code'**
  String get scanTitle;

  /// No description provided for @scanHint.
  ///
  /// In fr, this message translates to:
  /// **'Visez le QR code affiché par Farfile sur l\'ordinateur.'**
  String get scanHint;

  /// No description provided for @scanNotACode.
  ///
  /// In fr, this message translates to:
  /// **'Ce QR code n\'est pas un code d\'association de Farfile.'**
  String get scanNotACode;

  /// No description provided for @scanNoCamera.
  ///
  /// In fr, this message translates to:
  /// **'Caméra indisponible : {error}'**
  String scanNoCamera(String error);

  /// No description provided for @tabAlerts.
  ///
  /// In fr, this message translates to:
  /// **'Alertes'**
  String get tabAlerts;

  /// No description provided for @tabServers.
  ///
  /// In fr, this message translates to:
  /// **'Serveurs'**
  String get tabServers;

  /// No description provided for @tabConnections.
  ///
  /// In fr, this message translates to:
  /// **'Connexions'**
  String get tabConnections;

  /// No description provided for @settings.
  ///
  /// In fr, this message translates to:
  /// **'Réglages'**
  String get settings;

  /// No description provided for @alertsEmpty.
  ///
  /// In fr, this message translates to:
  /// **'Aucune alerte reçue'**
  String get alertsEmpty;

  /// No description provided for @alertsEmptyHint.
  ///
  /// In fr, this message translates to:
  /// **'Les alertes de vos serveurs surveillés arriveront ici. Tirez vers le bas pour vérifier.'**
  String get alertsEmptyHint;

  /// No description provided for @alertsOff.
  ///
  /// In fr, this message translates to:
  /// **'Les alertes sont désactivées dans cette association : activez-les sur l\'ordinateur, puis associez de nouveau ce téléphone.'**
  String get alertsOff;

  /// No description provided for @levelCritical.
  ///
  /// In fr, this message translates to:
  /// **'Critique'**
  String get levelCritical;

  /// No description provided for @levelWarning.
  ///
  /// In fr, this message translates to:
  /// **'Attention'**
  String get levelWarning;

  /// No description provided for @levelOk.
  ///
  /// In fr, this message translates to:
  /// **'Rétabli'**
  String get levelOk;

  /// No description provided for @levelInfo.
  ///
  /// In fr, this message translates to:
  /// **'Info'**
  String get levelInfo;

  /// No description provided for @alertFrom.
  ///
  /// In fr, this message translates to:
  /// **'Vu par {from}'**
  String alertFrom(String from);

  /// No description provided for @alertFromServer.
  ///
  /// In fr, this message translates to:
  /// **'Vu par le serveur lui-même'**
  String get alertFromServer;

  /// No description provided for @refreshFailed.
  ///
  /// In fr, this message translates to:
  /// **'Vérification impossible : {error}'**
  String refreshFailed(String error);

  /// No description provided for @serversEmpty.
  ///
  /// In fr, this message translates to:
  /// **'Aucun serveur surveillé'**
  String get serversEmpty;

  /// No description provided for @serversEmptyHint.
  ///
  /// In fr, this message translates to:
  /// **'Ajoutez des serveurs au tableau de bord de Farfile sur l\'ordinateur : ils apparaîtront ici après la synchronisation.'**
  String get serversEmptyHint;

  /// No description provided for @stateOk.
  ///
  /// In fr, this message translates to:
  /// **'OK'**
  String get stateOk;

  /// No description provided for @stateUnknown.
  ///
  /// In fr, this message translates to:
  /// **'Aucune alerte reçue'**
  String get stateUnknown;

  /// No description provided for @serverAlertsTitle.
  ///
  /// In fr, this message translates to:
  /// **'Alertes de {server}'**
  String serverAlertsTitle(String server);

  /// No description provided for @serverNoAlerts.
  ///
  /// In fr, this message translates to:
  /// **'Aucune alerte reçue pour ce serveur.'**
  String get serverNoAlerts;

  /// No description provided for @connectionsEmpty.
  ///
  /// In fr, this message translates to:
  /// **'Aucune connexion synchronisée'**
  String get connectionsEmpty;

  /// No description provided for @connectionsEmptyHint.
  ///
  /// In fr, this message translates to:
  /// **'Les connexions enregistrées sur l\'ordinateur apparaîtront ici après la synchronisation.'**
  String get connectionsEmptyHint;

  /// No description provided for @connectionsSearch.
  ///
  /// In fr, this message translates to:
  /// **'Rechercher'**
  String get connectionsSearch;

  /// No description provided for @connectionsNoMatch.
  ///
  /// In fr, this message translates to:
  /// **'Aucune connexion ne correspond.'**
  String get connectionsNoMatch;

  /// No description provided for @noFolder.
  ///
  /// In fr, this message translates to:
  /// **'Sans dossier'**
  String get noFolder;

  /// No description provided for @favorite.
  ///
  /// In fr, this message translates to:
  /// **'Favori'**
  String get favorite;

  /// No description provided for @detailProtocol.
  ///
  /// In fr, this message translates to:
  /// **'Protocole'**
  String get detailProtocol;

  /// No description provided for @detailEndpoint.
  ///
  /// In fr, this message translates to:
  /// **'Point d\'accès'**
  String get detailEndpoint;

  /// No description provided for @detailHost.
  ///
  /// In fr, this message translates to:
  /// **'Hôte'**
  String get detailHost;

  /// No description provided for @detailPort.
  ///
  /// In fr, this message translates to:
  /// **'Port'**
  String get detailPort;

  /// No description provided for @detailAccessKey.
  ///
  /// In fr, this message translates to:
  /// **'Clé d\'accès'**
  String get detailAccessKey;

  /// No description provided for @detailUser.
  ///
  /// In fr, this message translates to:
  /// **'Utilisateur'**
  String get detailUser;

  /// No description provided for @detailRegion.
  ///
  /// In fr, this message translates to:
  /// **'Région'**
  String get detailRegion;

  /// No description provided for @detailPath.
  ///
  /// In fr, this message translates to:
  /// **'Dossier de départ'**
  String get detailPath;

  /// No description provided for @detailFolder.
  ///
  /// In fr, this message translates to:
  /// **'Dossier'**
  String get detailFolder;

  /// No description provided for @detailTags.
  ///
  /// In fr, this message translates to:
  /// **'Étiquettes'**
  String get detailTags;

  /// No description provided for @detailSecret.
  ///
  /// In fr, this message translates to:
  /// **'Mot de passe ou clé secrète'**
  String get detailSecret;

  /// No description provided for @secretSynced.
  ///
  /// In fr, this message translates to:
  /// **'Synchronisé, gardé chiffré sur ce téléphone'**
  String get secretSynced;

  /// No description provided for @secretNotSynced.
  ///
  /// In fr, this message translates to:
  /// **'Non synchronisé'**
  String get secretNotSynced;

  /// No description provided for @detailWatched.
  ///
  /// In fr, this message translates to:
  /// **'Surveillé sur le tableau de bord'**
  String get detailWatched;

  /// No description provided for @yes.
  ///
  /// In fr, this message translates to:
  /// **'Oui'**
  String get yes;

  /// No description provided for @no.
  ///
  /// In fr, this message translates to:
  /// **'Non'**
  String get no;

  /// No description provided for @copy.
  ///
  /// In fr, this message translates to:
  /// **'Copier'**
  String get copy;

  /// No description provided for @copied.
  ///
  /// In fr, this message translates to:
  /// **'Copié'**
  String get copied;

  /// No description provided for @defaultPort.
  ///
  /// In fr, this message translates to:
  /// **'par défaut'**
  String get defaultPort;

  /// No description provided for @settingsPairing.
  ///
  /// In fr, this message translates to:
  /// **'Association'**
  String get settingsPairing;

  /// No description provided for @settingsSync.
  ///
  /// In fr, this message translates to:
  /// **'Synchronisation'**
  String get settingsSync;

  /// No description provided for @syncNever.
  ///
  /// In fr, this message translates to:
  /// **'Jamais synchronisé'**
  String get syncNever;

  /// No description provided for @syncLast.
  ///
  /// In fr, this message translates to:
  /// **'Dernière synchronisation {when}'**
  String syncLast(String when);

  /// No description provided for @syncChanged.
  ///
  /// In fr, this message translates to:
  /// **'{count, plural, =0{Rien de nouveau} =1{1 changement reçu} other{{count} changements reçus}}'**
  String syncChanged(int count);

  /// No description provided for @syncFailed.
  ///
  /// In fr, this message translates to:
  /// **'Échec : {error}'**
  String syncFailed(String error);

  /// No description provided for @syncNow.
  ///
  /// In fr, this message translates to:
  /// **'Synchroniser maintenant'**
  String get syncNow;

  /// No description provided for @syncing.
  ///
  /// In fr, this message translates to:
  /// **'Synchronisation…'**
  String get syncing;

  /// No description provided for @settingsDevices.
  ///
  /// In fr, this message translates to:
  /// **'Appareils associés'**
  String get settingsDevices;

  /// No description provided for @thisDevice.
  ///
  /// In fr, this message translates to:
  /// **'Ce téléphone'**
  String get thisDevice;

  /// No description provided for @deviceSeen.
  ///
  /// In fr, this message translates to:
  /// **'Vu {when}'**
  String deviceSeen(String when);

  /// No description provided for @settingsAlerts.
  ///
  /// In fr, this message translates to:
  /// **'Alertes'**
  String get settingsAlerts;

  /// No description provided for @backgroundAlerts.
  ///
  /// In fr, this message translates to:
  /// **'Recevoir les alertes en arrière-plan'**
  String get backgroundAlerts;

  /// No description provided for @backgroundAlertsAndroid.
  ///
  /// In fr, this message translates to:
  /// **'Garde une connexion au serveur d\'alertes, signalée par une notification permanente.'**
  String get backgroundAlertsAndroid;

  /// No description provided for @backgroundAlertsIos.
  ///
  /// In fr, this message translates to:
  /// **'iOS vérifie de temps en temps, quand il le décide ; les alertes arrivent en direct quand l\'app est ouverte.'**
  String get backgroundAlertsIos;

  /// No description provided for @alertsServer.
  ///
  /// In fr, this message translates to:
  /// **'Serveur d\'alertes'**
  String get alertsServer;

  /// No description provided for @sendTest.
  ///
  /// In fr, this message translates to:
  /// **'Envoyer une alerte de test'**
  String get sendTest;

  /// No description provided for @testTitle.
  ///
  /// In fr, this message translates to:
  /// **'Alerte de test'**
  String get testTitle;

  /// No description provided for @testBody.
  ///
  /// In fr, this message translates to:
  /// **'Si vous lisez ceci, les alertes arrivent sur {device}.'**
  String testBody(String device);

  /// No description provided for @testSent.
  ///
  /// In fr, this message translates to:
  /// **'Alerte de test envoyée'**
  String get testSent;

  /// No description provided for @testFailed.
  ///
  /// In fr, this message translates to:
  /// **'Envoi impossible : {error}'**
  String testFailed(String error);

  /// No description provided for @notificationsDenied.
  ///
  /// In fr, this message translates to:
  /// **'Les notifications de Farfile sont désactivées : autorisez-les dans les réglages du système pour recevoir les alertes.'**
  String get notificationsDenied;

  /// No description provided for @unpair.
  ///
  /// In fr, this message translates to:
  /// **'Dissocier ce téléphone'**
  String get unpair;

  /// No description provided for @unpairConfirmTitle.
  ///
  /// In fr, this message translates to:
  /// **'Dissocier ce téléphone ?'**
  String get unpairConfirmTitle;

  /// No description provided for @unpairConfirmBody.
  ///
  /// In fr, this message translates to:
  /// **'Les connexions, mots de passe et alertes gardés sur ce téléphone seront effacés. Rien ne change sur l\'ordinateur ni dans le stockage synchronisé.'**
  String get unpairConfirmBody;

  /// No description provided for @unpairConfirm.
  ///
  /// In fr, this message translates to:
  /// **'Dissocier'**
  String get unpairConfirm;

  /// No description provided for @serviceTitle.
  ///
  /// In fr, this message translates to:
  /// **'Farfile surveille vos serveurs'**
  String get serviceTitle;

  /// No description provided for @serviceText.
  ///
  /// In fr, this message translates to:
  /// **'Connecté au serveur d\'alertes'**
  String get serviceText;

  /// No description provided for @channelCritical.
  ///
  /// In fr, this message translates to:
  /// **'Alertes critiques'**
  String get channelCritical;

  /// No description provided for @channelWarning.
  ///
  /// In fr, this message translates to:
  /// **'Alertes'**
  String get channelWarning;

  /// No description provided for @channelInfo.
  ///
  /// In fr, this message translates to:
  /// **'Retours à la normale et informations'**
  String get channelInfo;

  /// No description provided for @timeJustNow.
  ///
  /// In fr, this message translates to:
  /// **'à l\'instant'**
  String get timeJustNow;

  /// No description provided for @timeMinutes.
  ///
  /// In fr, this message translates to:
  /// **'il y a {count} min'**
  String timeMinutes(int count);

  /// No description provided for @timeHours.
  ///
  /// In fr, this message translates to:
  /// **'il y a {count} h'**
  String timeHours(int count);

  /// No description provided for @timeDays.
  ///
  /// In fr, this message translates to:
  /// **'{count, plural, =1{hier} other{il y a {count} jours}}'**
  String timeDays(int count);

  /// No description provided for @figureCpu.
  ///
  /// In fr, this message translates to:
  /// **'Processeur'**
  String get figureCpu;

  /// No description provided for @figureMemory.
  ///
  /// In fr, this message translates to:
  /// **'Mémoire'**
  String get figureMemory;

  /// No description provided for @figureSwap.
  ///
  /// In fr, this message translates to:
  /// **'Swap'**
  String get figureSwap;

  /// No description provided for @figureDisk.
  ///
  /// In fr, this message translates to:
  /// **'Disque {mount}'**
  String figureDisk(String mount);

  /// No description provided for @figureLoad.
  ///
  /// In fr, this message translates to:
  /// **'Charge'**
  String get figureLoad;

  /// No description provided for @figureLoadAverages.
  ///
  /// In fr, this message translates to:
  /// **'Charge 1, 5, 15 min'**
  String get figureLoadAverages;

  /// No description provided for @figureUptime.
  ///
  /// In fr, this message translates to:
  /// **'Allumé depuis'**
  String get figureUptime;

  /// No description provided for @figureNetwork.
  ///
  /// In fr, this message translates to:
  /// **'Réseau'**
  String get figureNetwork;

  /// No description provided for @figureSystem.
  ///
  /// In fr, this message translates to:
  /// **'Système'**
  String get figureSystem;

  /// No description provided for @figureHost.
  ///
  /// In fr, this message translates to:
  /// **'Nom de la machine'**
  String get figureHost;

  /// No description provided for @figureCores.
  ///
  /// In fr, this message translates to:
  /// **'Cœurs'**
  String get figureCores;

  /// No description provided for @valuePercent.
  ///
  /// In fr, this message translates to:
  /// **'{value} %'**
  String valuePercent(String value);

  /// No description provided for @valueOf.
  ///
  /// In fr, this message translates to:
  /// **'{used} sur {total}'**
  String valueOf(String used, String total);

  /// No description provided for @valueLoadPerCore.
  ///
  /// In fr, this message translates to:
  /// **'{value} par cœur'**
  String valueLoadPerCore(String value);

  /// No description provided for @valueLoadAverages.
  ///
  /// In fr, this message translates to:
  /// **'{one} · {five} · {fifteen}'**
  String valueLoadAverages(String one, String five, String fifteen);

  /// No description provided for @valueRates.
  ///
  /// In fr, this message translates to:
  /// **'↓ {received}/s · ↑ {sent}/s'**
  String valueRates(String received, String sent);

  /// No description provided for @uptimeDays.
  ///
  /// In fr, this message translates to:
  /// **'{days} j {hours} h'**
  String uptimeDays(String days, String hours);

  /// No description provided for @uptimeHours.
  ///
  /// In fr, this message translates to:
  /// **'{hours} h {minutes} min'**
  String uptimeHours(String hours, String minutes);

  /// No description provided for @uptimeMinutes.
  ///
  /// In fr, this message translates to:
  /// **'{minutes} min'**
  String uptimeMinutes(String minutes);

  /// No description provided for @unitB.
  ///
  /// In fr, this message translates to:
  /// **'{value} o'**
  String unitB(String value);

  /// No description provided for @unitKB.
  ///
  /// In fr, this message translates to:
  /// **'{value} Ko'**
  String unitKB(String value);

  /// No description provided for @unitMB.
  ///
  /// In fr, this message translates to:
  /// **'{value} Mo'**
  String unitMB(String value);

  /// No description provided for @unitGB.
  ///
  /// In fr, this message translates to:
  /// **'{value} Go'**
  String unitGB(String value);

  /// No description provided for @unitTB.
  ///
  /// In fr, this message translates to:
  /// **'{value} To'**
  String unitTB(String value);

  /// No description provided for @figureNotWatched.
  ///
  /// In fr, this message translates to:
  /// **'sans seuil'**
  String get figureNotWatched;

  /// No description provided for @readingConnecting.
  ///
  /// In fr, this message translates to:
  /// **'Connexion…'**
  String get readingConnecting;

  /// No description provided for @readUnreachable.
  ///
  /// In fr, this message translates to:
  /// **'Serveur injoignable'**
  String get readUnreachable;

  /// No description provided for @readLogin.
  ///
  /// In fr, this message translates to:
  /// **'Connexion refusée : mot de passe ou clé incorrects'**
  String get readLogin;

  /// No description provided for @readHostKey.
  ///
  /// In fr, this message translates to:
  /// **'La clé du serveur a changé'**
  String get readHostKey;

  /// No description provided for @readHostKeyAction.
  ///
  /// In fr, this message translates to:
  /// **'Vérifier…'**
  String get readHostKeyAction;

  /// No description provided for @readJump.
  ///
  /// In fr, this message translates to:
  /// **'Passe par un serveur de rebond : pas encore possible depuis le téléphone'**
  String get readJump;

  /// No description provided for @readAgent.
  ///
  /// In fr, this message translates to:
  /// **'Se connecte avec l\'agent SSH de l\'ordinateur : impossible depuis le téléphone'**
  String get readAgent;

  /// No description provided for @readNoCredentials.
  ///
  /// In fr, this message translates to:
  /// **'Ni mot de passe ni clé synchronisés pour ce serveur'**
  String get readNoCredentials;

  /// No description provided for @readNotSsh.
  ///
  /// In fr, this message translates to:
  /// **'Ce n\'est pas une connexion SSH'**
  String get readNotSsh;

  /// No description provided for @readMissing.
  ///
  /// In fr, this message translates to:
  /// **'Connexion introuvable : synchronisez ce téléphone'**
  String get readMissing;

  /// No description provided for @readOther.
  ///
  /// In fr, this message translates to:
  /// **'Lecture impossible : {error}'**
  String readOther(String error);

  /// No description provided for @readUnsupported.
  ///
  /// In fr, this message translates to:
  /// **'Système non pris en charge : le tableau de bord lit les serveurs Linux ({system})'**
  String readUnsupported(String system);

  /// No description provided for @hostKeyTitle.
  ///
  /// In fr, this message translates to:
  /// **'La clé du serveur a changé'**
  String get hostKeyTitle;

  /// No description provided for @hostKeyBody.
  ///
  /// In fr, this message translates to:
  /// **'Le serveur présente une autre clé que celle connue. C\'est normal s\'il a été réinstallé ; sinon, quelqu\'un pourrait se faire passer pour lui. Comparez avec la clé du serveur avant de lui faire confiance.'**
  String get hostKeyBody;

  /// No description provided for @hostKeyKnown.
  ///
  /// In fr, this message translates to:
  /// **'Clé connue'**
  String get hostKeyKnown;

  /// No description provided for @hostKeySeen.
  ///
  /// In fr, this message translates to:
  /// **'Clé présentée'**
  String get hostKeySeen;

  /// No description provided for @hostKeyTrust.
  ///
  /// In fr, this message translates to:
  /// **'Faire confiance à la nouvelle clé'**
  String get hostKeyTrust;

  /// No description provided for @detailDisks.
  ///
  /// In fr, this message translates to:
  /// **'Disques'**
  String get detailDisks;

  /// No description provided for @detailLastAlerts.
  ///
  /// In fr, this message translates to:
  /// **'Dernières alertes'**
  String get detailLastAlerts;

  /// No description provided for @detailNoReading.
  ///
  /// In fr, this message translates to:
  /// **'Pas encore de lecture'**
  String get detailNoReading;

  /// No description provided for @metricDisk.
  ///
  /// In fr, this message translates to:
  /// **'disque {mount}'**
  String metricDisk(String mount);

  /// No description provided for @metricMemory.
  ///
  /// In fr, this message translates to:
  /// **'mémoire'**
  String get metricMemory;

  /// No description provided for @metricCpu.
  ///
  /// In fr, this message translates to:
  /// **'processeur'**
  String get metricCpu;

  /// No description provided for @metricSwap.
  ///
  /// In fr, this message translates to:
  /// **'swap'**
  String get metricSwap;

  /// No description provided for @metricLoad.
  ///
  /// In fr, this message translates to:
  /// **'charge'**
  String get metricLoad;

  /// No description provided for @alertAtPercent.
  ///
  /// In fr, this message translates to:
  /// **'{what} à {value} %'**
  String alertAtPercent(String what, String value);

  /// No description provided for @alertLoadPerCore.
  ///
  /// In fr, this message translates to:
  /// **'charge de {value} par cœur'**
  String alertLoadPerCore(String value);

  /// No description provided for @alertOffline.
  ///
  /// In fr, this message translates to:
  /// **'ne répond plus'**
  String get alertOffline;

  /// No description provided for @alertBack.
  ///
  /// In fr, this message translates to:
  /// **'{what} : retour à la normale'**
  String alertBack(String what);

  /// No description provided for @alertLimit.
  ///
  /// In fr, this message translates to:
  /// **'seuil : {limit}'**
  String alertLimit(String limit);

  /// No description provided for @rangeMinutes30.
  ///
  /// In fr, this message translates to:
  /// **'30 min'**
  String get rangeMinutes30;

  /// No description provided for @rangeHours6.
  ///
  /// In fr, this message translates to:
  /// **'6 h'**
  String get rangeHours6;

  /// No description provided for @rangeHours24.
  ///
  /// In fr, this message translates to:
  /// **'24 h'**
  String get rangeHours24;

  /// No description provided for @rangeDays7.
  ///
  /// In fr, this message translates to:
  /// **'7 j'**
  String get rangeDays7;

  /// No description provided for @chartLoadPerCore.
  ///
  /// In fr, this message translates to:
  /// **'Charge par cœur'**
  String get chartLoadPerCore;

  /// No description provided for @chartFullestDisk.
  ///
  /// In fr, this message translates to:
  /// **'Disque le plus plein'**
  String get chartFullestDisk;

  /// No description provided for @chartReceived.
  ///
  /// In fr, this message translates to:
  /// **'reçu'**
  String get chartReceived;

  /// No description provided for @chartSent.
  ///
  /// In fr, this message translates to:
  /// **'envoyé'**
  String get chartSent;

  /// No description provided for @chartThreshold.
  ///
  /// In fr, this message translates to:
  /// **'seuil {value}'**
  String chartThreshold(String value);

  /// No description provided for @chartNoData.
  ///
  /// In fr, this message translates to:
  /// **'Pas encore de mesure sur cette période'**
  String get chartNoData;

  /// No description provided for @chartLiveOnly.
  ///
  /// In fr, this message translates to:
  /// **'Ce serveur ne garde pas d\'historique hors connexion : les courbes se dessinent au fil des mesures du téléphone.'**
  String get chartLiveOnly;

  /// No description provided for @chartCardTrend.
  ///
  /// In fr, this message translates to:
  /// **'{figure} · 30 min'**
  String chartCardTrend(String figure);

  /// No description provided for @detailCharts.
  ///
  /// In fr, this message translates to:
  /// **'Courbes'**
  String get detailCharts;

  /// No description provided for @filesEmpty.
  ///
  /// In fr, this message translates to:
  /// **'Ce dossier est vide'**
  String get filesEmpty;

  /// No description provided for @filesSearch.
  ///
  /// In fr, this message translates to:
  /// **'Chercher dans ce dossier'**
  String get filesSearch;

  /// No description provided for @filesNoMatch.
  ///
  /// In fr, this message translates to:
  /// **'Rien ne correspond'**
  String get filesNoMatch;

  /// No description provided for @filesOpen.
  ///
  /// In fr, this message translates to:
  /// **'Ouvrir'**
  String get filesOpen;

  /// No description provided for @filesShare.
  ///
  /// In fr, this message translates to:
  /// **'Partager'**
  String get filesShare;

  /// No description provided for @filesDownload.
  ///
  /// In fr, this message translates to:
  /// **'Télécharger'**
  String get filesDownload;

  /// No description provided for @filesRename.
  ///
  /// In fr, this message translates to:
  /// **'Renommer'**
  String get filesRename;

  /// No description provided for @filesDelete.
  ///
  /// In fr, this message translates to:
  /// **'Supprimer'**
  String get filesDelete;

  /// No description provided for @filesCopyLink.
  ///
  /// In fr, this message translates to:
  /// **'Copier un lien de partage'**
  String get filesCopyLink;

  /// No description provided for @filesLinkCopied.
  ///
  /// In fr, this message translates to:
  /// **'Lien copié, valable 7 jours'**
  String get filesLinkCopied;

  /// No description provided for @filesUpload.
  ///
  /// In fr, this message translates to:
  /// **'Envoyer des fichiers'**
  String get filesUpload;

  /// No description provided for @filesNewFolder.
  ///
  /// In fr, this message translates to:
  /// **'Nouveau dossier'**
  String get filesNewFolder;

  /// No description provided for @filesName.
  ///
  /// In fr, this message translates to:
  /// **'Nom'**
  String get filesName;

  /// No description provided for @filesCreate.
  ///
  /// In fr, this message translates to:
  /// **'Créer'**
  String get filesCreate;

  /// No description provided for @filesDeleteTitle.
  ///
  /// In fr, this message translates to:
  /// **'Supprimer « {name} » ?'**
  String filesDeleteTitle(String name);

  /// No description provided for @filesDeleteFolderBody.
  ///
  /// In fr, this message translates to:
  /// **'Le dossier et tout ce qu\'il contient seront supprimés du serveur.'**
  String get filesDeleteFolderBody;

  /// No description provided for @filesDeleteFileBody.
  ///
  /// In fr, this message translates to:
  /// **'Le fichier sera supprimé du serveur.'**
  String get filesDeleteFileBody;

  /// No description provided for @filesTransfers.
  ///
  /// In fr, this message translates to:
  /// **'Transferts'**
  String get filesTransfers;

  /// No description provided for @filesTransfersEmpty.
  ///
  /// In fr, this message translates to:
  /// **'Aucun transfert'**
  String get filesTransfersEmpty;

  /// No description provided for @filesClearEnded.
  ///
  /// In fr, this message translates to:
  /// **'Effacer les terminés'**
  String get filesClearEnded;

  /// No description provided for @transferDone.
  ///
  /// In fr, this message translates to:
  /// **'Terminé'**
  String get transferDone;

  /// No description provided for @transferCancelled.
  ///
  /// In fr, this message translates to:
  /// **'Annulé'**
  String get transferCancelled;

  /// No description provided for @transferFailed.
  ///
  /// In fr, this message translates to:
  /// **'Échec : {error}'**
  String transferFailed(String error);

  /// No description provided for @filesDownloaded.
  ///
  /// In fr, this message translates to:
  /// **'« {name} » téléchargé'**
  String filesDownloaded(String name);

  /// No description provided for @filesUploaded.
  ///
  /// In fr, this message translates to:
  /// **'« {name} » envoyé'**
  String filesUploaded(String name);

  /// No description provided for @filesNotFound.
  ///
  /// In fr, this message translates to:
  /// **'Ce fichier ou dossier n\'existe plus'**
  String get filesNotFound;

  /// No description provided for @filesDenied.
  ///
  /// In fr, this message translates to:
  /// **'Le serveur refuse l\'accès à ce compte'**
  String get filesDenied;

  /// No description provided for @filesNotSupported.
  ///
  /// In fr, this message translates to:
  /// **'Cette connexion n\'est pas un serveur de fichiers'**
  String get filesNotSupported;

  /// No description provided for @filesOpenFailed.
  ///
  /// In fr, this message translates to:
  /// **'Aucune app ne sait ouvrir ce fichier'**
  String get filesOpenFailed;

  /// No description provided for @filesRoot.
  ///
  /// In fr, this message translates to:
  /// **'Racine'**
  String get filesRoot;

  /// No description provided for @filesBuckets.
  ///
  /// In fr, this message translates to:
  /// **'Buckets'**
  String get filesBuckets;

  /// No description provided for @filesDetails.
  ///
  /// In fr, this message translates to:
  /// **'Détails'**
  String get filesDetails;

  /// No description provided for @filesTerminal.
  ///
  /// In fr, this message translates to:
  /// **'Terminal'**
  String get filesTerminal;

  /// No description provided for @filesPreviewBinary.
  ///
  /// In fr, this message translates to:
  /// **'Ce fichier ne s\'affiche pas ici : ouvrez-le avec une autre app.'**
  String get filesPreviewBinary;

  /// No description provided for @terminalConnecting.
  ///
  /// In fr, this message translates to:
  /// **'Connexion…'**
  String get terminalConnecting;

  /// No description provided for @terminalEnded.
  ///
  /// In fr, this message translates to:
  /// **'Session terminée'**
  String get terminalEnded;

  /// No description provided for @terminalExited.
  ///
  /// In fr, this message translates to:
  /// **'Session terminée (code {status})'**
  String terminalExited(String status);

  /// No description provided for @terminalReconnect.
  ///
  /// In fr, this message translates to:
  /// **'Reconnecter'**
  String get terminalReconnect;

  /// No description provided for @terminalNew.
  ///
  /// In fr, this message translates to:
  /// **'Nouveau terminal'**
  String get terminalNew;

  /// No description provided for @terminalCopy.
  ///
  /// In fr, this message translates to:
  /// **'Copier la sélection'**
  String get terminalCopy;

  /// No description provided for @terminalPaste.
  ///
  /// In fr, this message translates to:
  /// **'Coller'**
  String get terminalPaste;

  /// No description provided for @terminalClose.
  ///
  /// In fr, this message translates to:
  /// **'Fermer le terminal'**
  String get terminalClose;

  /// No description provided for @terminalBigger.
  ///
  /// In fr, this message translates to:
  /// **'Agrandir le texte'**
  String get terminalBigger;

  /// No description provided for @terminalSmaller.
  ///
  /// In fr, this message translates to:
  /// **'Réduire le texte'**
  String get terminalSmaller;

  /// No description provided for @terminalSessions.
  ///
  /// In fr, this message translates to:
  /// **'Terminaux ouverts'**
  String get terminalSessions;

  /// No description provided for @close.
  ///
  /// In fr, this message translates to:
  /// **'Fermer'**
  String get close;

  /// No description provided for @ok.
  ///
  /// In fr, this message translates to:
  /// **'OK'**
  String get ok;

  /// No description provided for @dbSearch.
  ///
  /// In fr, this message translates to:
  /// **'Chercher'**
  String get dbSearch;

  /// No description provided for @dbThroughSsh.
  ///
  /// In fr, this message translates to:
  /// **'Par SSH'**
  String get dbThroughSsh;

  /// No description provided for @dbNothing.
  ///
  /// In fr, this message translates to:
  /// **'Rien ici'**
  String get dbNothing;

  /// No description provided for @dbConsole.
  ///
  /// In fr, this message translates to:
  /// **'Console'**
  String get dbConsole;

  /// No description provided for @dbUsers.
  ///
  /// In fr, this message translates to:
  /// **'Utilisateurs'**
  String get dbUsers;

  /// No description provided for @dbCreateDatabase.
  ///
  /// In fr, this message translates to:
  /// **'Nouvelle base'**
  String get dbCreateDatabase;

  /// No description provided for @dbName.
  ///
  /// In fr, this message translates to:
  /// **'Nom'**
  String get dbName;

  /// No description provided for @dbFirstCollection.
  ///
  /// In fr, this message translates to:
  /// **'Première collection'**
  String get dbFirstCollection;

  /// No description provided for @dbDrop.
  ///
  /// In fr, this message translates to:
  /// **'Supprimer'**
  String get dbDrop;

  /// No description provided for @dbDropDatabaseConfirm.
  ///
  /// In fr, this message translates to:
  /// **'Supprimer la base « {name} » et tout ce qu\'elle contient ? C\'est définitif.'**
  String dbDropDatabaseConfirm(String name);

  /// No description provided for @dbCreateCollection.
  ///
  /// In fr, this message translates to:
  /// **'Nouvelle collection'**
  String get dbCreateCollection;

  /// No description provided for @dbCreateTable.
  ///
  /// In fr, this message translates to:
  /// **'Nouvelle table'**
  String get dbCreateTable;

  /// No description provided for @dbRenameTable.
  ///
  /// In fr, this message translates to:
  /// **'Renommer'**
  String get dbRenameTable;

  /// No description provided for @dbTruncateTable.
  ///
  /// In fr, this message translates to:
  /// **'Vider'**
  String get dbTruncateTable;

  /// No description provided for @dbDropTable.
  ///
  /// In fr, this message translates to:
  /// **'Supprimer la table'**
  String get dbDropTable;

  /// No description provided for @dbNewName.
  ///
  /// In fr, this message translates to:
  /// **'Nouveau nom'**
  String get dbNewName;

  /// No description provided for @dbTruncateConfirm.
  ///
  /// In fr, this message translates to:
  /// **'Vider « {name} » ? Toutes ses lignes seront supprimées, la table reste.'**
  String dbTruncateConfirm(String name);

  /// No description provided for @dbDropTableConfirm.
  ///
  /// In fr, this message translates to:
  /// **'Supprimer « {name} » et toutes ses données ? C\'est définitif.'**
  String dbDropTableConfirm(String name);

  /// No description provided for @dbView.
  ///
  /// In fr, this message translates to:
  /// **'vue'**
  String get dbView;

  /// No description provided for @dbData.
  ///
  /// In fr, this message translates to:
  /// **'Données'**
  String get dbData;

  /// No description provided for @dbStructure.
  ///
  /// In fr, this message translates to:
  /// **'Structure'**
  String get dbStructure;

  /// No description provided for @dbDocuments.
  ///
  /// In fr, this message translates to:
  /// **'Documents'**
  String get dbDocuments;

  /// No description provided for @dbIndexes.
  ///
  /// In fr, this message translates to:
  /// **'Index'**
  String get dbIndexes;

  /// No description provided for @dbNoPrimaryKey.
  ///
  /// In fr, this message translates to:
  /// **'Cette table n\'a pas de clé primaire : ses lignes ne peuvent pas être modifiées d\'ici.'**
  String get dbNoPrimaryKey;

  /// No description provided for @dbAddRow.
  ///
  /// In fr, this message translates to:
  /// **'Ajouter une ligne'**
  String get dbAddRow;

  /// No description provided for @dbReview.
  ///
  /// In fr, this message translates to:
  /// **'Vérifier'**
  String get dbReview;

  /// No description provided for @dbOrderByKey.
  ///
  /// In fr, this message translates to:
  /// **'Par clé primaire'**
  String get dbOrderByKey;

  /// No description provided for @dbSort.
  ///
  /// In fr, this message translates to:
  /// **'Tri'**
  String get dbSort;

  /// No description provided for @dbRefresh.
  ///
  /// In fr, this message translates to:
  /// **'Actualiser'**
  String get dbRefresh;

  /// No description provided for @dbNoRows.
  ///
  /// In fr, this message translates to:
  /// **'Aucune ligne'**
  String get dbNoRows;

  /// No description provided for @dbPrevious.
  ///
  /// In fr, this message translates to:
  /// **'Précédents'**
  String get dbPrevious;

  /// No description provided for @dbNext.
  ///
  /// In fr, this message translates to:
  /// **'Suivants'**
  String get dbNext;

  /// No description provided for @dbNewRow.
  ///
  /// In fr, this message translates to:
  /// **'Nouvelle ligne'**
  String get dbNewRow;

  /// No description provided for @dbEditRow.
  ///
  /// In fr, this message translates to:
  /// **'Modifier la ligne'**
  String get dbEditRow;

  /// No description provided for @dbDeleteRow.
  ///
  /// In fr, this message translates to:
  /// **'Supprimer la ligne'**
  String get dbDeleteRow;

  /// No description provided for @dbKeep.
  ///
  /// In fr, this message translates to:
  /// **'Garder'**
  String get dbKeep;

  /// No description provided for @dbValue.
  ///
  /// In fr, this message translates to:
  /// **'Valeur'**
  String get dbValue;

  /// No description provided for @dbDefault.
  ///
  /// In fr, this message translates to:
  /// **'Par défaut'**
  String get dbDefault;

  /// No description provided for @dbAddDocument.
  ///
  /// In fr, this message translates to:
  /// **'Ajouter un document'**
  String get dbAddDocument;

  /// No description provided for @dbFilter.
  ///
  /// In fr, this message translates to:
  /// **'Filtre'**
  String get dbFilter;

  /// No description provided for @dbNoDocuments.
  ///
  /// In fr, this message translates to:
  /// **'Aucun document'**
  String get dbNoDocuments;

  /// No description provided for @dbNewDocument.
  ///
  /// In fr, this message translates to:
  /// **'Nouveau document'**
  String get dbNewDocument;

  /// No description provided for @dbEditDocument.
  ///
  /// In fr, this message translates to:
  /// **'Modifier le document'**
  String get dbEditDocument;

  /// No description provided for @dbDeleteDocument.
  ///
  /// In fr, this message translates to:
  /// **'Supprimer le document'**
  String get dbDeleteDocument;

  /// No description provided for @dbEditColumnAction.
  ///
  /// In fr, this message translates to:
  /// **'Modifier'**
  String get dbEditColumnAction;

  /// No description provided for @dbRenameColumn.
  ///
  /// In fr, this message translates to:
  /// **'Renommer la colonne'**
  String get dbRenameColumn;

  /// No description provided for @dbDropColumn.
  ///
  /// In fr, this message translates to:
  /// **'Supprimer la colonne'**
  String get dbDropColumn;

  /// No description provided for @dbDropColumnConfirm.
  ///
  /// In fr, this message translates to:
  /// **'Supprimer la colonne « {name} » et ses valeurs ?'**
  String dbDropColumnConfirm(String name);

  /// No description provided for @dbPrimaryKey.
  ///
  /// In fr, this message translates to:
  /// **'Clé primaire'**
  String get dbPrimaryKey;

  /// No description provided for @dbPrimaryKeyAction.
  ///
  /// In fr, this message translates to:
  /// **'Clé primaire…'**
  String get dbPrimaryKeyAction;

  /// No description provided for @dbColumns.
  ///
  /// In fr, this message translates to:
  /// **'Colonnes'**
  String get dbColumns;

  /// No description provided for @dbAddColumn.
  ///
  /// In fr, this message translates to:
  /// **'Ajouter une colonne'**
  String get dbAddColumn;

  /// No description provided for @dbAutoIncrement.
  ///
  /// In fr, this message translates to:
  /// **'auto-incrément'**
  String get dbAutoIncrement;

  /// No description provided for @dbFields.
  ///
  /// In fr, this message translates to:
  /// **'Champs (échantillon)'**
  String get dbFields;

  /// No description provided for @dbAddIndex.
  ///
  /// In fr, this message translates to:
  /// **'Ajouter un index'**
  String get dbAddIndex;

  /// No description provided for @dbUnique.
  ///
  /// In fr, this message translates to:
  /// **'unique'**
  String get dbUnique;

  /// No description provided for @dbDropIndexConfirm.
  ///
  /// In fr, this message translates to:
  /// **'Supprimer l\'index « {name} » ?'**
  String dbDropIndexConfirm(String name);

  /// No description provided for @dbForeignKeys.
  ///
  /// In fr, this message translates to:
  /// **'Clés étrangères'**
  String get dbForeignKeys;

  /// No description provided for @dbAddForeignKey.
  ///
  /// In fr, this message translates to:
  /// **'Ajouter une clé étrangère'**
  String get dbAddForeignKey;

  /// No description provided for @dbDropForeignKeyConfirm.
  ///
  /// In fr, this message translates to:
  /// **'Supprimer la clé étrangère « {name} » ?'**
  String dbDropForeignKeyConfirm(String name);

  /// No description provided for @dbOptions.
  ///
  /// In fr, this message translates to:
  /// **'Options'**
  String get dbOptions;

  /// No description provided for @dbDefinition.
  ///
  /// In fr, this message translates to:
  /// **'Définition'**
  String get dbDefinition;

  /// No description provided for @dbColumnName.
  ///
  /// In fr, this message translates to:
  /// **'Nom de la colonne'**
  String get dbColumnName;

  /// No description provided for @dbColumnType.
  ///
  /// In fr, this message translates to:
  /// **'Type'**
  String get dbColumnType;

  /// No description provided for @dbColumnTypes.
  ///
  /// In fr, this message translates to:
  /// **'Types courants'**
  String get dbColumnTypes;

  /// No description provided for @dbColumnDefault.
  ///
  /// In fr, this message translates to:
  /// **'Valeur par défaut (SQL)'**
  String get dbColumnDefault;

  /// No description provided for @dbNullable.
  ///
  /// In fr, this message translates to:
  /// **'Peut être NULL'**
  String get dbNullable;

  /// No description provided for @dbRemove.
  ///
  /// In fr, this message translates to:
  /// **'Retirer'**
  String get dbRemove;

  /// No description provided for @dbTableNeedsColumns.
  ///
  /// In fr, this message translates to:
  /// **'Donnez un nom à la table et au moins une colonne.'**
  String get dbTableNeedsColumns;

  /// No description provided for @dbTableName.
  ///
  /// In fr, this message translates to:
  /// **'Nom de la table'**
  String get dbTableName;

  /// No description provided for @dbEditColumn.
  ///
  /// In fr, this message translates to:
  /// **'Modifier « {name} »'**
  String dbEditColumn(String name);

  /// No description provided for @dbIndexName.
  ///
  /// In fr, this message translates to:
  /// **'Nom de l\'index'**
  String get dbIndexName;

  /// No description provided for @dbIndexFields.
  ///
  /// In fr, this message translates to:
  /// **'Champs (-champ pour décroissant)'**
  String get dbIndexFields;

  /// No description provided for @dbIndexColumns.
  ///
  /// In fr, this message translates to:
  /// **'Colonnes'**
  String get dbIndexColumns;

  /// No description provided for @dbForeignKeyName.
  ///
  /// In fr, this message translates to:
  /// **'Nom de la clé'**
  String get dbForeignKeyName;

  /// No description provided for @dbReferencedTable.
  ///
  /// In fr, this message translates to:
  /// **'Table référencée'**
  String get dbReferencedTable;

  /// No description provided for @dbReferencedColumns.
  ///
  /// In fr, this message translates to:
  /// **'Colonnes référencées'**
  String get dbReferencedColumns;

  /// No description provided for @dbOnDelete.
  ///
  /// In fr, this message translates to:
  /// **'À la suppression'**
  String get dbOnDelete;

  /// No description provided for @dbServerDefault.
  ///
  /// In fr, this message translates to:
  /// **'Comportement du serveur'**
  String get dbServerDefault;

  /// No description provided for @dbChooseDatabase.
  ///
  /// In fr, this message translates to:
  /// **'Choisir une base'**
  String get dbChooseDatabase;

  /// No description provided for @dbHistory.
  ///
  /// In fr, this message translates to:
  /// **'Historique'**
  String get dbHistory;

  /// No description provided for @dbNoHistory.
  ///
  /// In fr, this message translates to:
  /// **'Aucune requête encore'**
  String get dbNoHistory;

  /// No description provided for @dbCancelQuery.
  ///
  /// In fr, this message translates to:
  /// **'Arrêter la requête'**
  String get dbCancelQuery;

  /// No description provided for @dbRun.
  ///
  /// In fr, this message translates to:
  /// **'Exécuter'**
  String get dbRun;

  /// No description provided for @dbShare.
  ///
  /// In fr, this message translates to:
  /// **'Partager'**
  String get dbShare;

  /// No description provided for @dbMoreRows.
  ///
  /// In fr, this message translates to:
  /// **'d\'autres lignes non lues'**
  String get dbMoreRows;

  /// No description provided for @dbCreateUser.
  ///
  /// In fr, this message translates to:
  /// **'Nouvel utilisateur'**
  String get dbCreateUser;

  /// No description provided for @dbUserName.
  ///
  /// In fr, this message translates to:
  /// **'Nom d\'utilisateur'**
  String get dbUserName;

  /// No description provided for @dbUserHost.
  ///
  /// In fr, this message translates to:
  /// **'Hôte'**
  String get dbUserHost;

  /// No description provided for @dbUserHostHint.
  ///
  /// In fr, this message translates to:
  /// **'% pour partout, localhost pour le serveur seul'**
  String get dbUserHostHint;

  /// No description provided for @dbAuthDatabase.
  ///
  /// In fr, this message translates to:
  /// **'Base d\'authentification'**
  String get dbAuthDatabase;

  /// No description provided for @dbPassword.
  ///
  /// In fr, this message translates to:
  /// **'Mot de passe'**
  String get dbPassword;

  /// No description provided for @dbChangePassword.
  ///
  /// In fr, this message translates to:
  /// **'Changer le mot de passe'**
  String get dbChangePassword;

  /// No description provided for @dbDropUser.
  ///
  /// In fr, this message translates to:
  /// **'Supprimer l\'utilisateur'**
  String get dbDropUser;

  /// No description provided for @dbDropUserConfirm.
  ///
  /// In fr, this message translates to:
  /// **'Supprimer l\'utilisateur « {name} » ?'**
  String dbDropUserConfirm(String name);

  /// No description provided for @dbGrant.
  ///
  /// In fr, this message translates to:
  /// **'Accorder'**
  String get dbGrant;

  /// No description provided for @dbRevoke.
  ///
  /// In fr, this message translates to:
  /// **'Retirer'**
  String get dbRevoke;

  /// No description provided for @dbRoles.
  ///
  /// In fr, this message translates to:
  /// **'Rôles'**
  String get dbRoles;

  /// No description provided for @dbPrivileges.
  ///
  /// In fr, this message translates to:
  /// **'Privilèges'**
  String get dbPrivileges;

  /// No description provided for @dbPrivilegesIn.
  ///
  /// In fr, this message translates to:
  /// **'Privilèges dans'**
  String get dbPrivilegesIn;

  /// No description provided for @dbGrantOn.
  ///
  /// In fr, this message translates to:
  /// **'Sur'**
  String get dbGrantOn;

  /// No description provided for @dbGrantGlobal.
  ///
  /// In fr, this message translates to:
  /// **'Tout le serveur'**
  String get dbGrantGlobal;

  /// No description provided for @dbGrantDatabase.
  ///
  /// In fr, this message translates to:
  /// **'Une base'**
  String get dbGrantDatabase;

  /// No description provided for @dbGrantSchema.
  ///
  /// In fr, this message translates to:
  /// **'Un schéma'**
  String get dbGrantSchema;

  /// No description provided for @dbGrantTable.
  ///
  /// In fr, this message translates to:
  /// **'Une table'**
  String get dbGrantTable;

  /// No description provided for @dbDatabase.
  ///
  /// In fr, this message translates to:
  /// **'Base'**
  String get dbDatabase;

  /// No description provided for @dbSchema.
  ///
  /// In fr, this message translates to:
  /// **'Schéma'**
  String get dbSchema;

  /// No description provided for @dbSuperuser.
  ///
  /// In fr, this message translates to:
  /// **'super-utilisateur'**
  String get dbSuperuser;

  /// No description provided for @dbNoLogin.
  ///
  /// In fr, this message translates to:
  /// **'sans connexion'**
  String get dbNoLogin;

  /// No description provided for @dbRetry.
  ///
  /// In fr, this message translates to:
  /// **'Réessayer'**
  String get dbRetry;

  /// No description provided for @dbApplied.
  ///
  /// In fr, this message translates to:
  /// **'Appliqué'**
  String get dbApplied;

  /// No description provided for @dbContinue.
  ///
  /// In fr, this message translates to:
  /// **'Continuer'**
  String get dbContinue;

  /// No description provided for @dbReviewTransaction.
  ///
  /// In fr, this message translates to:
  /// **'Ils s\'exécuteront ensemble : en cas d\'erreur, rien n\'est changé.'**
  String get dbReviewTransaction;

  /// No description provided for @dbReviewNoTransaction.
  ///
  /// In fr, this message translates to:
  /// **'Certains ne peuvent pas s\'annuler : ils s\'exécutent un par un.'**
  String get dbReviewNoTransaction;

  /// No description provided for @dbLogin.
  ///
  /// In fr, this message translates to:
  /// **'Identifiant ou mot de passe refusé par la base'**
  String get dbLogin;

  /// No description provided for @dbTls.
  ///
  /// In fr, this message translates to:
  /// **'Chiffrement impossible : {message}'**
  String dbTls(String message);

  /// No description provided for @dbHostKey.
  ///
  /// In fr, this message translates to:
  /// **'La clé du serveur SSH du tunnel a changé'**
  String get dbHostKey;

  /// No description provided for @dbSshLogin.
  ///
  /// In fr, this message translates to:
  /// **'Le serveur SSH du tunnel a refusé la connexion'**
  String get dbSshLogin;

  /// No description provided for @dbTunnel.
  ///
  /// In fr, this message translates to:
  /// **'Le serveur SSH n\'atteint pas la base : {message}'**
  String dbTunnel(String message);

  /// No description provided for @dbStatement.
  ///
  /// In fr, this message translates to:
  /// **'{message} ({code})'**
  String dbStatement(String message, String code);

  /// No description provided for @dbCancelled.
  ///
  /// In fr, this message translates to:
  /// **'Requête arrêtée'**
  String get dbCancelled;

  /// No description provided for @dbTunnelJump.
  ///
  /// In fr, this message translates to:
  /// **'La connexion SSH du tunnel passe par un rebond : pas encore possible depuis le téléphone'**
  String get dbTunnelJump;

  /// No description provided for @dbTunnelAgent.
  ///
  /// In fr, this message translates to:
  /// **'La connexion SSH du tunnel se connecte avec l\'agent SSH de l\'ordinateur : impossible depuis le téléphone'**
  String get dbTunnelAgent;

  /// No description provided for @dbTunnelNoCredentials.
  ///
  /// In fr, this message translates to:
  /// **'Ni mot de passe ni clé synchronisés pour la connexion SSH du tunnel'**
  String get dbTunnelNoCredentials;

  /// No description provided for @dbTunnelMissing.
  ///
  /// In fr, this message translates to:
  /// **'La connexion SSH du tunnel n\'est pas synchronisée sur ce téléphone'**
  String get dbTunnelMissing;

  /// No description provided for @dbTunnelNotSsh.
  ///
  /// In fr, this message translates to:
  /// **'Le tunnel doit passer par une connexion SSH'**
  String get dbTunnelNotSsh;

  /// No description provided for @dbReviewTitle.
  ///
  /// In fr, this message translates to:
  /// **'{count, plural, =1{1 instruction} other{{count} instructions}}'**
  String dbReviewTitle(int count);

  /// No description provided for @dbRows.
  ///
  /// In fr, this message translates to:
  /// **'{count, plural, =1{1 ligne} other{≈ {count} lignes}}'**
  String dbRows(int count);

  /// No description provided for @dbPending.
  ///
  /// In fr, this message translates to:
  /// **'{count, plural, =1{1 changement en attente} other{{count} changements en attente}}'**
  String dbPending(int count);

  /// No description provided for @dbPage.
  ///
  /// In fr, this message translates to:
  /// **'{from}–{to} {total}'**
  String dbPage(int from, int to, String total);

  /// No description provided for @dbAbout.
  ///
  /// In fr, this message translates to:
  /// **'sur ≈ {count}'**
  String dbAbout(int count);

  /// No description provided for @dbRowsShown.
  ///
  /// In fr, this message translates to:
  /// **'{count, plural, =1{1 ligne} other{{count} lignes}}'**
  String dbRowsShown(int count);

  /// No description provided for @dbDocumentsShown.
  ///
  /// In fr, this message translates to:
  /// **'{count, plural, =1{1 document} other{{count} documents}}'**
  String dbDocumentsShown(int count);

  /// No description provided for @dbAffected.
  ///
  /// In fr, this message translates to:
  /// **'{count, plural, =0{aucune ligne touchée} =1{1 ligne touchée} other{{count} lignes touchées}}'**
  String dbAffected(int count);

  /// No description provided for @dbDuration.
  ///
  /// In fr, this message translates to:
  /// **'{ms} ms'**
  String dbDuration(int ms);

  /// No description provided for @dbReviewOne.
  ///
  /// In fr, this message translates to:
  /// **'En cas d\'erreur, rien n\'est changé.'**
  String get dbReviewOne;

  /// No description provided for @dbReviewOneNoTransaction.
  ///
  /// In fr, this message translates to:
  /// **'Il prend effet aussitôt : il ne peut pas être annulé.'**
  String get dbReviewOneNoTransaction;

  /// No description provided for @dbShowAll.
  ///
  /// In fr, this message translates to:
  /// **'Tout afficher ({count})'**
  String dbShowAll(int count);
}

class _AppLocalizationsDelegate
    extends LocalizationsDelegate<AppLocalizations> {
  const _AppLocalizationsDelegate();

  @override
  Future<AppLocalizations> load(Locale locale) {
    return SynchronousFuture<AppLocalizations>(lookupAppLocalizations(locale));
  }

  @override
  bool isSupported(Locale locale) =>
      <String>['de', 'en', 'es', 'fr'].contains(locale.languageCode);

  @override
  bool shouldReload(_AppLocalizationsDelegate old) => false;
}

AppLocalizations lookupAppLocalizations(Locale locale) {
  // Lookup logic when only language code is specified.
  switch (locale.languageCode) {
    case 'de':
      return AppLocalizationsDe();
    case 'en':
      return AppLocalizationsEn();
    case 'es':
      return AppLocalizationsEs();
    case 'fr':
      return AppLocalizationsFr();
  }

  throw FlutterError(
    'AppLocalizations.delegate failed to load unsupported locale "$locale". This is likely '
    'an issue with the localizations generation tool. Please file an issue '
    'on GitHub with a reproducible sample app and the gen-l10n configuration '
    'that was used.',
  );
}
