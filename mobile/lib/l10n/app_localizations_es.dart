// ignore: unused_import
import 'package:intl/intl.dart' as intl;
import 'app_localizations.dart';

// ignore_for_file: type=lint

/// The translations for Spanish Castilian (`es`).
class AppLocalizationsEs extends AppLocalizations {
  AppLocalizationsEs([String locale = 'es']) : super(locale);

  @override
  String get appTitle => 'Farfile';

  @override
  String get pairTitle => 'Vincular con un ordenador';

  @override
  String get pairIntro =>
      'En el ordenador, abra Farfile y luego «Sincronización y teléfono…» en el menú ⓘ al pie de la lista: aparece un código QR. Escanéelo para tener aquí sus conexiones y recibir las alertas de sus servidores.';

  @override
  String get pairScan => 'Escanear el código QR';

  @override
  String get pairPaste => 'Pegar un código';

  @override
  String get pairCodeLabel => 'Código de vinculación';

  @override
  String get pairRead => 'Leer el código';

  @override
  String pairInvalid(String error) {
    return 'Este código no es válido: $error';
  }

  @override
  String get pairConfirmTitle => '¿Vincular este teléfono?';

  @override
  String get pairFrom => 'Ordenador';

  @override
  String get pairStore => 'Ajustes guardados en';

  @override
  String get pairAlerts => 'Alertas';

  @override
  String pairAlertsOn(String server) {
    return 'Sí, a través de $server';
  }

  @override
  String get pairAlertsOff => 'Desactivadas en el ordenador';

  @override
  String get pairKey => 'Clave';

  @override
  String get pairConfirm => 'Vincular';

  @override
  String get cancel => 'Cancelar';

  @override
  String get pairSecretWarning =>
      'Este código abre sus ajustes y contraseñas: no se lo muestre a nadie.';

  @override
  String get pairWorking => 'Vinculación y primera sincronización…';

  @override
  String pairSyncFailed(String error) {
    return 'Teléfono vinculado, pero la primera sincronización ha fallado: $error';
  }

  @override
  String get scanTitle => 'Escanear el código QR';

  @override
  String get scanHint =>
      'Apunte al código QR que muestra Farfile en el ordenador.';

  @override
  String get scanNotACode =>
      'Este código QR no es un código de vinculación de Farfile.';

  @override
  String scanNoCamera(String error) {
    return 'Cámara no disponible: $error';
  }

  @override
  String get tabAlerts => 'Alertas';

  @override
  String get tabServers => 'Servidores';

  @override
  String get tabConnections => 'Conexiones';

  @override
  String get settings => 'Ajustes';

  @override
  String get alertsEmpty => 'No se ha recibido ninguna alerta';

  @override
  String get alertsEmptyHint =>
      'Las alertas de sus servidores vigilados llegarán aquí. Deslice hacia abajo para comprobar.';

  @override
  String get alertsOff =>
      'Las alertas están desactivadas en esta vinculación: actívelas en el ordenador y vuelva a vincular este teléfono.';

  @override
  String get levelCritical => 'Crítica';

  @override
  String get levelWarning => 'Atención';

  @override
  String get levelOk => 'Resuelta';

  @override
  String get levelInfo => 'Info';

  @override
  String alertFrom(String from) {
    return 'Vista por $from';
  }

  @override
  String get alertFromServer => 'Vista por el propio servidor';

  @override
  String refreshFailed(String error) {
    return 'No se pudo comprobar: $error';
  }

  @override
  String get serversEmpty => 'Ningún servidor vigilado';

  @override
  String get serversEmptyHint =>
      'Añada servidores al panel de Farfile en el ordenador: aparecerán aquí tras la sincronización.';

  @override
  String get stateOk => 'OK';

  @override
  String get stateUnknown => 'Ninguna alerta recibida';

  @override
  String serverAlertsTitle(String server) {
    return 'Alertas de $server';
  }

  @override
  String get serverNoAlerts =>
      'No se ha recibido ninguna alerta de este servidor.';

  @override
  String get connectionsEmpty => 'Ninguna conexión sincronizada';

  @override
  String get connectionsEmptyHint =>
      'Las conexiones guardadas en el ordenador aparecerán aquí tras la sincronización.';

  @override
  String get connectionsSearch => 'Buscar';

  @override
  String get connectionsNoMatch => 'Ninguna conexión coincide.';

  @override
  String get noFolder => 'Sin carpeta';

  @override
  String get favorite => 'Favorita';

  @override
  String get detailProtocol => 'Protocolo';

  @override
  String get detailEndpoint => 'Punto de acceso';

  @override
  String get detailHost => 'Host';

  @override
  String get detailPort => 'Puerto';

  @override
  String get detailAccessKey => 'Clave de acceso';

  @override
  String get detailUser => 'Usuario';

  @override
  String get detailRegion => 'Región';

  @override
  String get detailPath => 'Carpeta inicial';

  @override
  String get detailFolder => 'Carpeta';

  @override
  String get detailTags => 'Etiquetas';

  @override
  String get detailSecret => 'Contraseña o clave secreta';

  @override
  String get secretSynced => 'Sincronizada, guardada cifrada en este teléfono';

  @override
  String get secretNotSynced => 'No sincronizada';

  @override
  String get detailWatched => 'Vigilada en el panel';

  @override
  String get yes => 'Sí';

  @override
  String get no => 'No';

  @override
  String get copy => 'Copiar';

  @override
  String get copied => 'Copiado';

  @override
  String get defaultPort => 'predeterminado';

  @override
  String get settingsPairing => 'Vinculación';

  @override
  String get settingsSync => 'Sincronización';

  @override
  String get syncNever => 'Nunca sincronizado';

  @override
  String syncLast(String when) {
    return 'Última sincronización $when';
  }

  @override
  String syncChanged(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count cambios recibidos',
      one: '1 cambio recibido',
      zero: 'Nada nuevo',
    );
    return '$_temp0';
  }

  @override
  String syncFailed(String error) {
    return 'Error: $error';
  }

  @override
  String get syncNow => 'Sincronizar ahora';

  @override
  String get syncing => 'Sincronizando…';

  @override
  String get settingsDevices => 'Dispositivos vinculados';

  @override
  String get thisDevice => 'Este teléfono';

  @override
  String deviceSeen(String when) {
    return 'Visto $when';
  }

  @override
  String get settingsAlerts => 'Alertas';

  @override
  String get backgroundAlerts => 'Recibir alertas en segundo plano';

  @override
  String get backgroundAlertsAndroid =>
      'Mantiene una conexión con el servidor de alertas, indicada por una notificación permanente.';

  @override
  String get backgroundAlertsIos =>
      'iOS comprueba de vez en cuando, cuando lo decide; las alertas llegan al instante con la app abierta.';

  @override
  String get alertsServer => 'Servidor de alertas';

  @override
  String get sendTest => 'Enviar una alerta de prueba';

  @override
  String get testTitle => 'Alerta de prueba';

  @override
  String testBody(String device) {
    return 'Si lee esto, las alertas llegan a $device.';
  }

  @override
  String get testSent => 'Alerta de prueba enviada';

  @override
  String testFailed(String error) {
    return 'No se pudo enviar: $error';
  }

  @override
  String get notificationsDenied =>
      'Las notificaciones de Farfile están desactivadas: permítalas en los ajustes del sistema para recibir las alertas.';

  @override
  String get unpair => 'Desvincular este teléfono';

  @override
  String get unpairConfirmTitle => '¿Desvincular este teléfono?';

  @override
  String get unpairConfirmBody =>
      'Se borrarán las conexiones, contraseñas y alertas guardadas en este teléfono. Nada cambia en el ordenador ni en el almacenamiento sincronizado.';

  @override
  String get unpairConfirm => 'Desvincular';

  @override
  String get serviceTitle => 'Farfile vigila sus servidores';

  @override
  String get serviceText => 'Conectado al servidor de alertas';

  @override
  String get channelCritical => 'Alertas críticas';

  @override
  String get channelWarning => 'Alertas';

  @override
  String get channelInfo => 'Recuperaciones e información';

  @override
  String get timeJustNow => 'ahora mismo';

  @override
  String timeMinutes(int count) {
    return 'hace $count min';
  }

  @override
  String timeHours(int count) {
    return 'hace $count h';
  }

  @override
  String timeDays(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: 'hace $count días',
      one: 'ayer',
    );
    return '$_temp0';
  }

  @override
  String get figureCpu => 'Procesador';

  @override
  String get figureMemory => 'Memoria';

  @override
  String get figureSwap => 'Swap';

  @override
  String figureDisk(String mount) {
    return 'Disco $mount';
  }

  @override
  String get figureLoad => 'Carga';

  @override
  String get figureLoadAverages => 'Carga 1, 5, 15 min';

  @override
  String get figureUptime => 'Encendido desde hace';

  @override
  String get figureNetwork => 'Red';

  @override
  String get figureSystem => 'Sistema';

  @override
  String get figureHost => 'Nombre del equipo';

  @override
  String get figureCores => 'Núcleos';

  @override
  String valuePercent(String value) {
    return '$value %';
  }

  @override
  String valueOf(String used, String total) {
    return '$used de $total';
  }

  @override
  String valueLoadPerCore(String value) {
    return '$value por núcleo';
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
    return '$days d $hours h';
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
    return '$value B';
  }

  @override
  String unitKB(String value) {
    return '$value KB';
  }

  @override
  String unitMB(String value) {
    return '$value MB';
  }

  @override
  String unitGB(String value) {
    return '$value GB';
  }

  @override
  String unitTB(String value) {
    return '$value TB';
  }

  @override
  String get figureNotWatched => 'sin umbral';

  @override
  String get readingConnecting => 'Conectando…';

  @override
  String get readUnreachable => 'Servidor inalcanzable';

  @override
  String get readLogin =>
      'Inicio de sesión rechazado: contraseña o clave incorrectas';

  @override
  String get readHostKey => 'La clave del servidor ha cambiado';

  @override
  String get readHostKeyAction => 'Comprobar…';

  @override
  String get readJump =>
      'Pasa por un servidor de salto: aún no es posible desde el teléfono';

  @override
  String get readAgent =>
      'Inicia sesión con el agente SSH del ordenador: imposible desde el teléfono';

  @override
  String get readNoCredentials =>
      'No se ha sincronizado ni contraseña ni clave para este servidor';

  @override
  String get readNotSsh => 'No es una conexión SSH';

  @override
  String get readMissing => 'Conexión no encontrada: sincronice este teléfono';

  @override
  String readOther(String error) {
    return 'Lectura imposible: $error';
  }

  @override
  String readUnsupported(String system) {
    return 'Sistema no compatible: el panel lee servidores Linux ($system)';
  }

  @override
  String get hostKeyTitle => 'La clave del servidor ha cambiado';

  @override
  String get hostKeyBody =>
      'El servidor presenta otra clave distinta de la conocida. Es normal si se ha reinstalado; si no, alguien podría hacerse pasar por él. Compárela con la clave del servidor antes de confiar en ella.';

  @override
  String get hostKeyKnown => 'Clave conocida';

  @override
  String get hostKeySeen => 'Clave presentada';

  @override
  String get hostKeyTrust => 'Confiar en la nueva clave';

  @override
  String get detailDisks => 'Discos';

  @override
  String get detailLastAlerts => 'Últimas alertas';

  @override
  String get detailNoReading => 'Aún no hay lectura';

  @override
  String metricDisk(String mount) {
    return 'disco $mount';
  }

  @override
  String get metricMemory => 'memoria';

  @override
  String get metricCpu => 'procesador';

  @override
  String get metricSwap => 'swap';

  @override
  String get metricLoad => 'carga';

  @override
  String alertAtPercent(String what, String value) {
    return '$what al $value %';
  }

  @override
  String alertLoadPerCore(String value) {
    return 'carga de $value por núcleo';
  }

  @override
  String get alertOffline => 'ya no responde';

  @override
  String alertBack(String what) {
    return '$what: vuelta a la normalidad';
  }

  @override
  String alertLimit(String limit) {
    return 'umbral: $limit';
  }

  @override
  String get rangeMinutes30 => '30 min';

  @override
  String get rangeHours6 => '6 h';

  @override
  String get rangeHours24 => '24 h';

  @override
  String get rangeDays7 => '7 d';

  @override
  String get chartLoadPerCore => 'Carga por núcleo';

  @override
  String get chartFullestDisk => 'Disco más lleno';

  @override
  String get chartReceived => 'recibido';

  @override
  String get chartSent => 'enviado';

  @override
  String chartThreshold(String value) {
    return 'umbral $value';
  }

  @override
  String get chartNoData => 'Aún no hay medidas en este periodo';

  @override
  String get chartLiveOnly =>
      'Este servidor no guarda historial sin conexión: las curvas se dibujan a medida que el teléfono lo lee.';

  @override
  String chartCardTrend(String figure) {
    return '$figure · 30 min';
  }

  @override
  String get detailCharts => 'Gráficas';

  @override
  String get filesEmpty => 'Esta carpeta está vacía';

  @override
  String get filesSearch => 'Buscar en esta carpeta';

  @override
  String get filesNoMatch => 'Nada coincide';

  @override
  String get filesOpen => 'Abrir';

  @override
  String get filesShare => 'Compartir';

  @override
  String get filesDownload => 'Descargar';

  @override
  String get filesRename => 'Renombrar';

  @override
  String get filesDelete => 'Eliminar';

  @override
  String get filesCopyLink => 'Copiar un enlace para compartir';

  @override
  String get filesLinkCopied => 'Enlace copiado, válido 7 días';

  @override
  String get filesUpload => 'Subir archivos';

  @override
  String get filesNewFolder => 'Nueva carpeta';

  @override
  String get filesName => 'Nombre';

  @override
  String get filesCreate => 'Crear';

  @override
  String filesDeleteTitle(String name) {
    return '¿Eliminar «$name»?';
  }

  @override
  String get filesDeleteFolderBody =>
      'La carpeta y todo su contenido se eliminarán del servidor.';

  @override
  String get filesDeleteFileBody => 'El archivo se eliminará del servidor.';

  @override
  String get filesTransfers => 'Transferencias';

  @override
  String get filesTransfersEmpty => 'Ninguna transferencia';

  @override
  String get filesClearEnded => 'Borrar terminadas';

  @override
  String get transferDone => 'Terminado';

  @override
  String get transferCancelled => 'Cancelado';

  @override
  String transferFailed(String error) {
    return 'Error: $error';
  }

  @override
  String filesDownloaded(String name) {
    return '«$name» descargado';
  }

  @override
  String filesUploaded(String name) {
    return '«$name» subido';
  }

  @override
  String get filesNotFound => 'Este archivo o carpeta ya no existe';

  @override
  String get filesDenied => 'El servidor deniega el acceso a esta cuenta';

  @override
  String get filesNotSupported => 'Esta conexión no es un servidor de archivos';

  @override
  String get filesOpenFailed => 'Ninguna app puede abrir este archivo';

  @override
  String get filesRoot => 'Raíz';

  @override
  String get filesBuckets => 'Buckets';

  @override
  String get filesDetails => 'Detalles';

  @override
  String get filesTerminal => 'Terminal';

  @override
  String get filesPreviewBinary =>
      'Este archivo no se puede mostrar aquí: ábralo con otra app.';

  @override
  String get terminalConnecting => 'Conectando…';

  @override
  String get terminalEnded => 'Sesión terminada';

  @override
  String terminalExited(String status) {
    return 'Sesión terminada (código $status)';
  }

  @override
  String get terminalReconnect => 'Reconectar';

  @override
  String get terminalNew => 'Nuevo terminal';

  @override
  String get terminalCopy => 'Copiar la selección';

  @override
  String get terminalPaste => 'Pegar';

  @override
  String get terminalClose => 'Cerrar el terminal';

  @override
  String get terminalBigger => 'Texto más grande';

  @override
  String get terminalSmaller => 'Texto más pequeño';

  @override
  String get terminalSessions => 'Terminales abiertos';
}
