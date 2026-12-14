
## v1.1

- Pestaña **Verificar disco**: mapa de superficie en vivo (ceros / 0xFF / disperso / datos / ilegible), veredicto animado, estadísticas, entropía, SHA-256 y muestras hex. Tras un borrado, *Verificar ahora* la abre ya iniciada.
- **Recuperación**: radar de escaneo, árbol de carpetas, filtros, vista lista/cuadrícula, vista previa y acciones: este archivo / seleccionados / filtrados / todo.
- **Modo real** y **Desbloquear**: ver SECURITY.md.

## v1.2

- **Diálogo de privilegios** al arrancar sin helper (Linux): *Aceptar y continuar* (polkit) o *Usar mi contraseña de sudo* (formulario en el propio diálogo). La GUI no se lanza sola con privilegios; solo se eleva el helper. Errores claros: cancelado, contraseña incorrecta, sin agente, no autorizado.
- **Hot-plug**: la lista se sondea cada pocos segundos y solo se actualiza si cambia; aviso (toast) al aparecer o desaparecer un disco.
- **Etiquetas y consejos por tipo de disco**; el asistente de borrado avisa si el método elegido no es el adecuado y ofrece «usar el recomendado».
- **Salud (SMART)** e **informe de hardware** por disco, bajo demanda.
