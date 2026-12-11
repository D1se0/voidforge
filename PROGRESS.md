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
## Siguiente: Fase 3 — motor de borrado
