# WinTrace

Visor de eventos local y de código abierto para Windows. Consulta los registros del sistema y archivos EVTX con una interfaz de escritorio en español e inglés, búsqueda en varios canales, eventos en directo, agrupación de los repetidos y exportación a CSV y JSON.

Versión actual: **0.1.0-rc.1**, candidata a la beta pública v0.1.0. Consulta las [limitaciones conocidas](#limitaciones-conocidas).

## Requisitos

- Windows 10 u 11 de 64 bits.
- Rust estable para `x86_64-pc-windows-msvc`, con Cargo, rustfmt y Clippy.
- Visual Studio Build Tools con la carga de trabajo de escritorio con C++ y un Windows SDK.

## Ejecutar

```text
cargo run
```

La ventana abre **System** y descubre los demás canales en segundo plano. Los accesos a **Application** y **Security** usan los permisos de la cuenta actual. Windows puede denegar el acceso a Security u otros canales. El visor muestra el motivo junto al código nativo.

## Elegir canales

El panel izquierdo muestra los canales con eventos y su número de registros. Pulsa un nombre para ver solo ese canal o marca varias casillas para reunirlos. **Todos los canales** incluye los que tu cuenta puede leer. Los resultados se ordenan por fecha e indican el canal de cada evento.

## Filtrar y explorar

**Filtros** permite acotar por ID, nivel, proveedor, equipo y fechas. El proveedor y el equipo se comparan completos, sin distinguir mayúsculas. Las fechas se escriben en UTC como `AAAA-MM-DD` o `AAAA-MM-DD hh:mm` e incluyen el día o el minuto indicado. Con el botón derecho sobre una fila puedes filtrar por sus valores.

- **Calcular resumen.** Muestra el total, los eventos por nivel y una línea temporal. Pulsa un nivel para filtrar por él, o pulsa y arrastra sobre las barras para acotar las fechas. Requiere leer todas las coincidencias, así que solo se calcula cuando lo pides. El menú **Opciones** permite hacerlo siempre.
- **Agrupar.** Reúne los eventos repetidos con su número de apariciones y la fecha de la primera y la última. Pulsa un grupo para ver todos sus eventos.
- **En directo.** Añade los eventos nuevos que cumplen los filtros. Puedes pausar la lista y reanudarla sin perder los que lleguen mientras tanto.
- **Eventos cercanos.** Desde el detalle de un evento, muestra lo que ocurrió 1, 5 o 30 minutos antes y después en todos los canales.
- **Volver.** Recupera la consulta anterior.

Los resultados se dividen en páginas de hasta 512 eventos. Al seleccionar una fila puedes consultar su mensaje, ver el XML original y copiar la sección elegida. `Ctrl+F` lleva a la búsqueda, `F5` actualiza y las flechas cambian el evento seleccionado.

## Abrir archivos EVTX

**Abrir archivo EVTX…** añade uno o varios archivos al panel izquierdo. Se consultan como un canal más, también junto a otros, sin copiarlos ni modificarlos. Admiten los mismos filtros, la agrupación y la exportación. La búsqueda en mensajes no usa índice y lee el archivo completo si hay pocas coincidencias. WinTrace no recuerda qué archivos has abierto.

Los mensajes de un archivo de otro equipo solo aparecen si sus proveedores están instalados en este o si el archivo se guardó con la información para mostrarlo. En otro caso queda disponible el XML.

## Exportar

El menú **Exportar** guarda en CSV o JSON todos los resultados de la consulta, no solo la página visible, o los eventos seleccionados. Selecciona varios con `Ctrl` o `Mayús` al pulsar las filas, o con `Mayús` y las flechas. La selección abarca una página.

Cada evento incluye `time_utc`, `level`, `level_name`, `event_id`, `provider`, `channel`, `record_id`, `computer`, `source_file` y `message`. Estos nombres no cambian con el idioma. El CSV usa UTF-8 y comas. Si un texto empieza por `=`, `+`, `-` o `@`, se le antepone un apóstrofo para que una hoja de cálculo no lo ejecute como fórmula. El archivo elegido solo se reemplaza cuando la exportación termina.

## Idioma y preferencias

La interfaz usa español si es el idioma de Windows, e inglés en los demás casos. Puedes elegir otro en **Opciones**. Windows determina el idioma de los mensajes de los eventos.

WinTrace recuerda el idioma, el resumen automático, los canales elegidos y el tamaño de la ventana y sus paneles en `%LOCALAPPDATA%\WinTrace\preferences.txt`. No guarda búsquedas, filtros ni rutas de archivos. Borra ese archivo para volver a los valores iniciales.

## Ejecutar como administrador

WinTrace nunca pide elevación. Si lo abres como administrador puedes leer Security y otros canales restringidos, pero los índices y las preferencias quedan desactivados en esa sesión. Se guardan en tu perfil, donde los demás programas de tu cuenta pueden escribir, y un proceso elevado no debe confiar en su contenido.

## Buscar en los mensajes

La búsqueda en mensajes necesita un índice por canal. Escribe en el cuadro superior y pulsa **Indexar**, o abre **Índices** para preparar los canales seleccionados. WinTrace trabaja en segundo plano y añade los eventos nuevos cada minuto mientras está abierto. Escribe varias palabras para exigir todas, `"una frase"` para exigirla en ese orden o `prefijo*` para buscar por el comienzo de una palabra. Las búsquedas ignoran mayúsculas y tildes y admiten los demás filtros.

El índice se guarda en `%LOCALAPPDATA%\WinTrace\index`, con un archivo por canal. Contiene las palabras de los mensajes con su posición y el ID, nivel, fecha, proveedor y equipo de cada evento. El texto original no se guarda como tal, aunque buena parte puede reconstruirse a partir de las palabras. Solo tu cuenta, los administradores y el sistema pueden abrir estos archivos. WinTrace no indexa Security ni otros canales con acceso restringido, porque el índice quedaría menos protegido que el registro. El panel **Índices** muestra el tamaño de cada uno y permite pausarlo o eliminar sus archivos.

| Variable de entorno | Límite por canal | Valor inicial |
|---|---|---:|
| `WINTRACE_INDEX_MAX_EVENTS` | Eventos más recientes que se conservan | 1 000 000 |
| `WINTRACE_INDEX_MAX_MB` | Tamaño de la base de datos | 1024 |
| `WINTRACE_INDEX_CACHE_MB` | Caché en memoria de cada conexión | 8 |

## Diagnóstico

Sin índices activados, el visor procesa los eventos solo en memoria. Los diagnósticos internos van a stderr y registran estados técnicos y códigos de error. Activa `WINTRACE_DEBUG=1` en el entorno si necesitas los tiempos de arranque y de las consultas o más detalle sobre un error de renderizado. El ejecutable de distribución no abre consola, así que redirige la salida a un archivo: `wintrace.exe 2> diagnostico.txt`.

## Limitaciones conocidas

- La memoria residente en reposo ronda los 80 MB, en su mayor parte del controlador OpenGL.
- La búsqueda `prefijo*` tarda cerca de 0,5 s cuando coincide con un millón de eventos.
- Security y los demás canales restringidos no admiten búsqueda en mensajes.
- Los canales Analytic y Debug pueden rechazar la lectura.
- Un filtro con muy pocas coincidencias recorre el canal completo.
- Las páginas posteriores de una búsqueda dentro de un archivo EVTX repiten la lectura desde el principio.
- Un archivo EVTX que reúne varios canales se muestra en el orden en que se guardó. La columna de canal indica el archivo y el canal original aparece en el XML y en la exportación.
- La selección múltiple abarca una sola página.
- El modo en directo conserva las 10 000 filas más recientes.
- Las fechas se muestran y se escriben en UTC.
- El ejecutable no está firmado, así que Windows puede advertir al abrirlo.

## Compilar y verificar

```text
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
cargo build --release
```

El ejecutable de distribución se genera en `target/release/wintrace.exe`. Las pruebas de integración leen eventos existentes del equipo. La prueba de detalles necesita que System contenga al menos un evento. Una prueba adicional comprueba el comportamiento elevado y se ejecuta desde un terminal de administrador con `cargo test --test windows_eventlog -- --ignored`.

Las pruebas del índice usan archivos temporales y los eliminan al terminar. Consulta la [arquitectura](docs/ARCHITECTURE.md), las [decisiones técnicas](docs/DECISIONS.md), el [plan de desarrollo](docs/ROADMAP.md) y la [metodología de benchmarks](docs/BENCHMARKS.md).

Licencia [MIT](LICENSE).
