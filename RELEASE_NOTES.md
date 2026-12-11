Primera versión estable: suite gráfica y de línea de comandos para **borrado seguro, formateo/particionado y recuperación de datos** en Linux y Windows.

### Descargas (autocontenidas)
| Sistema | Archivo | Qué incluye |
|---|---|---|
| Linux (Debian/Ubuntu) | `voidforge_<versión>_amd64.deb` | GUI, CLI, helper privilegiado, política polkit, documentación |
| Windows 11 x64 | `VoidForge_<versión>_x64-setup.exe` | Instalador con GUI, CLI, helper, WebView2Loader y desinstalador (conserva los logs de auditoría) |

### Novedades
- 11 métodos de borrado (NIST Clear, DoD, Gutmann…), verificación, reanudación y certificado JSON/PDF.
- Formato y particionado GPT/MBR: ext4, xfs, btrfs, NTFS, exFAT, FAT32…
- Recuperación en solo lectura: sistemas de ficheros + carving de 48 tipos.
- Seguridad por capas: simulación por defecto, disco de sistema siempre bloqueado, confirmación multipaso, helper con esquema estricto y auditoría encadenada por hash.
- La GUI arranca el helper con pkexec (Linux) o UAC (Windows); nunca se ejecuta como administrador.

### Limitaciones conocidas
- Instaladores **sin firmar** (avisos de SmartScreen/firma).
- ATA Secure Erase, NVMe Sanitize y TRIM sin validar en hardware real.
- No hay AppImage ni MSI todavía.
- Comprueba siempre los SHA-256 de abajo antes de instalar.
