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
## Fase 5 — motor de recuperacion (rama phase/5-recovery) — COMPLETA
- Hecho: recover::{source (solo lectura + destino prohibido), image (clon+SHA-256, bad sectors), sig (44 firmas, 60+ tipos), carve (walkers por formato, reensamblado de 2 trozos JPEG/MP3), ntfs, fat (FAT12/16/32+exFAT), ext4 (+journal), layout (GPT/MBR, particiones perdidas), session (reanudable), extract}. CLI `image` y `recover ...`. Doc: RECOVERY.md.
- Corpus determinista: scripts/linux/corpus.py (seed 42, 20 ficheros, manifest.json con SHA-256; verificado identico en 2 generaciones). Evaluador por tipo (recall/precision).
- Linux (tests/integration/linux/phase5.sh): 40/40 incl. /dev/sdb. Recall con borrado logico: NTFS 100%, ext4/FAT32/exFAT 75% (los no recuperados son fragmentados >2 trozos o sin firma); quick-format: ext4 100%, NTFS 70%, FAT32/exFAT 65%; ext4 con discard 0% (honesto); disco a ceros 0 ficheros; hash del origen identico antes/despues en todos los casos.
- 84 tests unitarios/proptest (incl. proptest 'la recuperacion nunca escribe en el origen').
- Bugs reales hallados: ntfs3 del kernel borra registros MFT (no es bug nuestro, documentado); mkfs.ext4 hace discard (el test usa nodiscard + caso discard aparte); el reensamblado aceptaba cortes erroneos (corregido con cortes en cabeceras de otros ficheros, relleno a cero final, >=16 tramas MP3 tras la union, alineacion mas fina primero); dedup descartaba el reensamblado correcto frente a la suposicion contigua de FAT.
- CIERRE Fase 5: Linux 40/40 (incl. /dev/sdb), Windows 13/13 mas la comprobacion de destino verificada a mano tras ciclo offline/online (Disk 1, NTFS 1 GiB, lectura cruda \\.\PHYSICALDRIVE1): borrado logico recall 100% / precision 0.91, quick-format 90% / 0.90, SHA-256 del disco identico antes/despues.
- Bug de seguridad hallado por la prueba Windows: `extract` creaba el destino ANTES de comprobar que no estaba en el origen (ahora se comprueba primero con el ancestro existente; test de regresion). En Windows `canonicalize` falla con \\.\PHYSICALDRIVE: se usa la ruta tal cual.
- Limites: escaneo profundo de disco completo por lectura cruda en la VM es lento (20 GB > 50 min): usar `--size`/particiones. Particion con FS desconocido (MSR) se omite sin aviso.

## Fase 6 — helper privilegiado + IPC (rama phase/6-helper-ipc) — COMPLETA

- Protocolo `core::ipc::protocol` (JSONL, esquema estricto, validadores) + crate `voidforge-helper` (servidor, jobs, transportes Unix socket / TCP loopback, cliente `call`, `audit-verify`).
- Guard endurecido: solo `Caller::Cli` puede usar el override; test de regresion `helper_can_never_override_system_disk`.
- Confirmacion en dos pasos aplicada en el servidor (prepare/execute, TTL, retardo minimo, token de un solo uso, huella del dispositivo).
- Tests: 18 de servidor (mock + disco-fichero real), 10 de protocolo (proptest + 200k mutaciones), clippy/fmt limpios; cargo-fuzz 45 s por target (2,3 M y 7,2 M ejecuciones, sin fallos).
- Integracion Linux `tests/integration/linux/phase6.sh`: 32/32 (peercred, token, sistema rechazado, wipe/format/recuperacion por IPC en loop, confinamiento de rutas, abuso). Windows `phase6.sh`: 10/10 (wipe real de Disk 1 por IPC + SHA-256 independiente todo ceros).
- Limites: en Windows el canal es TCP loopback + token (mas debil que peercred); polkit/UAC de arranque del helper se resuelve en la fase 7/9.

## Fase 7 — GUI (rama phase/7-gui) — COMPLETA (build de instaladores: fase 9)

- `app/`: Tauri 2 + React + TS + Vite + Tailwind + Framer Motion; relay sin privilegios (`app/src-tauri`) hacia el helper; asistente con confirmacion multipaso, mapa de calor en vivo, ES/EN, Storybook (7 historias), capturas en `docs/screenshots` (11).
- Pruebas: 7 vitest (flujo completo con helper simulado, cuenta atras cancelable, frases de confirmacion), axe-core WCAG A/AA: 0 violaciones en 5 pantallas, `phase7.sh`: binario Tauri real + helper real bajo Xvfb 4/4 (mostro un bug real de renderizado de motivos de proteccion, corregido).
- Limites: la GUI en Windows no se ha ejecutado en la VM (solo Linux/Xvfb); el arranque con privilegios (pkexec/UAC) del helper desde la GUI queda para la fase 9.

## Fase 8 — integracion completa (rama phase/8-integration) — COMPLETA

- `tests/run-all.sh` ejecuta todo (fmt, clippy, tests, GUI, a11y, Linux fases 2-7, Windows fases 2-6). Resultado y limites en `TEST_REPORT.md`.
- GUI cross-compilada ejecutada en la VM de Windows contra el helper real (captura 12).
- Scripts nuevos: `phase8-dest.sh`, `phase8-gui.sh`, `gui-session.ps1`, `dismiss-dialogs.ps1`.

## Fase 9 — empaquetado y v1.0.0 (rama phase/9-packaging) — COMPLETA

- `.deb` (build-deb.sh) e instalador NSIS (voidforge.nsi), politica polkit, elevacion del helper desde la GUI (pkexec / UAC), USER_GUIDE.md, README.md, PACKAGING.md, version 1.0.0, tag `v1.0.0`.
- Pruebas: Linux phase9 13/13, Windows phase9 11/11 (instalacion/desinstalacion silenciosa en la VM). Limites: sin AppImage/MSI, instaladores sin firmar, el prompt real de pkexec/UAC no se ejercito.
