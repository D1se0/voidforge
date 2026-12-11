# VOIDFORGE — PLAN (Fase 0)

## 1. Entorno detectado
| Elemento | Estado |
|---|---|
| Host dev | Ubuntu 25.10, kernel 6.17, **es una VM VMware** (sda 30G sistema; **sdb 20G sin montar: NO tocar**, no está en lista blanca) |
| Node | v22.24 (nvm) OK; pnpm ausente (usar npm) |
| Rust/cargo | **AUSENTE** → instalar con rustup (necesita tu OK, descarga externa) |
| Herramientas disco | losetup, parted, sfdisk, mkfs.ext4/xfs/ntfs/exfat/vfat, blkdiscard, hdparm OK |
| Faltan | mkfs.btrfs (btrfs-progs), nvme-cli, smartmontools, sshpass, testdisk/photorec, libs de Tauri (webkit2gtk-4.1, etc.) |
| Root | sudo no interactivo no verificado; euid=0 en esta sesión |
| Git | repo inicializado; sin commits aún |

## 2. VM Windows
- 192.168.5.133, Windows 11 Pro, PowerShell 5.1, usuario con rol Administrador.
- Puerto 22 abierto, `sshd` Running (Automatic) → **SSH disponible**. WinRM parado, 3389/5985/5986 cerrados (RDP no habilitado: habría que activarlo para ver la GUI).
- Discos: **Disk 0** 64 GB NVMe GPT `IsBoot/IsSystem=True` → PROTEGIDO. **Disk 1** 20 GB NVMe GPT, no boot/system, con partición `E:` (Basic, ~20 GB) → candidato de pruebas.
- Sin Rust/Node/git en Windows → se compilará aquí/CI y se copiará el binario (o se compilará allí tras instalar toolchain).
- Credenciales solo en `.env` (chmod 600, en .gitignore).

## 3. Arquitectura
```
 GUI Tauri(React) --invoke--> Tauri backend (sin privilegios)
                                   | IPC versionado (unix socket / named pipe, auth por token + peer creds)
                                   v
                      voidforge-helper (privilegiado, polkit/UAC)
                                   | usa
                                   v
 voidforge-cli --------------> voidforge-core
                     [safety][device][wipe][format][recover][verify][audit][cert]
                                   |
                     trait BlockDevice / DeviceProvider  (impl: Linux, Windows, Mock, FileImage)
```
Decisiones: Rust por seguridad de memoria y E/S directa; trait `BlockDevice` con mock para tests; toda operación pasa por `safety::Guard` (dry-run → whitelist → protección sistema → confirmación) antes de tocar el dispositivo; recuperación opera sobre un wrapper de solo lectura (tipo sin método `write`).

## 4. Fases
Se siguen las fases 0–9 del enunciado, una rama por fase (`phase/N-nombre`), commits convencionales, PROGRESS.md actualizado.

## 5. Riesgos / preguntas abiertas
1. Instalar rustup + paquetes apt (btrfs-progs, nvme-cli, smartmontools, libwebkit2gtk-4.1-dev, …): ¿OK?
2. Verificar que Disk 1 (`E:`) realmente no tiene datos que importen.
3. GUI remota: ¿habilito RDP en la VM, o prefieres capturas automáticas con Playwright por SSH?
4. btrfs en Windows no es nativo: se limitará a Linux (igual xfs/ext*); documentado en matriz.
5. ATA Secure Erase / NVMe Sanitize / TRIM reales: sólo detección + tests "requiere hardware real".
