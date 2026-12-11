# PROGRESS
## Fase 0 — COMPLETA
- Disco de pruebas Windows: Disk 1 (E:, vacío) -> WIN_TEST_DISK=1. Disk 0 = sistema (protegido).
- Disco de pruebas Linux: /dev/sdb (20G) -> LINUX_TEST_DISK. /dev/sda = sistema.
- Rust 1.100 y dependencias apt instaladas. RDP habilitado en la VM Windows (3389).
## Fase 1 — COMPLETA (rama phase/1-skeleton-security)
- Workspace Cargo (core, cli, helper-stub), CI GitHub Actions Linux+Windows, clippy/rustfmt limpios.
- core: device model + DeviceProvider + mocks, safety::Guard (dry-run, whitelist, proteccion sistema, confirmacion, validacion de rutas), audit JSONL con cadena de hashes.
- 16 tests (incl. proptest y bateria de regresion); cobertura safety.rs 95% lineas.
## Siguiente: Fase 2 — enumeracion de dispositivos (Linux + Windows)
