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
