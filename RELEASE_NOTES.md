Novedades de la v1.1: **modo real desde la GUI, desbloqueo de discos, verificación visual del borrado y explorador de recuperación**.

### Descargas (autocontenidas)
| Sistema | Archivo | Qué incluye |
|---|---|---|
| Linux (Debian/Ubuntu) | `voidforge_<versión>_amd64.deb` | GUI, CLI, helper privilegiado, política polkit, documentación |
| Windows 11 x64 | `VoidForge_<versión>_x64-setup.exe` | Instalador con GUI, CLI, helper, WebView2Loader y desinstalador |

### Novedades
- **Modo real** conmutable en la GUI (reinicia el helper pidiendo contraseña de administrador / UAC) y acción de escritorio «modo real» en Linux.
- **Desbloquear** discos en uso con privilegios elevados; el disco del sistema sigue bloqueado para escritura.
- **Verificar disco**: mapa animado de la superficie, veredicto DISCO LIMPIO / QUEDAN DATOS, entropía, SHA-256 y muestras hex.
- **Recuperación**: explorador de archivos borrados con carpetas, filtros, vista previa y recuperación de uno, seleccionados, filtrados o todos.
- Nuevas operaciones del helper (`inspect`, `recover_preview`, `shutdown`) con esquema estricto y auditoría.

### Limitaciones conocidas
- Instaladores **sin firmar** (avisos de SmartScreen/firma).
- ATA Secure Erase, NVMe Sanitize y TRIM sin validar en hardware real.
- Comprueba siempre los SHA-256 de abajo antes de instalar.
