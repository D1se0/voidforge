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
