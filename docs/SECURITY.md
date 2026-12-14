
## v1.1: modo real, desbloqueo y operaciones nuevas

- **`set_helper_mode` (relay de la GUI).** Cambiar a modo real termina el helper con la operación autenticada `shutdown` y lo relanza con pkexec/UAC: la contraseña del sistema es la autorización real; el diálogo de la GUI (casilla + frase) es solo una barrera contra clics accidentales.
- **`shutdown`.** Solo la acepta el binario real del helper (`allow_shutdown`), tras autenticar, y responde `busy` si hay trabajos en curso. Los tests de servidor la rechazan (`forbidden`).
- **Desbloquear** solo se ofrece para discos protegidos *únicamente* por montajes ordinarios (`releasable`). Es un marcado en la GUI que añade `release:true` al ejecutar; el helper elevado desmonta (Windows: `Clear-Disk`). Los discos del sistema siguen bloqueados: la protección del `Guard` no tiene anulación para el helper ni la GUI.
- **`health` y `hw_report`** (v1.2) son de solo lectura y se permiten también sobre el disco del sistema; el informe se escribe solo dentro de las carpetas de salida permitidas (comparación canónica, sin `..`, sin enlaces simbólicos, insensible a mayúsculas en Windows).
- **Elevación en Linux** (v1.2): la GUI nunca corre como root. Elevar el helper requiere aceptar el diálogo; con polkit el token pasa por stdin, con sudo la contraseña se escribe una vez en stdin de `sudo -S` y se pone a cero (nunca en argv, entorno ni logs) y el token va en un fichero 0600 de un solo uso en `XDG_RUNTIME_DIR`.
- **`inspect` y `recover_preview`** son de solo lectura, con límites de tamaño en el esquema (celdas 16–8192, vista previa ≤ 1 MiB).
