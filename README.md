# WinTrace

Visor de eventos local y de código abierto para Windows. Consulta los registros del sistema con una interfaz de escritorio en español, carga progresiva y búsqueda en los mensajes.

## Requisitos

- Windows 10 u 11 de 64 bits.
- Rust estable para `x86_64-pc-windows-msvc`, con Cargo, rustfmt y Clippy.
- Visual Studio Build Tools con la carga de trabajo de escritorio con C++ y un Windows SDK.

## Ejecutar

```text
cargo run
```

La ventana abre **System** y descubre los demás canales en segundo plano. Los accesos a **Application** y **Security** usan los permisos de la cuenta actual. Windows puede denegar el acceso a Security u otros canales. El visor muestra el motivo junto al código nativo.

Filtra por ID de evento, nivel, proveedor, equipo o fechas y pulsa **Aplicar**. El proveedor y el equipo se comparan completos, sin distinguir mayúsculas. Con el botón derecho sobre una fila puedes filtrar por sus valores. Las fechas se escriben en UTC como `AAAA-MM-DD` o `AAAA-MM-DD hh:mm` e incluyen el día o el minuto indicado. **Más antiguos** y **Más recientes** recorren los resultados en páginas de hasta 512 eventos. **Actualizar** vuelve al inicio con el filtro aplicado. Al seleccionar una fila puedes consultar su mensaje, ver el XML original y copiar la sección elegida. Las horas de la lista se muestran en UTC.

## Buscar en los mensajes

La búsqueda en mensajes necesita un índice por canal. Pulsa **Indexar este canal** para crearlo. WinTrace lo prepara en segundo plano y añade los eventos nuevos cada minuto mientras está abierto. Escribe varias palabras para exigir todas, `"una frase"` para exigirla en ese orden o `prefijo*` para buscar por el comienzo de una palabra. Las búsquedas ignoran mayúsculas y tildes, admiten los demás filtros y muestran primero los eventos más recientes.

El índice se guarda en `%LOCALAPPDATA%\WinTrace\index`, con un archivo por canal. Contiene las palabras de los mensajes con su posición y el ID, nivel, fecha, proveedor y equipo de cada evento. El texto original no se guarda como tal, aunque buena parte puede reconstruirse a partir de las palabras. Solo tu cuenta, los administradores y el sistema pueden abrir estos archivos. WinTrace no indexa Security ni otros canales con acceso restringido, porque el índice quedaría menos protegido que el registro. **Eliminar índice** borra los archivos del canal.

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
