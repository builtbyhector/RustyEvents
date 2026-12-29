# Hoja de ruta

## Cimientos

- Consulta local de uno, varios o todos los canales Windows con permisos existentes.
- Eventos en directo, agrupación, línea temporal y eventos cercanos.
- Paginación en ambas direcciones, virtualización de listas y filtros por ID, nivel, proveedor, equipo y fechas.
- Detalle diferido con mensaje localizado por Windows y XML original.
- Búsqueda en mensajes con índice local por canal, actualización incremental y límites configurables.
- Diagnóstico local y pruebas nativas.

## Siguiente fase

- Validar versiones de Windows 10 y 11, equipos con controladores gráficos distintos y cuentas con acceso restringido.
- Reducir el coste de los filtros nativos de baja selectividad, que recorren el canal completo.
- Extender el soporte de canales Analytic y Debug y definir los estados visibles para canales deshabilitados.
- Incorporar catálogo inglés, navegación de teclado y pruebas con tecnologías de asistencia.

## Búsqueda indexada

- Conservar la cola de indexación al cerrar la aplicación. Los canales que aún no han empezado hay que volver a indexarlos.
- Buscar en Security con un almacenamiento que conserve los permisos del registro.
- Medir un canal real de un millón de eventos.

## Aplazado por decisión del proyecto

- **Memoria residente superior a 50 MB.** La mayor parte corresponde al controlador OpenGL y reducirla exige otro motor gráfico. No se cambiará en esta fase.
- **Prefijos muy comunes.** `prefijo*` tarda cerca de 0,5 s cuando coincide con un millón de eventos, porque FTS5 combina todas las coincidencias antes de devolver la primera. No bloquea el desarrollo.
