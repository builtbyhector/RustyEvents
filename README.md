# WinTrace

Visor de eventos local y de código abierto para Windows. Consulta los registros del sistema con una interfaz de escritorio en español, búsqueda en varios canales, eventos en directo y agrupación de los repetidos.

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

- **Resumen.** Muestra el total, los eventos por nivel y una línea temporal. Pulsa un nivel para filtrar por él, o pulsa y arrastra sobre las barras para acotar las fechas.
- **Agrupar.** Reúne los eventos repetidos con su número de apariciones y la fecha de la primera y la última. Pulsa un grupo para ver todos sus eventos.
- **En directo.** Añade los eventos nuevos que cumplen los filtros. Puedes pausar la lista y reanudarla sin perder los que lleguen mientras tanto.
- **Eventos cercanos.** Desde el detalle de un evento, muestra lo que ocurrió 1, 5 o 30 minutos antes y después en todos los canales.
- **Volver.** Recupera la consulta anterior.

Los resultados se dividen en páginas de hasta 512 eventos. Al seleccionar una fila puedes consultar su mensaje, ver el XML original y copiar la sección elegida. `Ctrl+F` lleva a la búsqueda, `F5` actualiza y las flechas cambian el evento seleccionado.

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

## Compilar y verificar

```text
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
cargo build --release
```

El ejecutable de distribución se genera en `target/release/wintrace.exe`. Las pruebas de integración leen eventos existentes del equipo. La prueba de detalles necesita que System contenga al menos un evento.

Las pruebas del índice usan archivos temporales y los eliminan al terminar. Consulta la [arquitectura](docs/ARCHITECTURE.md), las [decisiones técnicas](docs/DECISIONS.md), el [plan de desarrollo](docs/ROADMAP.md) y la [metodología de benchmarks](docs/BENCHMARKS.md).

Licencia [MIT](LICENSE).
