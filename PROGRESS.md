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
## Fase 3 — motor de borrado (rama phase/3-wipe-engine) — EN CURSO
- Hecho: engine (13 metodos), E/S directa, verificacion (last/every/sample), reintentos y bad-blocks, pausa/cancel/checkpoint, certificado JSON(+HMAC)/PDF, shred, free-space, deteccion hw, CLI completo.
- Linux (loop devices): 29/30 OK en la ejecucion del usuario (zero 100% por cmp, DoD/Gutmann por pasada, kill -9 + resume, SIGINT, discard, auditoria). Fallo F (free-space dejaba un resto): corregido con chunks decrecientes hasta 4 KiB; PENDIENTE de re-ejecutar.
- Pendiente: re-ejecutar phase3.sh (Linux), RUN_SDB=1 (borrado completo /dev/sdb), tests/integration/windows/phase3.sh (Disk 1), cierre.
- Tests 'requiere hardware real': ATA Secure Erase, NVMe Sanitize/Format (solo deteccion + plan de comandos testeados).
- Nota: el clasificador del modo auto bloquea scripts destructivos lanzados por Claude; los ejecuta el usuario con `! bash ...`.
