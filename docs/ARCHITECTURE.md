# Arquitectura de WinTrace

```text
ui ──→ service ──→ eventlog ──→ eventlog/native ──→ Wevtapi.dll
          │  │         ↑  ↑
          │  └→ indexer┘  │
          │        ↓      │
          └────→ storage ─┘ ──→ SQLite FTS5

domain: tipos compartidos por todos los módulos
```

## Responsabilidades y contratos

| Módulo | Responsabilidad |
|---|---|
| `domain` | Metadatos de un evento, predicados tipados, resultados independientes de mensaje y XML, clasificación de errores y cancelación cooperativa. |
| `eventlog` | Enumeración y consultas locales, generación de XPath a partir de números, división en páginas, lectura incremental para el índice y verificación de identidad al reabrir un evento. |
| `eventlog/native` | Propiedad de handles mediante RAII, tamaños y unidades de búfer, tipos `EVT_VARIANT`, posicionamiento con `EvtSeek` y acceso a los recursos de mensajes con una caché acotada de proveedores. |
| `service` | Trabajadores dedicados a catálogo, página y detalle, publicación de lotes, cancelación por solicitud y diagnósticos de operación. |
| `ui` | Estado visual y controles egui. Mantiene una página y un detalle, virtualiza filas y concentra las cadenas visibles en `ui/text.rs`. |
| `indexer` | Hilo que crea, actualiza y elimina los índices activados, con progreso y cancelación por canal. |
| `access` | Permisos Win32 del directorio de índices. |
| `storage` | Índice FTS5 persistente de un canal, con escrituras transaccionales, límites y páginas con los mismos cursores que la consulta nativa. |

Las funciones públicas tienen contratos en Rustdoc. `enumerate_channels` incluye canales declarados por Windows cuyo contenido puede estar restringido. `read_page` entrega lotes en orden de consulta y devuelve los cursores de navegación al completar la operación. `with_event` verifica los metadatos de selección y presta un `EventView` dentro de un callback síncrono. El XML preserva las propiedades completas del evento y se puede consultar si falta el mensaje.

## Paginación y concurrencia

La primera consulta se ordena por número de registro descendente. Las páginas siguientes se sitúan con `EvtSeek` y un marcador en el último registro mostrado, de modo que Windows no reevalúa los registros anteriores. Si ese registro ya no existe, la consulta se repite con una cota XPath exclusiva por ID. El regreso usa una consulta ascendente desde el inicio de la página con cota superior inclusiva por el primer registro de la sesión. La UI presenta ambas direcciones en orden descendente. La consulta lee hasta 512 resúmenes más un handle de comprobación para detectar si hay otra página.

El identificador de registro se interpreta en el contexto de su canal. Una página es una lectura de un registro activo. El sistema puede rotarlo, borrar eventos o sustituir registros externos a WinTrace durante la navegación. Los detalles se recuperan mediante una consulta exacta por ID y se contrastan con los metadatos originales. El origen puede rechazar consultas en reversa para canales directos de tipo Analytic o Debug. La compatibilidad con esos canales se documenta como trabajo posterior.

Cada trabajador mantiene una ranura para la última solicitud pendiente. Cada solicitud tiene un canal privado con capacidad para dos mensajes. El productor entrega hasta 64 resúmenes por lote. Al descartar la solicitud en la GUI se cancela el trabajo, se descarta la cola y se despiertan los productores bloqueados en el envío. El lector comprueba la cancelación entre llamadas y entre eventos. `EvtNext` usa intervalos de 250 ms y un presupuesto de reintentos de 10 s por lote si Windows devuelve un timeout sin handles. Las llamadas nativas en ejecución, incluida la resolución de un mensaje, pueden tardar en devolver el control. El cierre de la ventana no espera al trabajador en el hilo de renderizado.

Los handles de consulta, evento, catálogo, contexto y proveedor se cierran con `EvtClose`. Los handles de lote se liberan antes de publicar los metadatos. Los búferes de propiedad y texto están acotados a 1 MiB por llamada. El historial completo queda en Windows, con coste de memoria por página independiente del tamaño del canal. El coste temporal de un filtro escaso o una consulta profunda depende de la evaluación XPath del servicio de eventos.

## Búsqueda indexada

Un filtro con texto se resuelve en el índice del canal. Los demás filtros usan siempre la consulta nativa. La existencia del archivo del canal en el directorio de índices equivale a su activación por el usuario. Un archivo vacío con extensión `.off` lo mantiene en pausa, sin actualizarlo ni consultarlo.

- **Admisión.** `allows_index` comprueba el descriptor del canal en cada actualización. La [decisión 009](DECISIONS.md) explica la regla.

- **Identidad.** El `rowid` es el ID de registro. Cada actualización busca en el canal el último evento indexado y compara todas sus propiedades. Si falta o difiere, el registro se vació o se sobrescribió y el índice se reconstruye en una transacción.
- **Actualización.** Se ejecuta al abrir la aplicación, al activar un canal, al pulsar **Actualizar** y cada 60 s. Omite los canales cuyo número de registros y registro más antiguo no han cambiado. Confirma 512 eventos por transacción, por lo que una interrupción conserva lo anterior. Antes elimina los eventos que Windows ya no guarda. Dos visores abiertos no duplican eventos, porque cada transacción obtiene primero el bloqueo de escritura y omite los registros conocidos.
- **Consulta.** Cada palabra del usuario se entrecomilla, así que ningún operador de FTS5 llega desde la interfaz. El ID, el nivel, el proveedor y el equipo se indexan como tokens en una columna propia y se intersecan con el texto. Las fechas acotan el recorrido y se comprueban en cada fila.
- **Contenido.** La tabla FTS5 no almacena el texto. El detalle se lee del canal y pasa la verificación de identidad habitual. Si un evento no tiene mensaje se indexan los valores de sus datos.
- **Cancelación.** SQLite consulta la señal cada 1000 instrucciones. Una operación interna de FTS5, como preparar un prefijo muy común, termina antes de atenderla.

## Ampliación

- Añade predicados en `EventFilter`, tradúcelos a condiciones nativas y comprueba su semántica con registros existentes. Mantén la consulta independiente del estado de la interfaz.
- Para mostrar otra propiedad, obtén su tipo desde el esquema de Windows y decide si hace falta en la lista o solo en el detalle. Valida etiquetas de variantes, nulos y límites antes de leer un miembro de unión.
- Un cambio en las tablas o en los tokens del índice exige incrementar `SCHEMA_VERSION`, que reconstruye los índices existentes.
- Los mensajes de los proveedores se resuelven con la configuración de idioma de Windows. La futura traducción de la interfaz empleará un catálogo independiente.
