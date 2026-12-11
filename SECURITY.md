# VOIDFORGE — Modelo de amenazas (borrador Fase 0)
| Amenaza | Mitigación |
|---|---|
| Borrar el disco del sistema por error | Detección (montajes, `/`,`/boot`,EFI,swap,`IsBoot/IsSystem`); bloqueo en core; la GUI nunca puede desbloquear |
| Operación real accidental | Dry-run por defecto; `VOIDFORGE_ALLOW_DESTRUCTIVE=1` requerido |
| Dispositivo no previsto en tests | `VOIDFORGE_TEST_DEVICES` whitelist en modo test |
| Clic impulsivo en GUI | Resumen, checkbox, escribir ID, cuenta atrás cancelable |
| Escalada vía helper | GUI sin privilegios; IPC con esquema versionado, validación estricta, rechazo de traversal/rutas no autorizadas, fuzzing |
| Manipulación de logs | Auditoría JSONL append-only con hash encadenado |
| Recuperación que escribe al origen | Tipo `ReadOnlyDevice` sin escritura; destino ≠ origen comprobado |
| Uso malicioso | Sin persistencia, autopropagación, ejecución remota ni ocultación de auditoría |
| Secretos | `.env` local fuera de git, nunca en logs |

## Known limitations of erase methods (documented honestly; surfaced in the UI)
- **Free-space wipe is best-effort.** It fills free space through ordinary files, so it cannot reach blocks the filesystem keeps for itself (ext4 reserves up to 2 % / 4096 clusters, `resv_clusters`, unavailable even to root). Measured on a 128 MiB ext4: 400 000 secret markers -> 630 (99.8 % overwritten, ~2 blocks left). For a guarantee, wipe the whole device.
- **File shredding** overwrites in place; it gives no guarantee on copy-on-write/journaling filesystems (btrfs, ZFS, APFS), SSDs with wear levelling, or files with snapshots/backups. Prefer device-level erase, hardware Secure Erase / crypto erase for SSDs.
- **Overwrite on SSD/NVMe** cannot reach remapped or over-provisioned cells; use ATA Secure Erase / NVMe Sanitize (detected, planned and unit-tested, but they need real hardware to run: virtual disks do not support them).
- After a **zero fill / secure erase the data is not recoverable by design.**
