# Historial de cambios

## 0.1.0-rc.2 · Sin publicar

- El proyecto pasa a llamarse RustyEvents. Las preferencias y los índices de WinTrace se conservan. El ejecutable es ahora `rustyevents.exe`.
- El paquete incluye las licencias del software de terceros.
- Interfaz rediseñada: barra de herramientas con iconos, árbol de registros, tabla y panel de detalle ajustable, con tema claro y oscuro.
- Árbol con todos los registros del equipo en la jerarquía del Visor de eventos, incluidos los de otros fabricantes, los vacíos, los desactivados y los que no permiten el acceso, con su estado.
- Registros analíticos y de depuración visibles a elección, búsqueda de registros por nombre o ruta y carpetas abiertas recordadas entre sesiones.
- Un clic abre un registro. La selección múltiple se activa con su botón o con `Ctrl`.
- Nombres de los registros en el idioma elegido, con el original siempre disponible.
- Columna de categoría de la tarea.
- Fechas en la hora local de Windows, con el horario de verano de cada año, o en UTC si se elige en Opciones. Los filtros usan la misma zona. Las exportaciones y el XML siguen en UTC.
- Pestañas General, Detalles y XML. Detalles presenta todos los campos del evento sin leer el XML.
- Menú Análisis con estadísticas, agrupación, correlación temporal e índices.
- Atajos de teclado para las acciones principales y menús contextuales en el árbol y la tabla.
- El ejecutable distribuido no contiene rutas del equipo en el que se compiló.
- Los índices creados con una versión anterior se reconstruyen una vez, al abrir la aplicación.

## 0.1.0-rc.1 · Sin publicar

- Archivos EVTX locales con los mismos filtros, agrupación y detalles que un canal.
- Exportación a CSV y JSON de todos los resultados o de los eventos seleccionados, con progreso y cancelación.
- Interfaz en español e inglés, según el idioma de Windows o el que elija el usuario.
- Preferencias entre sesiones: idioma, resumen automático, canales, ventana y paneles.
- El resumen de coincidencias se calcula bajo demanda. La CPU del arranque se reduce a menos de la mitad.
- Un proceso elevado no lee ni escribe índices ni preferencias. Un canal que pasa a ser restringido pierde su índice aunque esté en pausa o no reciba eventos.
- El ejecutable no necesita el paquete redistribuible de Visual C++.
- Controles accesibles para lectores de pantalla, cabecera adaptada a ventanas estrechas y textos con puntos suspensivos en vez de cortados.
- Primer visor nativo con enumeración de canales, consultas de solo lectura y estados de acceso restringido.
- Lista virtualizada, paginación, carga progresiva, filtros por ID y nivel, y cancelación.
- Mensajes de proveedores y XML solicitados bajo demanda.
- Diagnósticos locales, pruebas contra los registros de Windows y benchmarks de lectura y FTS5.
- Búsqueda en mensajes con un índice local por canal que el usuario activa y elimina, actualización incremental en segundo plano y límites configurables.
- Filtros por proveedor, equipo y fechas, también desde el menú contextual de cada fila.
- Paginación con `EvtSeek`, con un coste independiente de la profundidad.
- Índices con permisos propios. Security y los demás canales restringidos no se pueden indexar.
- Panel de índices con estado, tamaño, pausa y eliminación por canal.
- Consulta de uno, varios o todos los canales a la vez, en orden cronológico y con el canal de cada evento.
- Total de coincidencias, distribución por nivel y línea temporal.
- Modo en directo con pausa, filtros activos y aviso de eventos nuevos.
- Agrupación de eventos repetidos con recuento, primera y última aparición.
- Eventos cercanos en el tiempo en todos los canales y regreso a la consulta anterior.
- El ejecutable de distribución ya no abre una ventana de consola.
