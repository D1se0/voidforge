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

## Privileged helper and IPC (phase 6)

The GUI never touches a disk. It talks to `voidforge-helper` (the only privileged component) over a local socket using a
line-delimited JSON protocol (`crates/core/src/ipc/protocol.rs`, version 1).

* **Transport**: Linux — Unix socket, mode 0600, owned by the served uid, kernel `SO_PEERCRED` check (other uids are dropped
  before a byte is read); Windows — `127.0.0.1` TCP + token (weaker: any local process that learns the token can connect; the
  token is handed over on stdin, never argv/env, and is >= 32 chars). Max 4 connections.
* **Authentication**: first request must be `hello` with the token (constant-time compare, 3 failures close the connection).
* **Strict schema**: `deny_unknown_fields` everywhere; device ids only `DISK-n`/`LOOP-n` (no paths); output paths absolute,
  no `..`, must lie strictly inside `--output-root`, no symlink components; 64 KiB line cap; rate limit; every request
  (including rejected ones) is audited.
* **No override**: the protocol has no way to ask for a system-disk override; the helper forces `override_system=false` and
  `cli_assume_yes=false`, and `Guard` only honours the override for `Caller::Cli`. Real mode (`VOIDFORGE_ALLOW_DESTRUCTIVE`) and the test
  whitelist are read from the *helper's* environment, never from the client.
* **Two-step confirmation enforced server-side**: `prepare` (guard check, plan validation, summary, random single-use
  `confirm_id`, 120 s TTL, minimum delay = the GUI countdown) then `execute` (checkbox + typed disk id / last 4 of serial).
  A wrong phrase burns the token; the device fingerprint (path, size, serial, model) must be unchanged and the Guard runs again.
* **Audit**: hash-chained JSONL owned by the helper, mode 0600; the helper refuses to start without it.
* Fuzzing: `fuzz/` (cargo-fuzz: `ipc_parse`, `format_plan`) plus in-repo property and 200k-case mutation tests.
