
## Comprobar un borrado y explorar lo borrado (v1.1)

1. Activa **Modo real** (pide contraseña de administrador/UAC) y borra con *ceros*.
2. Pulsa **Verificar ahora**: debe aparecer **DISCO LIMPIO** con el mapa totalmente verde y el SHA-256 de la superficie.
3. En **Recuperación** elige un disco, escanea, navega por carpetas, previsualiza y recupera uno, varios o todos los archivos. El origen no se modifica.
4. Si un disco aparece bloqueado por estar montado, usa **Desbloquear**; el disco del sistema nunca puede desbloquearse.

## Preparar un disco recién borrado (v1.2.1)

Después de un borrado seguro con ceros el disco queda **sin tabla de particiones ni sistema de archivos**. Por eso no se monta al conectarlo en Linux ni en Windows: está vacío, que es lo esperado. Para volver a usarlo:

1. Abre **Preparar disco** (o pulsa «Preparar disco» en la tarjeta del disco).
2. Elige el disco, la **tabla de particiones** (GPT es lo recomendado; MBR solo para equipos antiguos y hasta 2 TiB), el **sistema de archivos** y, si quieres, un **nombre**.
3. Marca **«Montar el disco al terminar»** si quieres usarlo ya. Si no lo marcas, queda formateado pero **sin montar**.
4. Revisa el resumen, escribe el identificador del disco y confirma, igual que en un borrado.

Al terminar verás dónde se montó (Linux: `/run/media/<tu usuario>/<nombre>`; Windows: la letra de unidad) o que se dejó sin montar.

| Sistema de archivos | Para qué |
|---|---|
| exFAT | Memorias USB que van a Windows, Linux y macOS (sin límite de 4 GiB por archivo) |
| NTFS | Discos para Windows |
| ext4 | Discos para Linux |
| FAT32 | Máxima compatibilidad (archivos de hasta 4 GiB) |
| XFS, Btrfs | Solo Linux, usos avanzados |

## Salir de la aplicación

El botón **QUIT** de la barra lateral cierra VoidForge **y** el helper privilegiado: no queda ningún proceso en segundo plano. Si hay un proceso en marcha, el diálogo te avisa de que se cancelará. Cerrar la ventana con la X hace lo mismo.

## Un proceso en marcha bloquea el cambio de sección

Mientras se ejecuta un borrado, formato, verificación, escaneo o recuperación, las demás secciones están desactivadas (y el cambio de modo real). Puedes seguir navegando dentro de la sección activa. Cuando el proceso termina, o lo detienes, todo se desbloquea.
