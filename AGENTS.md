# RustyEvents

Estas reglas se aplican a todo el repositorio. RustyEvents es un visor local de Windows Event Log para Windows 10 y 11 de 64 bits. Prioriza fiabilidad y precisión, rendimiento, consumo, experiencia de usuario y mantenibilidad, en ese orden.

## Desarrollo

- Usa Rust estable y las versiones resueltas en `Cargo.lock`. Consulta la documentación oficial y las licencias antes de incorporar dependencias. Registra las decisiones que afecten a plataforma, seguridad o rendimiento en [DECISIONS.md](docs/DECISIONS.md).
- Respeta las fronteras descritas en [ARCHITECTURE.md](docs/ARCHITECTURE.md). Mantén los tipos Win32 y los bloques `unsafe` en la frontera ABI. Justifica cada bloque con el contrato de vida, tamaño, alineación o propiedad que lo hace válido.
- Mantén la GUI libre de llamadas nativas de lectura y de operaciones SQLite bloqueantes. Las colas, los lotes y el estado visual deben tener límites explícitos. Preserva orden, identidad y cancelación al modificar la paginación.
- Usa exclusivamente las API nativas de Windows Event Log para consultar registros. El proceso opera en solo lectura, con los permisos del token actual. Quedan fuera del producto la elevación automática, PowerShell, CMD, WMI o wevtutil como intermediarios, los servicios externos y la telemetría.
- Evita escribir eventos, mensajes o XML en los diagnósticos. La copia explícita al portapapeles es una acción del usuario. Mantén cualquier almacenamiento fuera de la ruta habitual de lectura y documenta qué datos guarda.
- Define el texto visible en `src/ui/text.rs` para facilitar un catálogo en español e inglés. Muestra los códigos nativos conservados por el adaptador cuando ayuden a diagnosticar un fallo.
- Conserva la carpeta `%LOCALAPPDATA%\WinTrace` y las variables `WINTRACE_*`, del nombre anterior del proyecto. La [decisión 023](docs/DECISIONS.md) explica el motivo.
- Mantén `README.md` en inglés y `README.es.md` en español con la misma información esencial.
- Documenta las API públicas, conserva pruebas de integración de solo lectura y actualiza la documentación y el historial cuando cambie el contrato. Los datos sintéticos tienen cabida en pruebas y benchmarks identificados.

## Verificación

Ejecuta `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` y `cargo build --release`. Verifica la ventana mediante `cargo run` en Windows cuando el entorno lo permita. Registra resultados de rendimiento reproducibles en [BENCHMARKS.md](docs/BENCHMARKS.md) e identifica las mediciones pendientes.
