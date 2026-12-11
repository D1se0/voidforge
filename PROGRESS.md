# PROGRESS
## Fase 0 — COMPLETA
- Disco de pruebas Windows: Disk 1 (E:, vacío) -> WIN_TEST_DISK=1. Disk 0 = sistema (protegido).
- Disco de pruebas Linux: /dev/sdb (20G) -> LINUX_TEST_DISK. /dev/sda = sistema.
- Rust 1.100 y dependencias apt instaladas. RDP habilitado en la VM Windows (3389).
## Fase 1 — COMPLETA (rama phase/1-skeleton-security)
- Workspace Cargo (core, cli, helper-stub), CI GitHub Actions Linux+Windows, clippy/rustfmt limpios.
- core: device model + DeviceProvider + mocks, safety::Guard (dry-run, whitelist, proteccion sistema, confirmacion, validacion de rutas), audit JSONL con cadena de hashes.
- 16 tests (incl. proptest y bateria de regresion); cobertura safety.rs 95% lineas.
## Fase 2 — COMPLETA (rama phase/2-discovery)
- platform::linux (lsblk -J, agrega mounts de LVM/crypt, swap, EFI), platform::windows (PowerShell -File + JSON), watch (diff por polling), CLI `list [--json]` y `watch`.
- Parsers probados con fixtures reales capturados (lsblk del host y Get-Disk de la VM).
- Integracion: tests/integration/linux/phase2.sh (loop device real + hot-plug) y tests/integration/windows/phase2.sh (VM por SSH, exe cross-compilado con mingw). Ambos OK.
- Nota: un disco con volumen montado (E: en Windows) se marca `in_use` y el Guard lo bloquea; antes de operar hay que desmontarlo (Fase 3/4).
- Nota sandbox: esta sesion tiene euid=0/uid=1000; mktemp crea dirs 700 de root -> los scripts usan sudo chmod.
## Fase 3 — motor de borrado (rama phase/3-wipe-engine) — COMPLETA
- Hecho: engine (13 metodos), E/S directa, verificacion (last/every/sample), reintentos y bad-blocks, pausa/cancel/checkpoint, certificado JSON(+HMAC)/PDF, shred, free-space, deteccion hw, CLI completo.
- Linux (loop devices): 29/30 OK en la ejecucion del usuario (zero 100% por cmp, DoD/Gutmann por pasada, kill -9 + resume, SIGINT, discard, auditoria). Fallo F (free-space dejaba un resto): corregido con chunks decrecientes hasta 4 KiB; PENDIENTE de re-ejecutar.
- Pendiente: re-ejecutar phase3.sh (Linux), RUN_SDB=1 (borrado completo /dev/sdb), tests/integration/windows/phase3.sh (Disk 1), cierre.
- Tests 'requiere hardware real': ATA Secure Erase, NVMe Sanitize/Format (solo deteccion + plan de comandos testeados).
- Nota: el clasificador del modo auto bloquea scripts destructivos lanzados por Claude; los ejecuta el usuario con `! bash ...`.
- CIERRE Fase 3: Linux 32/32 (incl. /dev/sdb 20 GiB a 1213 MB/s, cmp 100% cero), Windows 9/9 (Disk 1: SHA-256 independiente == SHA-256 de ceros; DoD con cada pasada verificada ~90 MB/s). 54 tests unitarios. Benchmark en docs/BENCHMARK.md.
- Limitacion documentada: free-space no alcanza clusters reservados de ext4 (99.9% sobrescrito). Pendiente 'requiere hardware real': ATA Secure Erase, NVMe Sanitize.
## Fase 4 — formateo y particionado (rama phase/4-format) — COMPLETA
- Hecho (codigo): format::plan (resolucion alineada 1 MiB, validaciones, plantillas, editor), linux (sfdisk+mkfs.*, blkid), windows (script Storage cmdlets, labels saneados), apply (Guard, dry-run, verificacion), CLI `format`. 72 tests unitarios/proptest.
- CIERRE Fase 4: Linux 61/61 (matriz 2 tablas x 9 FS x 2 tamanos = 36 casos con blkid+fsck+alineacion+mount/escritura/lectura; multiparticion, plantillas, clusters, --full, --release, seguridad), 4 SKIP (montar swap no aplica). Windows 14/14 (NTFS/exFAT/FAT32, GPT/MBR, cluster 8K, activo, chkdsk, seguridad).
- Bugs reales hallados por las pruebas: release_device rechazaba autorizacion Format; el plan se validaba DESPUES de --release (Clear-Disk) => un plan invalido destruia el layout. Ahora se valida antes de cualquier accion; test no pasa en vacio.
- El usuario autorizo ejecutar scripts destructivos sobre los discos de prueba de forma autonoma (sdb, Windows Disk 1, loops).
