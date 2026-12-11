
## v1.1: modo real, desbloqueo y operaciones nuevas

- **`set_helper_mode` (relay de la GUI).** Cambiar a modo real termina el helper con la operación autenticada `shutdown` y lo relanza con pkexec/UAC: la contraseña del sistema es la autorización real; el diálogo de la GUI (casilla + frase) es solo una barrera contra clics accidentales.
- **`shutdown`.** Solo la acepta el binario real del helper (`allow_shutdown`), tras autenticar, y responde `busy` si hay trabajos en curso. Los tests de servidor la rechazan (`forbidden`).
- **Desbloquear** solo se ofrece para discos protegidos *únicamente* por montajes ordinarios (`releasable`). Es un marcado en la GUI que añade `release:true` al ejecutar; el helper elevado desmonta (Windows: `Clear-Disk`). Los discos del sistema siguen bloqueados: la protección del `Guard` no tiene anulación para el helper ni la GUI.
- **`inspect` y `recover_preview`** son de solo lectura, con límites de tamaño en el esquema (celdas 16–8192, vista previa ≤ 1 MiB).
