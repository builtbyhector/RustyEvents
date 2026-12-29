# Decisiones técnicas

La decisión 004 está sustituida y se conserva como contexto. Las demás siguen en vigor.

## 001 · Lectura nativa con windows

**Aceptada.** El adaptador enlaza `Wevtapi.dll` mediante `windows` y limita las funciones a enumeración, consulta y renderizado. El acceso sigue el token de Windows. El modelo conserva FILETIME e ID y las operaciones devuelven HRESULT cuando existen. [Funciones Windows Event Log](https://learn.microsoft.com/en-us/windows/win32/wes/windows-event-log-functions) · [Bindings de Event Log](https://microsoft.github.io/windows-docs-rs/doc/windows/Win32/System/EventLog/index.html)

## 002 · egui/eframe con Glow

**Aceptada.** El modo inmediato permite construir la tabla virtualizada y la ventana de diagnóstico con Rust y un único bucle de escritorio. Las características activadas son Glow, fuentes integradas y AccessKit. El uso de WGL/EGL depende del controlador disponible. La versión conservadora de eframe conserva el contrato de `App::update` y reduce el alcance de cambios durante la primera fase. [eframe 0.33.3](https://docs.rs/crate/eframe/0.33.3) · [ScrollArea](https://docs.rs/egui/0.33.3/egui/containers/scroll_area/struct.ScrollArea.html)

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

**Aceptada.** Un índice no debe tener más lectores que el canal del que procede. RustyEvents solo indexa un canal si su descriptor de acceso concede lectura a los usuarios interactivos, autenticados o a todos, sin denegaciones ni entradas que no sepa interpretar. En ese caso, cualquier proceso del usuario ya puede leer los mismos eventos en Windows. La regla no depende de que RustyEvents se ejecute como administrador ni de grupos que el usuario pueda abandonar.

Security queda excluido por nombre, aunque una directiva haya ampliado su descriptor. Habilitarlo exige un almacenamiento con permisos equivalentes a los del registro, por ejemplo cifrado con una clave accesible solo desde un proceso elevado. Si existe un índice de un canal que no cumple la regla, la siguiente actualización lo elimina.

El directorio de índices usa una lista de acceso propia y sin herencia: el usuario, los administradores y el sistema. SQLite crea la base, el registro `-wal` y la memoria compartida `-shm` dentro de ese directorio, así que heredan los mismos permisos. Los datos temporales de las consultas se mantienen en memoria. Cada conexión activa el modo defensivo, desconfía del esquema del archivo y sobrescribe con ceros las filas borradas. FTS5 no puede hacerlo con las palabras de un evento caducado, que permanecen en el archivo hasta que se fusionan sus segmentos. Eliminar el índice borra los archivos completos, sin sobrescribir el disco.

Un proceso con la misma cuenta puede leer y modificar los índices. Es la misma frontera que Windows aplica al resto del perfil. [Descriptores de canal](https://learn.microsoft.com/en-us/windows/win32/wes/eventmanifestschema-channeltype-complextype) · [Opciones de conexión de SQLite](https://www.sqlite.org/c3ref/c_dbconfig_defensive.html)

## 010 · Mezcla de canales en el visor

**Aceptada.** Una consulta estructurada de Windows admite varios canales, pero no permite situarse por registro en cada uno ni avisa de los que fallan. RustyEvents lee cada canal por separado y mezcla los resultados por fecha. Consulta solo los canales con eventos, que en el equipo de pruebas eran 141 de 1256. Leer sus cabezas tardó 91 ms con un hilo y 47 ms con entre cuatro y ocho, así que el límite es ocho.

## 011 · Suscripciones agrupadas

**Aceptada.** El modo en directo usa el modelo de extracción de `EvtSubscribe` con una señal, que no necesita código ejecutado desde hilos de Windows. Una suscripción por canal obligaba a vaciar 467 en cada aviso, con 42 ms de trabajo. En grupos de 64 bastan siete u ocho. La señal nace activada porque Windows solo avisa después de una primera lectura vacía. En ese estado `EvtNext` devuelve `ERROR_INVALID_OPERATION`, que se interpreta como ausencia de eventos. [EvtSubscribe](https://learn.microsoft.com/en-us/windows/win32/api/winevt/nf-winevt-evtsubscribe) · [Suscripción a eventos](https://learn.microsoft.com/en-us/windows/win32/wes/subscribing-to-events)

## 012 · Cifras calculadas en una pasada

**Aceptada.** El total, los niveles, los grupos y la línea temporal salen de un único recorrido posterior a la primera página. Windows no ofrece agregados y calcularlos por separado repetiría la lectura. La altura de las barras sigue la raíz cuadrada del recuento para que un pico no oculte el resto, y el valor exacto aparece al señalarlas.

La [decisión 013](#013--recuentos-bajo-demanda) limita cuándo se ejecuta este recorrido.

## 013 · Recuentos bajo demanda

**Aceptada.** El recorrido automático de System consumía más de un segundo de CPU en cada consulta. Ahora solo empieza si el usuario lo pide, agrupa o activa el resumen automático. El total de un canal sin filtros ya lo ofrece Windows sin leer los eventos.

## 014 · Procesos elevados

**Aceptada.** Los índices y las preferencias están en el perfil del usuario, donde sus programas sin elevar pueden escribir. Un proceso elevado que cambiase permisos, abriese bases de datos o borrase archivos allí podría actuar sobre otro lugar mediante un enlace preparado por uno de ellos. Con un token elevado por UAC, `TokenElevationTypeFull`, RustyEvents no accede a esos archivos. Si no puede determinar el tipo de token, aplica la misma regla. Una cuenta sin UAC tiene un único nivel y conserva los índices.

La decisión sobre qué canales se indexan depende de su descriptor y no del token, así que un canal que solo leen los administradores nunca se indexa. Una prueba comprueba en todos los canales del equipo que los admitidos se pueden leer sin elevación. [Tipos de elevación](https://learn.microsoft.com/en-us/windows/win32/api/winnt/ne-winnt-token_elevation_type)

## 015 · Diálogos, exportación y preferencias sin dependencias nuevas

**Aceptada.** `GetOpenFileNameW` y `GetSaveFileNameW` ofrecen el diálogo de Windows con una sola llamada y sin COM. Se ejecutan en un hilo propio con la ventana como propietaria. CSV, JSON y las preferencias son formatos pequeños que se escriben con la biblioteca estándar. [GetOpenFileNameW](https://learn.microsoft.com/en-us/windows/win32/api/commdlg/nf-commdlg-getopenfilenamew)

## 016 · Accesibilidad con AccessKit

**Aceptada.** egui dibuja sus controles, así que Windows no puede describirlos a un lector de pantalla. La característica `accesskit` de eframe los publica mediante UI Automation. El ejecutable crece 0,44 MB y el árbol solo se genera si un programa lo solicita. En Windows se compilan `accesskit`, `accesskit_consumer`, `accesskit_windows` y `accesskit_winit`, con licencia MIT o Apache-2.0. El resto de paquetes que añade a `Cargo.lock` corresponde a otros sistemas. [AccessKit](https://github.com/AccessKit/accesskit)

## 017 · Runtime de C estático

**Aceptada.** El ejecutable dependía de `vcruntime140.dll`, que un Windows recién instalado no incluye. `.cargo/config.toml` activa `crt-static` para que se distribuya un único archivo. Las correcciones de ese runtime llegan con cada compilación y no con Windows Update. [Linkage](https://doc.rust-lang.org/reference/linkage.html#static-and-dynamic-c-runtimes)

## 018 · Jerarquía a partir del proveedor propietario

**Aceptada.** El Visor de eventos no agrupa los canales por su nombre, sino por el proveedor que los declara, `EvtChannelConfigOwningPublisher`, y muestra su título. RustyEvents aplica la misma regla. En el equipo de desarrollo se comparó con el árbol del visor de Windows: ambos contienen los mismos 519 registros de aplicaciones y servicios sin contar los analíticos y de depuración, y coinciden 378 carpetas de 383. Las demás son proveedores que comparten título, que el visor separa añadiendo el nombre, y un título cuya traducción rompe el patrón y crea la carpeta «Interfaz de usuario de Microsoft». En ese caso se usa el nombre del proveedor. [Propiedades de un canal](https://learn.microsoft.com/en-us/windows/win32/api/winevt/ne-winevt-evt_channel_config_property_id)

## 019 · Temas, iconos y tipografía sin dependencias

**Aceptada.** Los dos temas son paletas propias y siguen a Windows salvo que el usuario elija otro. Los iconos se dibujan con trazos, sin fuentes ni imágenes. El texto usa Segoe UI, que se lee de la carpeta de fuentes de Windows al arrancar y no se distribuye. Si falta, se usa la fuente incluida en egui.

## 020 · Categoría de la tarea

**Aceptada.** La lista lee `EvtSystemTask`, un número, y el nombre se pide al proveedor una sola vez para cada categoría visible. Leerlo con cada evento abriría los recursos de mensajes durante la paginación. El índice guarda el número, lo que eleva `SCHEMA_VERSION` a 2 y reconstruye los índices anteriores.

## 021 · Hora local en la interfaz y UTC en el resto

**Aceptada.** `SystemTimeToTzSpecificLocalTimeEx` aplica las reglas de horario de verano del año de cada evento, que Windows mantiene al día. Una tabla propia o una dependencia con su base de datos podrían contradecir al sistema. `FileTimeToLocalFileTime` se descartó porque aplica a cualquier fecha el desfase actual. La conversión de hora local a UTC se resuelve con esa misma función, porque la inversa de Windows elige en silencio una de las dos pasadas de una hora repetida. [SystemTimeToTzSpecificLocalTimeEx](https://learn.microsoft.com/en-us/windows/win32/api/timezoneapi/nf-timezoneapi-systemtimetotzspecificlocaltimeex)

## 022 · Ejecutable sin rutas de compilación

**Aceptada.** rustc guarda en los mensajes de pánico la ruta de cada archivo fuente, que incluye el nombre de usuario. `scripts/package.ps1` las sustituye con `--remap-path-prefix` y busca las originales en el ejecutable antes de empaquetarlo. Las rutas dependen de cada equipo, así que no pueden estar en `.cargo/config.toml`. El script las pasa en un archivo de configuración adicional, porque la variable `RUSTFLAGS` anularía `crt-static`. [Remapeo de rutas](https://doc.rust-lang.org/rustc/remap-source-paths.html)

## 023 · Nombre anterior en los datos del usuario

**Aceptada.** El proyecto se llamó WinTrace hasta la 0.1.0-rc.1. RustyEvents conserva ese nombre en `%LOCALAPPDATA%\WinTrace`, con las preferencias y los índices, y en las variables de entorno `WINTRACE_*`. Con otra carpeta, la aplicación empezaría sin preferencias y habría que indexar de nuevo cada registro. Moverla exigiría cambiar bases de datos que otra ventana puede tener abiertas. Ignorar una variable que ampliaba un límite recortaría el índice. El ejecutable, el paquete de Rust, el título y el ZIP usan el nombre nuevo, porque nada guardado depende de ellos. Un acceso directo a `wintrace.exe` hay que crearlo de nuevo.

## 024 · Avisos de licencia

**Aceptada.** El ejecutable enlaza paquetes con licencias que exigen acompañarlo de su aviso, y las fuentes integradas de egui tienen licencias propias, OFL y Ubuntu Font Licence. `scripts/notices.ps1` reúne los textos a partir de `Cargo.lock` en cada empaquetado y se detiene si un paquete no incluye el suyo. Los que faltan en crates.io proceden del repositorio de cada proyecto y están en `scripts/licenses`. Los avisos de la biblioteca estándar son los que distribuye Rust. SQLite es de dominio público. El icono se dibuja en `src/ui/icons.rs` y no procede de ningún recurso externo.

## Dependencias directas

| Dependencia resuelta | Licencia declarada | Uso |
|---|---|---|
| `windows 0.62.2` | MIT OR Apache-2.0 | API de eventos, permisos, diálogos de archivo, idioma y zona horaria. [Paquete](https://docs.rs/crate/windows/0.62.2) |
| `eframe 0.33.3` | MIT OR Apache-2.0 | Ventana, widgets y virtualización egui. [Paquete](https://docs.rs/crate/eframe/0.33.3) |
| `tracing 0.1.45` | MIT | Emisión de diagnósticos estructurados. [Paquete](https://docs.rs/crate/tracing/0.1.45) |
| `tracing-subscriber 0.3.24` | MIT | Formato de diagnósticos en stderr. [Paquete](https://docs.rs/crate/tracing-subscriber/0.3.24) |
| `rusqlite 0.38.0` | MIT | Índice de búsqueda, con las características `bundled` y `hooks`. SQLite se distribuye en el dominio público. [Paquete](https://docs.rs/crate/rusqlite/0.38.0) |
