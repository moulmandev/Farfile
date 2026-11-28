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

  @override
  String get close => 'Cerrar';

  @override
  String get ok => 'Aceptar';

  @override
  String get dbSearch => 'Buscar';

  @override
  String get dbThroughSsh => 'Por SSH';

  @override
  String get dbNothing => 'Nada aquí';

  @override
  String get dbConsole => 'Consola';

  @override
  String get dbUsers => 'Usuarios';

  @override
  String get dbCreateDatabase => 'Nueva base';

  @override
  String get dbName => 'Nombre';

  @override
  String get dbFirstCollection => 'Primera colección';

  @override
  String get dbDrop => 'Eliminar';

  @override
  String dbDropDatabaseConfirm(String name) {
    return '¿Eliminar la base «$name» y todo lo que contiene? No se puede deshacer.';
  }

  @override
  String get dbCreateCollection => 'Nueva colección';

  @override
  String get dbCreateTable => 'Nueva tabla';

  @override
  String get dbRenameTable => 'Renombrar';

  @override
  String get dbTruncateTable => 'Vaciar';

  @override
  String get dbDropTable => 'Eliminar la tabla';

  @override
  String get dbNewName => 'Nombre nuevo';

  @override
  String dbTruncateConfirm(String name) {
    return '¿Vaciar «$name»? Se eliminan todas las filas; la tabla queda.';
  }

  @override
  String dbDropTableConfirm(String name) {
    return '¿Eliminar «$name» y todos sus datos? No se puede deshacer.';
  }

  @override
  String get dbView => 'vista';

  @override
  String get dbData => 'Datos';

  @override
  String get dbStructure => 'Estructura';

  @override
  String get dbDocuments => 'Documentos';

  @override
  String get dbIndexes => 'Índices';

  @override
  String get dbNoPrimaryKey =>
      'Esta tabla no tiene clave primaria: sus filas no se pueden editar desde aquí.';

  @override
  String get dbAddRow => 'Añadir una fila';

  @override
  String get dbReview => 'Revisar';

  @override
  String get dbOrderByKey => 'Por clave primaria';

  @override
  String get dbSort => 'Orden';

  @override
  String get dbRefresh => 'Actualizar';

  @override
  String get dbNoRows => 'Ninguna fila';

  @override
  String get dbPrevious => 'Anteriores';

  @override
  String get dbNext => 'Siguientes';

  @override
  String get dbNewRow => 'Fila nueva';

  @override
  String get dbEditRow => 'Editar la fila';

  @override
  String get dbDeleteRow => 'Eliminar la fila';

  @override
  String get dbKeep => 'Guardar';

  @override
  String get dbValue => 'Valor';

  @override
  String get dbDefault => 'Por defecto';

  @override
  String get dbAddDocument => 'Añadir un documento';

  @override
  String get dbFilter => 'Filtro';

  @override
  String get dbNoDocuments => 'Ningún documento';

  @override
  String get dbNewDocument => 'Documento nuevo';

  @override
  String get dbEditDocument => 'Editar el documento';

  @override
  String get dbDeleteDocument => 'Eliminar el documento';

  @override
  String get dbEditColumnAction => 'Editar';

  @override
  String get dbRenameColumn => 'Renombrar la columna';

  @override
  String get dbDropColumn => 'Eliminar la columna';

  @override
  String dbDropColumnConfirm(String name) {
    return '¿Eliminar la columna «$name» y sus valores?';
  }

  @override
  String get dbPrimaryKey => 'Clave primaria';

  @override
  String get dbPrimaryKeyAction => 'Clave primaria…';

  @override
  String get dbColumns => 'Columnas';

  @override
  String get dbAddColumn => 'Añadir una columna';

  @override
  String get dbAutoIncrement => 'autoincremento';

  @override
  String get dbFields => 'Campos (muestra)';

  @override
  String get dbAddIndex => 'Añadir un índice';

  @override
  String get dbUnique => 'único';

  @override
  String dbDropIndexConfirm(String name) {
    return '¿Eliminar el índice «$name»?';
  }

  @override
  String get dbForeignKeys => 'Claves foráneas';

  @override
  String get dbAddForeignKey => 'Añadir una clave foránea';

  @override
  String dbDropForeignKeyConfirm(String name) {
    return '¿Eliminar la clave foránea «$name»?';
  }

  @override
  String get dbOptions => 'Opciones';

  @override
  String get dbDefinition => 'Definición';

  @override
  String get dbColumnName => 'Nombre de la columna';

  @override
  String get dbColumnType => 'Tipo';

  @override
  String get dbColumnTypes => 'Tipos habituales';

  @override
  String get dbColumnDefault => 'Valor por defecto (SQL)';

  @override
  String get dbNullable => 'Puede ser NULL';

  @override
  String get dbRemove => 'Quitar';

  @override
  String get dbTableNeedsColumns =>
      'Dé un nombre a la tabla y al menos una columna.';

  @override
  String get dbTableName => 'Nombre de la tabla';

  @override
  String dbEditColumn(String name) {
    return 'Editar «$name»';
  }

  @override
  String get dbIndexName => 'Nombre del índice';

  @override
  String get dbIndexFields => 'Campos (-campo para descendente)';

  @override
  String get dbIndexColumns => 'Columnas';

  @override
  String get dbForeignKeyName => 'Nombre de la clave';

  @override
  String get dbReferencedTable => 'Tabla referenciada';

  @override
  String get dbReferencedColumns => 'Columnas referenciadas';

  @override
  String get dbOnDelete => 'Al eliminar';

  @override
  String get dbServerDefault => 'Por defecto del servidor';

  @override
  String get dbChooseDatabase => 'Elegir una base';

  @override
  String get dbHistory => 'Historial';

  @override
  String get dbNoHistory => 'Aún no hay consultas';

  @override
  String get dbCancelQuery => 'Detener la consulta';

  @override
  String get dbRun => 'Ejecutar';

  @override
  String get dbShare => 'Compartir';

  @override
  String get dbMoreRows => 'más filas sin leer';

  @override
  String get dbCreateUser => 'Usuario nuevo';

  @override
  String get dbUserName => 'Nombre de usuario';

  @override
  String get dbUserHost => 'Host';

  @override
  String get dbUserHostHint =>
      '% para cualquier lugar, localhost solo para el servidor';

  @override
  String get dbAuthDatabase => 'Base de autenticación';

  @override
  String get dbPassword => 'Contraseña';

  @override
  String get dbChangePassword => 'Cambiar la contraseña';

  @override
  String get dbDropUser => 'Eliminar el usuario';

  @override
  String dbDropUserConfirm(String name) {
    return '¿Eliminar el usuario «$name»?';
  }

  @override
  String get dbGrant => 'Conceder';

  @override
  String get dbRevoke => 'Revocar';

  @override
  String get dbRoles => 'Roles';

  @override
  String get dbPrivileges => 'Privilegios';

  @override
  String get dbPrivilegesIn => 'Privilegios en';

  @override
  String get dbGrantOn => 'Sobre';

  @override
  String get dbGrantGlobal => 'Todo el servidor';

  @override
  String get dbGrantDatabase => 'Una base';

  @override
  String get dbGrantSchema => 'Un esquema';

  @override
  String get dbGrantTable => 'Una tabla';

  @override
  String get dbDatabase => 'Base';

  @override
  String get dbSchema => 'Esquema';

  @override
  String get dbSuperuser => 'superusuario';

  @override
  String get dbNoLogin => 'sin acceso';

  @override
  String get dbRetry => 'Reintentar';

  @override
  String get dbApplied => 'Aplicado';

  @override
  String get dbContinue => 'Continuar';

  @override
  String get dbReviewTransaction =>
      'Se ejecutan juntas: ante un error, nada cambia.';

  @override
  String get dbReviewNoTransaction =>
      'Algunas no se pueden deshacer: se ejecutan una a una.';

  @override
  String get dbLogin => 'La base rechazó el usuario o la contraseña';

  @override
  String dbTls(String message) {
    return 'Cifrado imposible: $message';
  }

  @override
  String get dbHostKey => 'La clave del servidor SSH del túnel cambió';

  @override
  String get dbSshLogin => 'El servidor SSH del túnel rechazó el acceso';

  @override
  String dbTunnel(String message) {
    return 'El servidor SSH no llega a la base: $message';
  }

  @override
  String dbStatement(String message, String code) {
    return '$message ($code)';
  }

  @override
  String get dbCancelled => 'Consulta detenida';

  @override
  String get dbTunnelJump =>
      'La conexión SSH del túnel pasa por un salto: aún no es posible desde el teléfono';

  @override
  String get dbTunnelAgent =>
      'La conexión SSH del túnel usa el agente SSH del ordenador: imposible desde el teléfono';

  @override
  String get dbTunnelNoCredentials =>
      'Ni contraseña ni clave sincronizadas para la conexión SSH del túnel';

  @override
  String get dbTunnelMissing =>
      'La conexión SSH del túnel no está sincronizada en este teléfono';

  @override
  String get dbTunnelNotSsh => 'El túnel debe pasar por una conexión SSH';

  @override
  String dbReviewTitle(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count instrucciones',
      one: '1 instrucción',
    );
    return '$_temp0';
  }

  @override
  String dbRows(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '≈ $count filas',
      one: '1 fila',
    );
    return '$_temp0';
  }

  @override
  String dbPending(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count cambios pendientes',
      one: '1 cambio pendiente',
    );
    return '$_temp0';
  }

  @override
  String dbPage(int from, int to, String total) {
    return '$from–$to $total';
  }

  @override
  String dbAbout(int count) {
    return 'de ≈ $count';
  }

  @override
  String dbRowsShown(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count filas',
      one: '1 fila',
    );
    return '$_temp0';
  }

  @override
  String dbDocumentsShown(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count documentos',
      one: '1 documento',
    );
    return '$_temp0';
  }

  @override
  String dbAffected(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count filas afectadas',
      one: '1 fila afectada',
      zero: 'ninguna fila afectada',
    );
    return '$_temp0';
  }

  @override
  String dbDuration(int ms) {
    return '$ms ms';
  }

  @override
  String get dbReviewOne => 'Ante un error, nada cambia.';

  @override
  String get dbReviewOneNoTransaction =>
      'Surte efecto de inmediato: no se puede deshacer.';

  @override
  String dbShowAll(int count) {
    return 'Mostrar todo ($count)';
  }
}
