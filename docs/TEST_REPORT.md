
## v1.1

- `tests/integration/linux/phase10.sh` (loop device; `USE_SDB=1` añade `/dev/sdb`): 11/11. Borrado real con ceros → `inspect` demuestra 100 % ceros; el SHA-256 del helper coincide con el de N bytes a cero calculado de forma independiente y `cmp` contra `/dev/zero` concuerda; el mapa en streaming es igual al final; `shutdown` autenticado.
- GUI: 19 tests (vitest) incl. verificación, explorador, modo real y desbloqueo; axe 0 violaciones en 6 pantallas.
- No probado: diálogos reales de pkexec/UAC con el .deb/.exe instalados, borrado real desde la GUI instalada, hardware (ATA/NVMe).
