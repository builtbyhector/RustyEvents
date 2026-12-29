# Historial de cambios

## Sin publicar

- Primer visor nativo de WinTrace con enumeración de canales, consultas de solo lectura y estados de acceso restringido.
- Lista virtualizada, paginación, carga progresiva, filtros por ID y nivel, y cancelación.
- Mensajes de proveedores y XML solicitados bajo demanda.
- Diagnósticos locales, pruebas contra los registros de Windows y benchmarks de lectura y FTS5.
- Búsqueda en mensajes con un índice local por canal que el usuario activa y elimina, actualización incremental en segundo plano y límites configurables.
- Filtros por proveedor, equipo y fechas, también desde el menú contextual de cada fila.
- Paginación con `EvtSeek`, con un coste independiente de la profundidad.
- Índices con permisos propios. Security y los demás canales restringidos no se pueden indexar.
- Pausa de índices por canal y consulta de su tamaño.
- El ejecutable de distribución ya no abre una ventana de consola.
