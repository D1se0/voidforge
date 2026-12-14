
## v1.1

- `tests/integration/linux/phase10.sh` (loop device; `USE_SDB=1` añade `/dev/sdb`): 11/11. Borrado real con ceros → `inspect` demuestra 100 % ceros; el SHA-256 del helper coincide con el de N bytes a cero calculado de forma independiente y `cmp` contra `/dev/zero` concuerda; el mapa en streaming es igual al final; `shutdown` autenticado.
- GUI: 19 tests (vitest) incl. verificación, explorador, modo real y desbloqueo; axe 0 violaciones en 6 pantallas.
- No probado: diálogos reales de pkexec/UAC con el .deb/.exe instalados, borrado real desde la GUI instalada, hardware (ATA/NVMe).

## v1.2.0

| Área | Prueba | Resultado |
|---|---|---|
| Rust (Linux) | `cargo test --workspace`, clippy `-D warnings`, fmt | ✅ |
| Rust (Windows, cross + ejecutado en VM) | clippy `x86_64-pc-windows-gnu`, 11 binarios de test en Windows 11 | ✅ |
| GUI | vitest 27/27, `tsc`, axe WCAG A/AA: 0 violaciones (incl. diálogo de privilegios y panel de salud) | ✅ |
| Hot-plug, perfil, salud, informe (Linux) | `phase11.sh`: 16/16 con loop devices; ids estables | ✅ |
| Ruta de salida en Windows (bug `outside the allowed output folders`) | reproducido con helper v1.1.0, corregido; `phase11.sh` Windows 11/11 | ✅ |
| Elevación Linux con la GUI real (Xvfb) | `phase13.sh`: nada se eleva antes de aceptar; pkexec; contraseña sudo incorrecta/correcta; token 0600 eliminado; 12/12 | ✅ |
| Firmas Linux | `phase12.sh`: GPG, rpm, `apt-get update/download` real contra repo local; manipular `.deb`/`.rpm`/`InRelease` o clave desconocida se rechaza; 16/16 | ✅ |
| Firmas Windows | `phase12.sh` Windows: Authenticode válido tras confiar en el certificado, `HashMismatch` si se altera, `NotSigned` sin firma; certificado retirado después; 12/12 | ✅ |
| Validación destructiva ATA / NVMe / TRIM en hardware físico | no realizada (el informe lista capacidades; `validated_on_hardware:false`) | ⚠️ |
| Diálogos reales polkit/UAC con paquete instalado; `.rpm` en Fedora; firmado en CI | no probados aquí | ⚠️ |
