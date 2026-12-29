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
| `eventlog` | Enumeración, consultas y suscripciones locales, generación de XPath a partir de números, lectura incremental para el índice y verificación de identidad al reabrir un evento. |
| `eventlog/native` | Propiedad de handles mediante RAII, tamaños y unidades de búfer, tipos `EVT_VARIANT`, posicionamiento con `EvtSeek` y acceso a los recursos de mensajes con una caché acotada de proveedores. |
| `paging` | Páginas sobre uno o varios canales, mezcla cronológica y lectura en paralelo. No conoce el origen de los eventos. |
| `analysis` | Total, niveles, grupos y línea temporal de todas las coincidencias, con límites propios. |
| `service` | Trabajadores dedicados a catálogo, página, análisis, eventos en directo y detalle. Elige el índice o la consulta nativa, publicación de lotes, cancelación por solicitud y diagnósticos de operación. |
| `ui` | Estado visual y controles egui, con un módulo por zona de la ventana. Mantiene una página y un detalle, virtualiza filas y concentra las cadenas visibles en `ui/text.rs`. |
| `indexer` | Hilo que crea, actualiza y elimina los índices activados, con progreso y cancelación por canal. |
| `access` | Permisos Win32 del directorio de índices. |
| `storage` | Índice FTS5 persistente de un canal, con escrituras transaccionales, límites y lecturas con el mismo orden que la consulta nativa. También aplica una búsqueda de texto a eventos que no están indexados. |

Las funciones públicas tienen contratos en Rustdoc. `enumerate_channels` incluye canales declarados por Windows cuyo contenido puede estar restringido. `read_page` entrega lotes en orden de consulta y devuelve las posiciones de navegación al completar la operación. `with_event` verifica los metadatos de selección y presta un `EventView` dentro de un callback síncrono. El XML preserva las propiedades completas del evento y se puede consultar si falta el mensaje.

## Paginación y concurrencia

Una consulta abarca uno o varios canales. Cada canal conserva el orden de sus registros, del más reciente al más antiguo, y la página toma en cada paso la cabeza más reciente. Una página contiene hasta 512 eventos y su posición es el siguiente registro de cada canal, por lo que se puede repetir y no depende de la profundidad. La interfaz guarda las posiciones recorridas para volver a las más recientes.

Con un solo canal los lotes se publican según se leen. Con varios, hasta ocho hilos leen las cabezas y la mezcla vuelve a leer un canal cuando agota las suyas. Un canal que falla no detiene a los demás y su error se devuelve junto a la página. Si el reloj retrocede, prevalece el orden de registro dentro de cada canal.

Las lecturas se sitúan con `EvtSeek` y un marcador, de modo que Windows no reevalúa los registros anteriores. Si el registro ya no existe, la consulta se repite con una cota XPath por ID.

El identificador de registro se interpreta en el contexto de su canal. Una página es una lectura de un registro activo. El sistema puede rotarlo, borrar eventos o sustituir registros externos a WinTrace durante la navegación. Los detalles se recuperan mediante una consulta exacta por ID y se contrastan con los metadatos originales. El origen puede rechazar consultas en reversa para canales directos de tipo Analytic o Debug. La compatibilidad con esos canales se documenta como trabajo posterior.

Cada trabajador mantiene una ranura para la última solicitud pendiente. Cada solicitud tiene un canal privado con capacidad para dos mensajes. El productor entrega hasta 64 resúmenes por lote. Al descartar la solicitud en la GUI se cancela el trabajo, se descarta la cola y se despiertan los productores bloqueados en el envío. El lector comprueba la cancelación entre llamadas y entre eventos. `EvtNext` usa intervalos de 250 ms y un presupuesto de reintentos de 10 s por lote si Windows devuelve un timeout sin handles. Las llamadas nativas en ejecución, incluida la resolución de un mensaje, pueden tardar en devolver el control. El cierre de la ventana no espera al trabajador en el hilo de renderizado.

Los handles de consulta, evento, catálogo, contexto y proveedor se cierran con `EvtClose`. Los handles de lote se liberan antes de publicar los metadatos. Los búferes de propiedad y texto están acotados a 1 MiB por llamada. El historial completo queda en Windows, con coste de memoria por página independiente del tamaño del canal. El coste temporal de un filtro escaso o una consulta profunda depende de la evaluación XPath del servicio de eventos.

## Resumen y agrupación

Al completar la primera página, otro trabajador recorre todas las coincidencias y publica cifras parciales cada 250 ms. Se detiene en un millón de eventos y conserva hasta 20 000 grupos y 2048 intervalos de tiempo. Al superar un límite la interfaz indica que las cifras son parciales. Un grupo reúne los eventos con el mismo canal, proveedor, ID y nivel. Solo guarda el recuento y las fechas, y al abrirlo se ejecuta la consulta equivalente, así que la agrupación no oculta eventos de forma permanente.

## Eventos en directo

`eventlog::watch` se suscribe con `EvtSubscribe` a los eventos futuros. Una suscripción cubre hasta 64 canales. Si Windows rechaza el grupo, sus canales se prueban por separado y los que fallan se notifican. El hilo espera en un evento del sistema sin sondear. Al recibir una señal vacía todas las suscripciones y descansa 200 ms para agrupar ráfagas.

La suscripción empieza antes de leer la página, de modo que no se pierde ningún evento entre ambas, y los repetidos se descartan por canal y registro. Los filtros estructurados los evalúa Windows. El texto se comprueba en memoria con el mismo analizador que el índice. Al descartar la solicitud se activa la señal, el hilo termina y se cierran los handles.

La tabla conserva 10 000 filas y la pausa retiene 10 000 eventos. Si llegan más, al reanudar se repite la consulta. Si la ventana deja de leer, la cola de la solicitud se llena y los eventos esperan en Windows.

## Búsqueda indexada

Un filtro con texto se resuelve en el índice del canal. Los demás filtros usan siempre la consulta nativa. La existencia del archivo del canal en el directorio de índices equivale a su activación por el usuario. Un archivo vacío con extensión `.off` lo mantiene en pausa, sin actualizarlo ni consultarlo.

- **Cobertura.** Una búsqueda en varios canales usa los índices disponibles. La interfaz indica cuántos faltan y repite la búsqueda cuando terminan de actualizarse.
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
