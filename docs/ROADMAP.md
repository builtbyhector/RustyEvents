# Hoja de ruta

## Cimientos

- Consulta local de uno, varios o todos los canales Windows con permisos existentes.
- Árbol completo de registros, con el estado de cada uno, y tema claro y oscuro.
- Eventos en directo, agrupación, línea temporal y eventos cercanos.
- Paginación en ambas direcciones, virtualización de listas y filtros por ID, nivel, proveedor, equipo y fechas.
- Detalle diferido con mensaje localizado por Windows y XML original.
- Búsqueda en mensajes con índice local por canal, actualización incremental y límites configurables.
- Archivos EVTX, exportación a CSV y JSON, interfaz en español e inglés y preferencias.
- Diagnóstico local y pruebas nativas.

## Lanzamiento de v0.1.0 Public Beta

Las funciones de esta versión están cerradas. Falta validar y preparar la publicación.

- Comparar el rendimiento con el Visor de eventos de Windows y FullEventLogView.
- Ejecutar la prueba elevada y usar la aplicación como administrador.
- Reunir los avisos de licencia de las dependencias que se distribuyen en el ejecutable.
- Añadir icono e información de versión al ejecutable, y decidir si se firma.
- Preparar un README en inglés.

## Después de la beta

- Validar versiones de Windows 10 y 11, equipos con controladores gráficos distintos y cuentas con acceso restringido.
- Reducir el coste de los filtros nativos de baja selectividad, que recorren el canal completo.
- Extender la lectura de canales Analytic y Debug.
- Probar la interfaz con un lector de pantalla y completar el uso con teclado, por ejemplo el menú contextual.

## Búsqueda indexada

- Conservar la cola de indexación al cerrar la aplicación. Los canales que aún no han empezado hay que volver a indexarlos.
- Buscar en Security con un almacenamiento que conserve los permisos del registro.
- Medir un canal real de un millón de eventos.

## Aplazado por decisión del proyecto

- **Memoria residente superior a 50 MB.** La mayor parte corresponde al controlador OpenGL y reducirla exige otro motor gráfico. No se cambiará en esta fase.
- **Prefijos muy comunes.** `prefijo*` tarda cerca de 0,5 s cuando coincide con un millón de eventos, porque FTS5 combina todas las coincidencias antes de devolver la primera. No bloquea el desarrollo.
