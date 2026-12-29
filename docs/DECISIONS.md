# Decisiones técnicas

## 001 · Lectura nativa con windows

**Aceptada.** El adaptador enlaza `Wevtapi.dll` mediante `windows` y limita las funciones a enumeración, consulta y renderizado. El acceso sigue el token de Windows. El modelo conserva FILETIME e ID y las operaciones devuelven HRESULT cuando existen. [Funciones Windows Event Log](https://learn.microsoft.com/en-us/windows/win32/wes/windows-event-log-functions) · [Bindings de Event Log](https://microsoft.github.io/windows-docs-rs/doc/windows/Win32/System/EventLog/index.html)

## 002 · egui/eframe con Glow

**Aceptada.** El modo inmediato permite construir la tabla virtualizada y la ventana de diagnóstico con Rust y un único bucle de escritorio. Las características activadas son Glow y fuentes integradas. El uso de WGL/EGL depende del controlador disponible. La versión conservadora de eframe conserva el contrato de `App::update` y reduce el alcance de cambios durante la primera fase. [eframe 0.33.3](https://docs.rs/crate/eframe/0.33.3) · [ScrollArea](https://docs.rs/egui/0.33.3/egui/containers/scroll_area/struct.ScrollArea.html)

## 003 · Lectura progresiva con memoria acotada

**Aceptada.** La consulta aplica filtros con XPath numérico y navega con límites por ID de registro. Cada lote convierte solo las propiedades de sistema necesarias para la lista. Los workers y las colas se implementan con la biblioteca estándar y separan la lectura de la latencia de renderizado de mensajes. Un registro activo puede cambiar entre peticiones. [Consultas por lotes de Windows Event Log](https://learn.microsoft.com/en-us/windows/win32/wes/querying-for-events) · [Renderizado de propiedades](https://learn.microsoft.com/en-us/windows/win32/api/winevt/nf-winevt-evtrender)

## 004 · FTS5 como infraestructura opcional

**Sustituida por la decisión 006.** `rusqlite` con `bundled` suministra SQLite y FTS5 sin instalación adicional en el equipo de desarrollo. El índice transitorio permite probar Unicode, transacciones y consultas antes de diseñar una base de datos de eventos. La compilación habitual del visor excluye SQLite. [rusqlite 0.38.0](https://docs.rs/crate/rusqlite/0.38.0) · [SQLite FTS5](https://www.sqlite.org/fts5.html) · [Licencia de SQLite](https://sqlite.org/copyright.html)

## 005 · Diagnósticos locales y cargas útiles en memoria

**Aceptada.** `tracing` y un suscriptor de texto registran fallos y tiempos en stderr. Los mensajes, XML, nombres de equipo y proveedores quedan fuera de esos diagnósticos. Los errores trasladan el HRESULT y la operación al usuario, lo que permite actuar con los permisos existentes sin elevar el proceso.

## 006 · Índice FTS5 persistente por canal

**Aceptada.** El visor incluye SQLite y crea un archivo por canal cuando el usuario lo pide. Un archivo por canal permite usar el ID de registro como clave, aplicar límites independientes y borrar por completo los datos. La tabla usa `content=''` y `contentless_delete=1` para no almacenar los mensajes. El ejecutable crece 1,9 MB. [Tablas sin contenido](https://www.sqlite.org/fts5.html#contentless_delete_tables)

Los resultados se ordenan por registro descendente, como la lista. Ese orden coincide con el del índice y permite terminar al completar la página. El orden por relevancia obliga a puntuar todas las coincidencias antes de devolver la primera y es el origen de los 1,07 s medidos en la fase anterior. Ambos órdenes seleccionan los mismos eventos. No se evaluó otro motor, porque FTS5 cumple el objetivo una vez retirado ese cálculo.

## 007 · Paginación con EvtSeek

**Aceptada.** Un predicado `EventRecordID<n` hace que Windows evalúe todos los registros anteriores, con un coste lineal. `EvtSeek` con un marcador y `EvtSeekStrict` tarda lo mismo a cualquier profundidad y falla si el registro no existe, caso en el que se conserva la consulta anterior. El tamaño de lote sigue en 64: con 512 se ahorraba cerca de 1 ms por página y el primer lote tardaba casi seis veces más. [EvtSeek](https://learn.microsoft.com/en-us/windows/win32/api/winevt/nf-winevt-evtseek)

## 008 · Fechas en Rust

**Aceptada.** `EventTime` convierte FILETIME y fechas del calendario sin llamar a Win32. El índice y los filtros de fecha necesitan ambas direcciones, y la capa nativa pierde un bloque `unsafe`.

## 009 · Protección de los índices

**Aceptada.** Un índice no debe tener más lectores que el canal del que procede. WinTrace solo indexa un canal si su descriptor de acceso concede lectura a los usuarios interactivos, autenticados o a todos, sin denegaciones ni entradas que no sepa interpretar. En ese caso, cualquier proceso del usuario ya puede leer los mismos eventos en Windows. La regla no depende de que WinTrace se ejecute como administrador ni de grupos que el usuario pueda abandonar.

Security queda excluido por nombre, aunque una directiva haya ampliado su descriptor. Habilitarlo exige un almacenamiento con permisos equivalentes a los del registro, por ejemplo cifrado con una clave accesible solo desde un proceso elevado. Si existe un índice de un canal que no cumple la regla, la siguiente actualización lo elimina.

El directorio de índices usa una lista de acceso propia y sin herencia: el usuario, los administradores y el sistema. SQLite crea la base, el registro `-wal` y la memoria compartida `-shm` dentro de ese directorio, así que heredan los mismos permisos. Los datos temporales de las consultas se mantienen en memoria. Cada conexión activa el modo defensivo, desconfía del esquema del archivo y sobrescribe con ceros las filas borradas. FTS5 no puede hacerlo con las palabras de un evento caducado, que permanecen en el archivo hasta que se fusionan sus segmentos. Eliminar el índice borra los archivos completos, sin sobrescribir el disco.

Un proceso con la misma cuenta puede leer y modificar los índices. Es la misma frontera que Windows aplica al resto del perfil. [Descriptores de canal](https://learn.microsoft.com/en-us/windows/win32/wes/eventmanifestschema-channeltype-complextype) · [Opciones de conexión de SQLite](https://www.sqlite.org/c3ref/c_dbconfig_defensive.html)

## 010 · Mezcla de canales en el visor

**Aceptada.** Una consulta estructurada de Windows admite varios canales, pero no permite situarse por registro en cada uno ni avisa de los que fallan. WinTrace lee cada canal por separado y mezcla los resultados por fecha. Consulta solo los canales con eventos, que en el equipo de pruebas eran 141 de 1256. Leer sus cabezas tardó 91 ms con un hilo y 47 ms con entre cuatro y ocho, así que el límite es ocho.

## 011 · Suscripciones agrupadas

**Aceptada.** El modo en directo usa el modelo de extracción de `EvtSubscribe` con una señal, que no necesita código ejecutado desde hilos de Windows. Una suscripción por canal obligaba a vaciar 467 en cada aviso, con 42 ms de trabajo. En grupos de 64 bastan siete u ocho. La señal nace activada porque Windows solo avisa después de una primera lectura vacía. En ese estado `EvtNext` devuelve `ERROR_INVALID_OPERATION`, que se interpreta como ausencia de eventos. [EvtSubscribe](https://learn.microsoft.com/en-us/windows/win32/api/winevt/nf-winevt-evtsubscribe) · [Suscripción a eventos](https://learn.microsoft.com/en-us/windows/win32/wes/subscribing-to-events)

## 012 · Cifras calculadas en una pasada

**Aceptada.** El total, los niveles, los grupos y la línea temporal salen de un único recorrido posterior a la primera página. Windows no ofrece agregados y calcularlos por separado repetiría la lectura. La altura de las barras sigue la raíz cuadrada del recuento para que un pico no oculte el resto, y el valor exacto aparece al señalarlas.

## Dependencias directas

| Dependencia resuelta | Licencia declarada | Uso |
|---|---|---|
| `windows 0.62.2` | MIT OR Apache-2.0 | API de eventos y permisos del directorio de índices. [Paquete](https://docs.rs/crate/windows/0.62.2) |
| `eframe 0.33.3` | MIT OR Apache-2.0 | Ventana, widgets y virtualización egui. [Paquete](https://docs.rs/crate/eframe/0.33.3) |
| `tracing 0.1.45` | MIT | Emisión de diagnósticos estructurados. [Paquete](https://docs.rs/crate/tracing/0.1.45) |
| `tracing-subscriber 0.3.24` | MIT | Formato de diagnósticos en stderr. [Paquete](https://docs.rs/crate/tracing-subscriber/0.3.24) |
| `rusqlite 0.38.0` | MIT | Índice de búsqueda, con las características `bundled` y `hooks`. SQLite se distribuye en el dominio público. [Paquete](https://docs.rs/crate/rusqlite/0.38.0) |
