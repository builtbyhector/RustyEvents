# RustyEvents

**Windows ya apuntó qué falló. RustyEvents te ayuda a encontrar dónde.**

[**Descargar para Windows (ZIP)**](https://github.com/builtbyhector/RustyEvents/releases/download/v0.1.0-rc.2/RustyEvents-0.1.0-rc.2-windows-x64.zip) · [Todas las versiones](https://github.com/builtbyhector/RustyEvents/releases) · [Read in English](README.md)

Visor de eventos local, de solo lectura y de código abierto para Windows. Consulta los registros del sistema y archivos EVTX con una interfaz de escritorio en español e inglés, todos los registros en su jerarquía original, búsqueda en varios a la vez, eventos en directo, agrupación de los repetidos y exportación a CSV y JSON.

Es para administradores de sistemas, personal de soporte, desarrolladores y cualquiera que haya abierto el Visor de eventos, visto una pared roja y vuelto a cerrarlo con disimulo.

![RustyEvents con el registro Sistema, las estadísticas, la línea temporal y los detalles de un evento](docs/images/rustyevents.png)

(Sí, la advertencia de la captura es DistributedCOM 10016. Siempre es DistributedCOM 10016.)

Versión actual: **0.1.0-rc.2**, candidata a la beta pública v0.1.0. Consulta las [limitaciones conocidas](#limitaciones-conocidas).

## Descargar y abrir

[Descarga el ZIP](https://github.com/builtbyhector/RustyEvents/releases/download/v0.1.0-rc.2/RustyEvents-0.1.0-rc.2-windows-x64.zip), extráelo donde quieras y abre `rustyevents.exe`. No necesita instalación. Junto al ZIP se publica su SHA-256, que puedes comparar con el resultado de `Get-FileHash` en PowerShell.

Requiere Windows 10 u 11 de 64 bits y un controlador gráfico con OpenGL. El desarrollo y las pruebas se han hecho solo en Windows 11.

La ventana abre el registro **Sistema** y descubre los demás en segundo plano. El acceso a cada uno depende de los permisos de la cuenta actual. Windows puede denegar **Seguridad** u otros registros. El visor muestra el motivo junto al código nativo.

## Elegir registros

El panel izquierdo tiene la misma jerarquía que el Visor de eventos de Windows:

- **Búsqueda global** reúne todos los registros que tu cuenta puede leer.
- **Registros de Windows** contiene Aplicación, Seguridad, Instalación, Sistema y Eventos reenviados.
- **Registros de aplicaciones y servicios** contiene todos los demás registros del equipo, incluidos los de otros fabricantes, en las carpetas de su proveedor.
- **Archivos EVTX** contiene los archivos que has abierto.

Pulsa un registro para verlo. Para reunir varios, activa la **selección múltiple** junto al buscador y marca sus casillas, o pulsa cada uno con `Ctrl`. Los resultados se ordenan por fecha e indican el registro de cada evento.

El buscador del árbol acepta partes del nombre original, del nombre traducido o de la ruta, por ejemplo `windows\dns`. Al dejar el puntero sobre un registro aparecen su nombre original y su estado. Los registros vacíos, desactivados o sin acceso se muestran atenuados con el motivo. RustyEvents nunca los activa ni los modifica.

Los registros analíticos y de depuración están ocultos al principio, como en el visor de Windows. El pie del panel indica cuántos faltan y **Mostrar todos** los añade. El botón de opciones del árbol permite ocultarlos de nuevo, ocultar también los vacíos y expandir o contraer todas las carpetas.

## Filtrar y explorar

**Filtrar** permite acotar por ID, nivel, origen, equipo y fechas. El origen y el equipo se comparan completos, sin distinguir mayúsculas. Las fechas se escriben como `AAAA-MM-DD` o `AAAA-MM-DD hh:mm`, en la zona horaria que indica el campo, e incluyen el día o el minuto indicado. Con el botón derecho sobre una fila puedes copiarla, filtrar por sus valores, ver los eventos cercanos o exportar la selección.

El menú **Análisis** reúne las funciones avanzadas:

- **Estadísticas.** Muestra el total, los eventos por nivel y una línea temporal. Pulsa un nivel para filtrar por él, o pulsa y arrastra sobre las barras para acotar las fechas. Requiere leer todas las coincidencias, así que solo se calculan cuando las pides, salvo que actives **Calcular siempre las estadísticas**.
- **Agrupar eventos repetidos.** Reúne los iguales con su número de apariciones y la fecha del primero y el último. Pulsa un grupo para ver todos sus eventos.
- **Correlación temporal.** Muestra lo que ocurrió 1, 5 o 30 minutos antes y después del evento seleccionado, en los registros con eventos que tu cuenta puede leer. Pueden faltar los restringidos y los analíticos o de depuración que Windows no permite leer. Si el evento procede de un archivo EVTX, solo busca en los archivos EVTX abiertos.
- **Índices de búsqueda.** Gestiona los índices que usa la búsqueda en mensajes.

**En directo** añade los eventos nuevos que cumplen los filtros. Puedes pausar la lista y reanudarla sin perder los que lleguen mientras tanto. La flecha de la barra vuelve a la consulta anterior.

Los resultados se dividen en páginas de hasta 512 eventos. El panel inferior muestra el evento seleccionado en tres pestañas: **General**, con el mensaje y las propiedades, **Detalles**, con todos sus campos, y **XML**. Arrastra su borde para cambiar la altura.

| Atajo | Acción |
|---|---|
| `F5` | Actualizar |
| `Ctrl+F` | Buscar en los mensajes |
| `Ctrl+Mayús+F` | Búsqueda global |
| `Ctrl+L` | Buscar un registro en el árbol |
| `Ctrl+Mayús+L` | Mostrar u ocultar los filtros |
| `Ctrl+O` | Abrir archivos EVTX |
| `Ctrl+S` | Exportar todos los resultados a CSV |
| `Ctrl+E`, `Ctrl+G`, `Ctrl+D`, `Ctrl+I` | Estadísticas, agrupar, en directo e índices |
| `Alt+Izquierda` | Volver |
| `Ctrl+Re Pág`, `Ctrl+Av Pág` | Página más reciente o más antigua |
| `Ctrl+1`, `Ctrl+2`, `Ctrl+3` | General, Detalles y XML |
| `Ctrl+C` | Copiar la pestaña visible |

Las flechas, `Re Pág`, `Av Pág`, `Inicio` y `Fin` recorren los eventos. En el árbol, las flechas izquierda y derecha cierran y abren carpetas. **Opciones** contiene esta misma lista.

## Abrir archivos EVTX

**Abrir archivo EVTX…** añade uno o varios archivos al panel izquierdo. Se consultan como un registro más, también junto a otros, sin copiarlos ni modificarlos. Admiten los mismos filtros, la agrupación y la exportación. La búsqueda en mensajes no usa índice y lee el archivo completo si hay pocas coincidencias. RustyEvents no recuerda qué archivos has abierto.

Los mensajes de un archivo de otro equipo solo aparecen si sus proveedores están instalados en este o si el archivo se guardó con la información para mostrarlo. En otro caso queda disponible el XML.

## Exportar

El menú **Exportar** guarda en CSV o JSON todos los resultados de la consulta, no solo la página visible, o los eventos seleccionados. Selecciona varios con `Ctrl` o `Mayús` al pulsar las filas, o con `Mayús` y las flechas. La selección abarca una página.

Cada evento incluye `time_utc`, `level`, `level_name`, `event_id`, `provider`, `channel`, `record_id`, `computer`, `source_file` y `message`. Estos nombres no cambian con el idioma. El CSV usa UTF-8 y comas. Si un texto empieza por `=`, `+`, `-` o `@`, se le antepone un apóstrofo para que una hoja de cálculo no lo ejecute como fórmula. El archivo elegido solo se reemplaza cuando la exportación termina.

## Idioma, tema y preferencias

La interfaz sigue el tema claro u oscuro de Windows y usa español si es el idioma de Windows, e inglés en los demás casos. Puedes elegir otro tema u otro idioma en **Opciones**. Windows determina el idioma de los mensajes de los eventos.

Las fechas y horas se muestran y se escriben en la hora local de Windows. En **Opciones** puedes elegir UTC. La hora de cada evento sigue las reglas de horario de verano de su propio año. Al cambiar de zona, los filtros conservan el mismo intervalo. Cuando el reloj se atrasa, una hora se repite: el panel General muestra el desfase, por ejemplo `UTC+01:00`, y un filtro abarca las dos pasadas salvo que lo añadas a la fecha, como en `2026-10-25 02:30 +01:00`. El XML, la pestaña Detalles y las exportaciones conservan UTC.

RustyEvents recuerda el idioma, el tema, la zona horaria elegida, las estadísticas, los registros elegidos, las carpetas abiertas del árbol y el tamaño de la ventana y sus paneles en `%LOCALAPPDATA%\WinTrace\preferences.txt`. No guarda búsquedas, filtros ni rutas de archivos. Borra ese archivo para volver a los valores iniciales. La carpeta conserva el nombre anterior del proyecto, WinTrace, para no perder las preferencias ni los índices existentes.

## Ejecutar como administrador

RustyEvents nunca pide elevación. Si lo abres como administrador puedes leer Security y otros canales restringidos, pero los índices y las preferencias quedan desactivados en esa sesión. Se guardan en tu perfil, donde los demás programas de tu cuenta pueden escribir, y un proceso elevado no debe confiar en su contenido.

## Buscar en los mensajes

La búsqueda en mensajes necesita un índice por canal. Escribe en el cuadro superior y pulsa **Indexar**, o abre **Análisis > Índices de búsqueda** para preparar los canales seleccionados. RustyEvents trabaja en segundo plano y añade los eventos nuevos cada minuto mientras está abierto. Escribe varias palabras para exigir todas, `"una frase"` para exigirla en ese orden o `prefijo*` para buscar por el comienzo de una palabra. Las búsquedas ignoran mayúsculas y tildes y admiten los demás filtros.

El índice se guarda en `%LOCALAPPDATA%\WinTrace\index`, con un archivo por canal. Contiene las palabras de los mensajes con su posición y el ID, nivel, fecha, proveedor, equipo y categoría de cada evento. El texto original no se guarda como tal, aunque buena parte puede reconstruirse a partir de las palabras. Solo tu cuenta, los administradores y el sistema pueden abrir estos archivos. RustyEvents no indexa Security ni otros canales con acceso restringido, porque el índice quedaría menos protegido que el registro. El panel **Índices de búsqueda** muestra el tamaño de cada uno y permite pausarlo o eliminar sus archivos.

| Variable de entorno | Límite por canal | Valor inicial |
|---|---|---:|
| `WINTRACE_INDEX_MAX_EVENTS` | Eventos más recientes que se conservan | 1 000 000 |
| `WINTRACE_INDEX_MAX_MB` | Tamaño de la base de datos | 1024 |
| `WINTRACE_INDEX_CACHE_MB` | Caché en memoria de cada conexión | 8 |

## Privacidad y diagnóstico

RustyEvents no tiene telemetría, cuentas ni servicios en línea, y no se conecta a internet. Sin índices activados, el visor procesa los eventos solo en memoria. Los diagnósticos internos van a stderr y registran estados técnicos y códigos de error. Activa `WINTRACE_DEBUG=1` en el entorno si necesitas los tiempos de arranque y de las consultas o más detalle sobre un error de renderizado. El ejecutable de distribución no abre consola, así que redirige la salida a un archivo: `rustyevents.exe 2> diagnostico.txt`.

## Limitaciones conocidas

- La memoria residente en reposo ronda los 80 MB.
- La búsqueda `prefijo*` tarda cerca de 0,5 s cuando coincide con un millón de eventos.
- Security y los demás canales restringidos no admiten búsqueda en mensajes.
- Los registros analíticos y de depuración aparecen en el árbol, pero Windows puede rechazar su lectura.
- Los nombres de las carpetas proceden de los títulos de los proveedores. Si dos comparten título, RustyEvents reúne sus registros en una carpeta y el visor de Windows crea dos. Un título traducido que no conserva la forma `Empresa-Producto-Componente` se sustituye por el nombre original del proveedor.
- Al elegir un idioma distinto al de Windows, los títulos de proveedores y las categorías sin traducción conservan el idioma disponible.
- Un filtro con muy pocas coincidencias recorre el canal completo.
- Las páginas posteriores de una búsqueda dentro de un archivo EVTX repiten la lectura desde el principio.
- Un archivo EVTX que reúne varios canales se muestra en el orden en que se guardó. La columna de canal indica el archivo y el canal original aparece en el XML y en la exportación.
- La selección múltiple abarca una sola página.
- El modo en directo conserva las 10 000 filas más recientes.
- El ejecutable no está firmado, así que Windows puede advertir al abrirlo.

## Compilar y verificar

Necesitas Rust estable para `x86_64-pc-windows-msvc`, con Cargo, rustfmt y Clippy, y Visual Studio Build Tools con la carga de trabajo de escritorio con C++ y un Windows SDK. `cargo run` abre la aplicación.

```text
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
cargo build --release
```

Para distribuir una versión, usa el script de empaquetado:

```powershell
powershell -ExecutionPolicy Bypass -File scripts\package.ps1
```

Compila la versión de `Cargo.toml` y deja en `dist` la carpeta, el ZIP y su SHA-256, con las licencias de las dependencias. El ejecutable de `cargo build --release` contiene rutas del equipo de compilación, incluido el nombre de usuario. El script las sustituye y se detiene si queda alguna.

Las pruebas de integración leen eventos existentes del equipo. La prueba de detalles necesita que System contenga al menos un evento. Una prueba adicional comprueba el comportamiento elevado y se ejecuta desde un terminal de administrador con `cargo test --test windows_eventlog -- --ignored`.

Las pruebas del índice usan archivos temporales y los eliminan al terminar. Consulta la [arquitectura](docs/ARCHITECTURE.md), las [decisiones técnicas](docs/DECISIONS.md), el [plan de desarrollo](docs/ROADMAP.md) y la [metodología de benchmarks](docs/BENCHMARKS.md).

## Desarrollo asistido por IA

RustyEvents se desarrolla con ayuda de IA. Claude Code ha escrito buena parte del código y de la documentación bajo la dirección del responsable del proyecto, y los commits lo indican.

## Licencia

[MIT](LICENSE). El paquete incluye las licencias del software de terceros que contiene el ejecutable.
