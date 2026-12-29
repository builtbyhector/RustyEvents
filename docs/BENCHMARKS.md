# Benchmarks

## Comparación de escritorio de 0.1.0-rc.1 con Event Viewer

### Tanda automatizada elevada

Se verificó que el ejecutor y ambos visores tenían la misma cuenta e integridad alta. Se alternó qué visor iba primero en cinco pares. Para el cambio de **System a Application**, el cronómetro fue desde la acción de seleccionar el canal hasta la captura en la que el OCR local reconoció el ID de la primera fila esperada. Se mantuvo el mismo tamaño de ventana y se comprobó que la primera entrada del canal siguiera siendo la misma durante cada par. Las cifras incluyen la granularidad del muestreo visual. La caché del sistema no se controló.

| Cambio de System a Application | Pares | Mediana | P90 | Rango |
|---|---:|---:|---:|---:|
| WinTrace | 5 | 57,505 ms | 79,647 ms | 56,693–79,647 ms |
| Event Viewer | 5 | 561,033 ms | 595,523 ms | 483,634–595,523 ms |

| Operación pendiente de validación manual | Hito que quedó sin verificar |
|---|---|
| Arranque | La primera fila de System en Event Viewer. |
| Filtro por ID | La primera coincidencia en ambos visores. El ID de prueba se eligió a partir de los eventos recientes de System. |
| Apertura del EVTX | Confirmación del diálogo y primera fila del archivo de 21 041 152 bytes en ambos visores. |
| Búsqueda sin índice en el EVTX | La primera coincidencia en una vista del mismo archivo cuya apertura se hubiera verificado. |

### Estado de la campaña original

El 29 de diciembre de 2026 se compiló el commit `04ccb06` en release con `cargo build --release --locked`. Se comprobó el usuario, el nivel de integridad y el estado de elevación de cada proceso. Los dos visores se ejecutaron con la misma cuenta. WinTrace recibió integridad media (`S-1-16-8192`, sin elevación) y `mmc.exe eventvwr.msc` recibió integridad alta (`S-1-16-12288`, elevado). La diferencia impidió iniciar la serie pareada. La automatización de escritorio tampoco tuvo acceso al árbol interno de MMC en esas condiciones. WinTrace desactiva los índices cuando se ejecuta elevado, de modo que la serie de búsqueda indexada necesita una sesión en la que ambos visores puedan abrirse con un token estándar. [Control de integridad de Windows](https://learn.microsoft.com/en-us/windows/win32/secauthz/mandatory-integrity-control) · [Restricciones de entrada entre procesos](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-sendinput)

| Prueba solicitada | Criterio de fin | Resultado comparativo |
|---|---|---|
| Arranque a System | Primera fila visible y utilizable tras lanzar cada visor por su entrada habitual. | Sin pares válidos. |
| Cambio System → Application y regreso | Primera fila utilizable del canal de destino, por separado en cada dirección. | Sin pares válidos. |
| Filtro por ID | Primera fila utilizable con el mismo ID exacto en System. | Sin pares válidos. |
| Filtro por gravedad | Primera fila utilizable con el mismo nivel en System. | Sin pares válidos. |
| Filtro por fecha | Primera fila utilizable dentro del mismo intervalo en System. | Sin pares válidos. |
| Búsqueda en System | Misma primera coincidencia, con índice listo en WinTrace y búsqueda normal en Event Viewer. | Sin pares válidos. |
| Búsqueda en EVTX | Misma primera coincidencia en el mismo archivo. WinTrace recorre los mensajes del archivo sin índice. | Sin pares válidos. |
| Apertura de EVTX | Primera fila utilizable tras confirmar el mismo archivo. | Sin pares válidos. |
| Construcción inicial del índice | Índice de System listo con cobertura completa en un perfil temporal vacío. | Pendiente. Coste propio de WinTrace. |
| CPU y memoria | CPU y memoria del proceso del visor en la misma vista e intervalo. | Línea base indicada abajo. Sin pares válidos. |

### Campaña elevada de cinco pruebas

Cierra ambos visores. Abre PowerShell como administrador desde el menú Inicio y acepta la solicitud de Windows en persona. Ejecuta todos los comandos desde la raíz del repositorio, empezando por la sonda:

```powershell
.\benches\desktop\measure.ps1 -Mode Probe -Campaign Elevated
```

Confirma que ambas filas muestran `S-1-16-12288`, `Elevated = 1` y `MatchesRunner = True`. Usa un EVTX local fuera del repositorio, un ID presente en System y una palabra alfanumérica encontrada en el mensaje de un evento del EVTX. El ID, la palabra y la ruta siguientes son ejemplos. Para ensayar un par antes de iniciar la serie, añade `-Repetitions 1 -Output .\target\desktop-benchmark\pilot.csv`.

```powershell
.\benches\desktop\measure.ps1 -Mode Manual -Campaign Elevated -Repetitions 10 -EvtxPath 'D:\privado\referencia.evtx' -EventId 10016 -SearchText ejemplo
.\benches\desktop\summarize.ps1 -InputCsv .\target\desktop-benchmark\elevated.csv
```

| Prueba | Preparación y hito |
|---|---|
| Arranque | **F8** lanza el visor. Abre **Registros de Windows → Sistema** en MMC. Pulsa **F9** al ver la primera fila utilizable de System. El recorrido incluye la navegación inicial de MMC. |
| Cambio de canal | Desde System sin filtros, mide el cambio a Application hasta su primera fila. |
| Filtro por ID | Regresa a System antes de medir. Prepara el mismo ID exacto en **Filtros** o **Filtrar registro actual**. Mide desde **Aplicar** o **Aceptar** hasta la primera coincidencia. |
| Apertura de EVTX | Quita los filtros. Prepara **Abrir archivo EVTX** o **Abrir registro guardado** con el archivo acordado. Mide desde confirmar el diálogo hasta la primera fila utilizable del archivo. |
| Búsqueda sin índice | Ordena el EVTX con el evento más reciente primero. Prepara el mismo término en la búsqueda de WinTrace y en **Buscar** de MMC. Mide desde enviar la consulta hasta la misma primera coincidencia. |

Para las pruebas posteriores al arranque, pulsa **F8** justo antes de activar la acción y **F9** cuando veas el resultado. Mantén visible la consola para seguir las indicaciones y coloca el foco en el visor antes de pulsar **F8**. Para buscar, elige una palabra cuyo primer resultado esté debajo de la fila inicial en ambos visores, ya que el punto de partida de **Buscar** puede excluir la fila seleccionada. Verifica la coincidencia por ID, fecha, proveedor y, cuando esté disponible, ID de registro. **F10** interrumpe la serie y descarta el par en curso. Al terminar un par, responde **S** solo si todos sus resultados eran equivalentes. El script alterna el visor que empieza, comprueba los tokens y valida que el SHA-256 del EVTX siga siendo el mismo. Las mediciones manuales incluyen la reacción del operador. Mantén constantes tamaño de ventana, escala, orden, permisos y carga. Las aperturas son de procesos nuevos con caché del sistema sin controlar.

### Campaña de búsqueda indexada con cuenta estándar

Inicia sesión con una cuenta estándar de Windows y abre PowerShell normalmente. Ambas aplicaciones deben arrancar con integridad media, sin elevación, y mostrar `MatchesRunner = True`. Si MMC solicita credenciales de administrador, cancela la solicitud y deja ese entorno fuera de la serie indexada. La cuenta necesita acceso al ejecutable, a los scripts y a System. Puedes proporcionar `-Executable` y `-Output` con rutas accesibles para esa cuenta.

```powershell
.\benches\desktop\measure.ps1 -Mode Probe -Campaign StandardIndexed
.\benches\desktop\measure.ps1 -Mode Manual -Campaign StandardIndexed -Repetitions 10 -SearchText ejemplo
.\benches\desktop\summarize.ps1 -InputCsv .\target\desktop-benchmark\standard-indexed.csv
```

El primer lanzamiento de WinTrace usa un perfil temporal vacío. Cronometra **Habilitar índice de System → índice listo con cobertura completa** una sola vez. Las siguientes búsquedas reutilizan ese índice y esperan a que esté listo antes de pulsar **F8**. Usa el mismo término en System y valida la primera coincidencia con el mismo criterio que en el EVTX. MMC realiza su búsqueda normal. El coste inicial de WinTrace se publica en una fila separada y queda fuera de las latencias de búsqueda. Encontrar una coincidencia, contar todas y recuperarlas son operaciones distintas.

Las series solo escriben etiquetas fijas, tiempos y unidades en el CSV. Conserva los índices, el EVTX, los términos, las identidades de los eventos y cualquier grabación fuera del repositorio. La mediana es el promedio de los dos valores centrales en una serie con un número par de muestras. El P90 usa rango más próximo, `ceil(0.9 × n)`. El procedimiento manual queda disponible para las operaciones pendientes.

### Línea base de WinTrace

Diez lanzamientos de WinTrace en Windows x64 `10.0.26300.0`, con integridad media, perfil temporal aislado, System como vista inicial y sin interacción ni indexación. El ejecutable de release ocupó 8 503 296 bytes. Las muestras de memoria se tomaron después de la ventana de CPU inicial de aproximadamente tres segundos y una espera adicional de ocho segundos. La CPU en reposo se observó durante los cuatro segundos siguientes. Son contadores del proceso de WinTrace. La actividad de otros procesos del sistema no se aisló.

| Métrica | n | Mediana | P90 |
|---|---:|---:|---:|
| CPU en los primeros 3 s, ms de CPU por segundo de pared | 10 | 457,636 | 472,980 |
| CPU en reposo, ms de CPU por segundo de pared | 10 | 0,000 | 7,788 |
| Memoria residente, MB decimales | 10 | 84,683 | 85,459 |
| Memoria privada, MB decimales | 10 | 108,784 | 109,486 |

El CSV incluye el hito auxiliar de detección de la ventana principal, con mediana de 47,263 ms y P90 de 68,087 ms. Se excluye de la prueba de arranque a eventos utilizables. [Muestras numéricas de la línea base](benchmark-rc1-desktop-baseline.csv)

```powershell
.\benches\desktop\measure.ps1 -Mode Baseline -Repetitions 10
.\benches\desktop\summarize.ps1 -InputCsv .\target\desktop-benchmark\samples.csv
```

## Protocolo

Usa el mismo equipo, versión de Windows, cuenta, configuración energética, canal, conjunto de datos y ejecutable para cada comparación. Registra la versión de Rust, el perfil, las características de Cargo y la carga del equipo. Las pruebas nativas leen registros existentes. Un canal puede recibir eventos entre muestras. Para comparaciones controladas usa una máquina de referencia con actividad estable y registra el tamaño del canal y los límites de la consulta.

| Fase | Comando o configuración | Intervalo medido |
|---|---|---|
| Lectura de metadatos | `cargo bench --bench eventlog` | Consulta, lotes, conversión de hasta 512 resúmenes y comprobación de la página siguiente. |
| Renderizado de mensajes | `WINTRACE_BENCH_PHASE=message` en el entorno y `cargo bench --bench eventlog` | Apertura de recursos del proveedor y `EvtFormatMessage` para el mismo evento. La consulta del handle queda fuera del intervalo. |
| Última página | `WINTRACE_BENCH_PHASE=deep` en el entorno y `cargo bench --bench eventlog` | Lectura de la página más antigua del canal con el cursor obtenido al recorrerlo. |
| Recuento completo | `WINTRACE_BENCH_PHASE=analysis` en el entorno y `cargo bench --bench eventlog` | Total, niveles, grupos y línea temporal de todas las coincidencias, sin filtros. |
| Preparación del índice | `WINTRACE_BENCH_PHASE=documents` en el entorno y `cargo bench --bench eventlog` | Lectura de los últimos 2048 eventos con su mensaje, sin escribir en SQLite. |
| Indexación FTS5 | `cargo bench --bench fts5` | Inserción de un millón de documentos sintéticos en un índice en disco, en transacciones de 512. La generación queda fuera del intervalo. |
| Página de búsqueda | Mismo benchmark de FTS5, líneas `fts5_page` | Apertura de la conexión y página de 512 eventos. `first_us` es el tiempo hasta el primer lote y `elapsed_us` hasta completar la página. |
| Fases de FTS5 | Mismo benchmark de FTS5, líneas `fts5_phase` | Total, recorrido, puntuación y orden por relevancia de todas las coincidencias, que el visor no ejecuta. |

`WINTRACE_BENCH_CHANNEL` selecciona el canal para el benchmark nativo y su valor por defecto es System. Admite varios canales separados por `;`, `*` para todos los que contienen eventos y la ruta completa de un archivo EVTX con barras invertidas. Para mensajes, `WINTRACE_BENCH_EVENT_ID` permite elegir un ID de la primera página cuyo proveedor tenga recursos disponibles. `WINTRACE_BENCH_DOCUMENTS` cambia el tamaño de la carga FTS5. Los documentos sintéticos se generan exclusivamente en el benchmark y el visor no los utiliza.

### Caché fría y caliente

- **Caché del sistema fría.** Compila antes de la sesión de medida. Ejecuta el binario de benchmark directamente como primera consulta de la fase tras un arranque limpio de la máquina de referencia. Repite con otro arranque por muestra y registra el estado de caché verificable. Una primera muestra en un proceso nuevo puede encontrar el archivo del registro o las DLL del proveedor ya en caché.
- **Caché caliente.** Usa las muestras 1 a 10 de un proceso con los mismos parámetros. Reporta la mediana y el rango. Para mensajes, prepara siempre el mismo evento antes de empezar a medir y selecciona el mismo proveedor en ambas condiciones.
- **FTS5 en disco.** Cada muestra de `fts5_page` abre una conexión nueva, como hace el visor en cada página. El archivo se acaba de escribir, así que está en la caché del sistema.

### Medidas de escritorio

Con `WINTRACE_DEBUG=1`, el visor registra el tiempo desde la entrada en `main` hasta que tiene eventos para dibujar, y los fotogramas que ocupan más de 16 ms de CPU. Mide la memoria en reposo como working set y memoria privada, indicando el tiempo desde la carga de la primera página, el canal, el detalle seleccionado y el controlador gráfico. Obtén el tamaño del ejecutable en bytes del mismo artefacto de release.

## Objetivos orientativos

| Métrica | Objetivo |
|---|---:|
| Arranque hasta primera vista interactiva | < 1 s |
| RAM en reposo | < 50 MB |
| Ejecutable | < 25 MB |
| Búsqueda indexada en un millón de eventos | < 100 ms |

## Resultados de 0.1.0-rc.1

Sesión del 29 de diciembre de 2026 en el mismo equipo. Cada fila compara la versión `c38c73b` con la candidata, alternando los ejecutables.

| Operación | `c38c73b` | 0.1.0-rc.1 |
|---|---:|---:|
| 512 resúmenes de System, n = 30 | 10,46 ms (8,62–14,81) | 10,22 ms (8,32–14,14) |
| Última página de System, n = 30 | 3,27 ms (2,26–4,29) | 2,63 ms (2,34–4,50) |
| Mensaje de un evento, n = 30 | 0,76 ms (0,61–1,53) | 0,82 ms (0,62–1,29) |
| 2048 eventos con mensaje, n = 10 | 537 ms (489–556) | 533 ms (501–571) |
| Arranque hasta los primeros eventos, n = 3 | 447–463 ms | 435–482 ms |
| CPU del proceso en los primeros 3 s, n = 3 | 1,84–2,13 s | **0,81–0,92 s** |
| CPU en reposo durante 4 s, n = 3 | 0–16 ms | 0 ms |
| Memoria residente en reposo, n = 3 | 76,8–81,5 MB | 78,8–80,2 MB |
| Memoria privada en reposo, n = 3 | 101,4–102,5 MB | 102,1–103,4 MB |
| Ejecutable, con el runtime de C incluido en la candidata | unos 7,57 MB | 8,50 MB |

Las lecturas no cambian de forma apreciable. La CPU inicial baja porque el recuento completo ya no es automático.

| Archivo EVTX de 15 934 eventos y 21 MB | Resultado |
|---|---:|
| Primera página, n = 10 | 15,3 ms (12,3–17,6) |
| Última página, la 32, n = 10 | 5,5 ms (4,8–8,3) |
| Recuento completo, n = 10 | 365 ms (325–450) |
| Búsqueda en mensajes sin coincidencias, una muestra | 3,3 s |

| Exportación a JSON con mensajes, una muestra | Eventos | Tamaño | Tiempo |
|---|---:|---:|---:|
| System | 37 496 | 15,8 MB | 12,5 s |
| Archivo EVTX | 15 934 | 15,2 MB | 5,1 s |
| System y Application | 53 431 | 30,9 MB | 21,1 s |

Casi todo el tiempo de una exportación corresponde a los mensajes, unos 0,33 ms por evento.

### Ráfagas en directo

Un programa externo escribió 30 000 eventos sintéticos con `ReportEvent` en `Key Management Service`, un registro que estaba vacío. Los 10 000 primeros llegaron a 250 por segundo durante 40 s y los 20 000 restantes sin pausa, a 8980 por segundo durante 2,2 s. A la vez, la ventana y un segundo proceso con el mismo servicio recibían los eventos en directo.

| Medida | Resultado |
|---|---:|
| Eventos recibidos por el servicio y mostrados en el contador de la ventana | 30 000 y 30 000 |
| Eventos perdidos, duplicados o fuera de orden en el servicio | 0 |
| Mayor retraso entre la escritura y la recepción en el servicio | 208 ms |
| CPU de la ventana a 250 eventos por segundo | 141–328 ms cada 5 s |
| CPU de la ventana en el intervalo del pico | 2,34 s |
| Memoria residente de la ventana | 81,3 → 83,1 MB |
| Handles de la ventana | 399 → 395 |
| Fotogramas de más de 16 ms durante la prueba | 0 |

No hubo fallos que corregir. La prueba dura 42 s y no cubre un registro que se llena y sobrescribe eventos durante la ráfaga, varias horas de actividad ni la pausa con más de 10 000 eventos pendientes.

## Resultados con varios canales y eventos en directo

Sesión del 29 de diciembre de 2026 en el mismo equipo. Cada fila compara la versión `1513ef5` con la actual, alternando los ejecutables. Medianas y rangos de las repeticiones en caliente.

| Operación | Versión anterior | Versión actual |
|---|---:|---:|
| 512 resúmenes de System, n = 30 | 12,08 ms (8,61–16,60) | 10,38 ms (8,32–16,42) |
| Última página de System, n = 30 | 2,85 ms (2,39–4,09) | 3,37 ms (2,36–4,66) |
| Mensaje de un evento, n = 30 | 0,78 ms (0,62–1,27) | 0,67 ms (0,60–1,10) |
| 2048 eventos con mensaje, n = 10 | 542 ms (521–571) | 542 ms (528–585) |
| Arranque hasta los primeros eventos, n = 3 | 411–441 ms | 448–478 ms |
| Memoria residente en reposo, n = 3 | 71,2–71,5 MB | 77,3–82,9 MB |
| Memoria privada en reposo, n = 3 | 93,9–94,9 MB | 102,4–103,3 MB |
| CPU del proceso en los primeros 3 s, n = 3 | 0,64–0,72 s | 2,14–2,39 s |
| CPU en reposo durante 4 s, n = 3 | 0–16 ms | 0 ms |
| Ejecutable | 6 990 848 bytes | unos 7,57 MB |

Las lecturas nativas no muestran una regresión apreciable. El arranque es unos 25 ms más lento. La CPU inicial y parte de la memoria adicional proceden del recuento de System y de la consulta del tamaño de cada canal, que se ejecutan después de pedir la primera página.

Una pasada de FTS5 con un millón de documentos dio valores similares en ambas versiones, salvo en el prefijo común, con 565 ms frente a 791 ms. Tres pasadas alternadas de cada versión con 300 000 documentos no lo confirmaron: 53,3–61,6 ms en la anterior y 51,5–62,5 ms en la actual. Se atribuye a la variación del equipo.

| Todos los canales con eventos: 141 canales, 338 744 eventos | Mediana | Rango |
|---|---:|---:|
| Primera página | 93,8 ms | 85,8–113,8 ms |
| Última página, la 662 | 17,6 ms | 16,0–21,6 ms |
| Recuento completo | 2000 ms | 1931–2065 ms |
| Recuento completo solo de System, 37 496 eventos | 730 ms | 662–872 ms |

En la ventana, la primera página de todos los canales tardó entre 240 y 435 ms al abrirla por primera vez y unos 107 ms al repetirla. El modo en directo sobre todos los canales usó siete suscripciones, no consumió CPU medible en 20 s sin eventos y ocupó 82 MB residentes. Tras activarlo y desactivarlo seis veces, el proceso mantuvo 396 handles.

Quedan pendientes un registro real de un millón de eventos y otros equipos.

## Resultados con índice persistente

Una sesión del 29 de diciembre de 2026 en el mismo equipo que la sección siguiente. System contenía 37 496 eventos en 74 páginas. Las medianas y los rangos corresponden a 10 repeticiones en caliente.

| Operación nativa | Mediana | Rango |
|---|---:|---:|
| 512 resúmenes de System | 8,93 ms | 8,43–11,91 ms |
| Última página de System | 2,78 ms | 2,56–3,71 ms |
| 2048 eventos con mensaje | 492 ms | 482–515 ms |

La primera serie sobre el código anterior dio 12,3 ms para los 512 resúmenes, dentro de la variación entre sesiones, por lo que no se considera una mejora. Un programa de prueba externo comparó las alternativas en el mismo canal. Leer los primeros 64 eventos al 95 % de profundidad tardó 67,7 ms con el predicado XPath y 1,1 ms con `EvtSeek`. Formatear mensajes costó 4,1 ms por evento al abrir el proveedor cada vez y 0,26 ms con el proveedor en caché.

| Búsqueda en un millón de eventos sintéticos | Primer lote | Página de 512 |
|---|---:|---:|
| Palabra selectiva | 3,07 ms | 9,12 ms |
| Palabra común a todos | 2,51 ms | 3,90 ms |
| Frase común a todos | 2,93 ms | 4,41 ms |
| Palabra común e ID poco frecuente | 5,71 ms | 13,81 ms |
| Palabra común en el 5 % más antiguo | 83,35 ms | 86,57 ms |
| Palabra común en todo el rango de fechas | 2,88 ms | 4,43 ms |
| Prefijo común a todos | **516,37 ms** | 519,75 ms |

| Fase sobre el millón de coincidencias | Mediana |
|---|---:|
| Calcular el total | 73,6 ms |
| Recorrerlas | 85,2 ms |
| Puntuarlas con bm25 | 1185,6 ms |
| Obtener las 50 primeras por relevancia | 1198,2 ms |

La puntuación con bm25 explica casi todo el tiempo de la consulta común anterior. El visor ordena por registro y no la calcula. Un prefijo supera el objetivo cuando coincide con cientos de miles de eventos, porque FTS5 combina todas sus coincidencias antes de devolver la primera.

El índice de un millón de documentos cortos se escribió en 12,4 s y ocupó 78,7 MB. El de System, con mensajes reales, ocupó 5,5 MB.

`wintrace.exe` ocupa unos 7,0 MB con SQLite incluido, frente a 5,13 MB. En cuatro arranques tuvo eventos para dibujar entre 437 y 459 ms después de entrar en `main`. En reposo ocupó 72,8 MB residentes y 96,1 MB privados con la lista cargada, y 83,8 MB residentes tras indexar System. No consumió CPU medible en intervalos de 4 s. Durante la indexación de System no se registró ningún fotograma lento.

Una ventana vacía de eframe con el mismo controlador ocupó 118 MB residentes y 130,6 MB privados en una única medición. El objetivo de 50 MB no es alcanzable en este equipo con el método de dibujo actual.

Quedan pendientes la caché de sistema fría, otros controladores gráficos y un canal real de un millón de eventos.

## Resultados de la primera fase

Una ejecución en Windows x64, compilación del sistema `10.0.26300.0`, procesador AMD64 familia 23 modelo 8, Rust estable `1.101.0` con destino `x86_64-pc-windows-msvc` y perfil optimizado. La muestra inicial de cada serie se informa por separado. La caché del sistema operativo no se controló en esta sesión.

| Operación | Primera muestra | Mediana de 10 repeticiones | Rango de las repeticiones |
|---|---:|---:|---:|
| 512 resúmenes de System | 13,089 ms | 9,320 ms | 8,516–11,689 ms |
| Mensaje de System, ID 10016, salida UTF-8 de 679 bytes | 1,992 ms | 1,010 ms | 0,807–1,175 ms |
| FTS5, consulta selectiva `timeout`, 50 resultados | 1,941 ms | 1,664 ms | 1,428–2,136 ms |
| FTS5, consulta común `service`, 50 resultados | 1079,741 ms | 1067,116 ms | 1047,910–1500,263 ms |

La creación del índice en memoria con un millón de documentos sintéticos tardó **3,711 s**, incluida la generación de los documentos. `timeout` coincidió con 1003 documentos y `service` con el millón completo. La consulta común con ranking superó los 100 ms en todas las muestras.

`wintrace.exe` ocupó **5 140 480 bytes**. Se tomaron tres muestras de memoria del proceso de release a partir de ocho segundos después de abrir la aplicación, con la primera página de System cargada y sin un detalle seleccionado. Las tres registraron **77 811 712 bytes de working set** y **97 361 920 bytes de memoria privada** con los módulos OpenGL del sistema y del controlador NVIDIA `32.0.15.9186` cargados. El working set observado superó el objetivo de 50 MB.

Las medidas de FTS5 de esta sección corresponden a un índice en memoria con orden por relevancia, ya retirado.
