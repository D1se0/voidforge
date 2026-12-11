# VoidForge — User guide / Guía de usuario

## English
1. **Start** VoidForge. It asks for your password (Linux, polkit) or UAC (Windows) to start the *helper*, the only privileged part.
2. The banner shows the mode. **DRY-RUN** (default) never writes anything. For real operations start the app with
   `VOIDFORGE_ALLOW_DESTRUCTIVE=1` (e.g. `VOIDFORGE_ALLOW_DESTRUCTIVE=1 voidforge-gui`).
3. **Devices**: protected disks (system, EFI, swap, mounted system volumes, in use) are marked and cannot be selected. There is
   no way to override this from the GUI.
4. **Secure wipe**: pick the device → method (zero, random, DoD, Gutmann…) and verification → review → confirm (tick the box, type the
   disk id or the last 4 characters of its serial number, wait for the cancellable countdown) → watch progress and the heat map.
   A certificate (JSON + PDF) is written to `~/VoidForge/certs`.
5. **Format**: pick a template or partition plan; same confirmation flow.
6. **Recovery**: read-only. Scan a device or image, tick the files, choose a destination folder under `~/VoidForge` (never on the
   source disk). Deleted files on SSDs with TRIM, or wiped disks, usually cannot be recovered.
7. Every action is recorded in the audit log (`/var/log/voidforge/audit.jsonl` on Linux, `%ProgramData%\VoidForge\audit.jsonl` on Windows);
   verify it with `voidforge-helper audit-verify FILE`.

**Important.** Wiping is irreversible. On SSDs/NVMe, overwriting cannot guarantee that every cell is erased (wear levelling): use the
drive's Secure Erase / Sanitize where available (not covered by the automated tests: needs real hardware).

## Español
1. **Inicia** VoidForge: pedirá tu contraseña (Linux, polkit) o UAC (Windows) para arrancar el *helper*, la única parte con privilegios.
2. El banner indica el modo. **SIMULACIÓN** (por defecto) no escribe nada. Para operaciones reales inicia la app con
   `VOIDFORGE_ALLOW_DESTRUCTIVE=1`.
3. **Dispositivos**: los discos protegidos (sistema, EFI, swap, volúmenes en uso) aparecen marcados y no se pueden seleccionar;
   la GUI no puede saltarse esa protección.
4. **Borrado seguro**: dispositivo → método y verificación → resumen → confirmación (casilla, escribir el id del disco o los 4
   últimos del número de serie, cuenta atrás cancelable) → progreso y mapa de calor. Se genera un certificado en `~/VoidForge/certs`.
5. **Formato**: plantilla o plan de particiones, mismo flujo de confirmación.
6. **Recuperación**: solo lectura; el destino debe estar bajo `~/VoidForge`, nunca en el disco de origen.
7. Todo queda en el log de auditoría encadenado por hash; se verifica con `voidforge-helper audit-verify`.
