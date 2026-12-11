# VOIDFORGE — Estrategia de pruebas (resumen)
- Unit + proptest (core), Vitest (UI), Playwright e2e, scripts Bash/PowerShell de integración.
- Destructivo SOLO sobre: loop devices/.img (Linux), VHDX y `WIN_TEST_DISK` (Windows, tras confirmación).
- Verificación independiente con `cmp`, `sha256sum`, `hexdump`, `Get-FileHash`.
- Matriz método × tamaño × SO; fallos inyectados; batería de regresión de seguridad; benchmarks MB/s.
- Lo no testeable en virtual (ATA SE, NVMe Sanitize) → marcado `requires-hardware`.
