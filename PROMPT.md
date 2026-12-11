# MISIÓN: "VOIDFORGE" — Suite gráfica multiplataforma de borrado seguro, formateo y recuperación de discos

Actúa como un equipo senior: arquitecto de software, ingeniero de sistemas de bajo nivel (Rust/C), diseñador UI/UX y QA. Vas a construir paso a paso una aplicación de escritorio **gráfica y multiplataforma (Linux + Windows)** que:

1. **Borra de forma segura** discos completos, particiones, espacio libre y archivos (dejarlos a 0 o con otros patrones).
2. **Formatea** discos y particiones con los sistemas de archivos y tablas de particiones más habituales.
3. **Recupera información** (archivos borrados, particiones perdidas, carving por firmas).
4. Está **testeada de forma exhaustiva** en máquinas virtuales con discos de prueba, nunca sobre discos reales de producción.

Trabaja por **FASES**. No pases a la siguiente fase hasta que la actual cumpla su "Definition of Done" (DoD) con todos los tests en verde. Al terminar cada fase: ejecuta los tests, haz `git commit` con mensaje convencional, y resume qué se hizo, qué se probó y qué queda pendiente. Antes de empezar, haz un **plan detallado** (PLAN.md) y espera mi OK si algo es ambiguo; si no lo es, continúa.

---

## 0. REGLAS DE SEGURIDAD INNEGOCIABLES (aplican a TODAS las fases)

Esta herramienta es destructiva por naturaleza. Diseña la seguridad como una función principal, no como un añadido:

- **NUNCA ejecutes operaciones destructivas en el host de desarrollo** (esta máquina). Todo test destructivo se hace únicamente contra: (a) archivos imagen / loop devices / VHD(X) creados para el test, o (b) el disco extra de la VM de pruebas.
- Variable de entorno obligatoria para habilitar operaciones reales: `VOIDFORGE_ALLOW_DESTRUCTIVE=1`. Sin ella, el motor funciona en **modo simulación (dry-run)** y solo registra lo que haría.
- **Protección del disco del sistema**: detectar y bloquear por defecto el disco que contiene `/`, `/boot`, `C:\`, la partición EFI, el swap o cualquier volumen montado/en uso. Solo se desbloquea con un flag explícito en el motor (`--i-know-what-im-doing`) y nunca desde la GUI para el disco del sistema en ejecución.
- **Confirmación en varios pasos** en la GUI: resumen visual del destino (modelo, serie, tamaño, particiones, etiquetas, puntos de montaje), checkbox de entendimiento, y escribir manualmente el identificador del disco (ej. `DISK-2` o los últimos 4 del número de serie). Cuenta atrás cancelable antes de empezar.
- **Lista blanca para tests**: en modo test, el motor solo acepta dispositivos cuyo identificador esté en `VOIDFORGE_TEST_DEVICES`.
- **Registro de auditoría** inmutable por operación (JSON Lines): quién, cuándo, qué dispositivo, qué método, resultado, hashes de verificación.
- Elevación de privilegios mínima: la GUI corre sin privilegios y delega en un **helper/daemon privilegiado** con una API local acotada (pkexec/polkit en Linux, UAC en Windows). Valida y sanea todos los parámetros que lleguen al helper.
- No incluir, bajo ningún concepto, código para ocultar el borrado a un sistema de auditoría ajeno ni nada que se parezca a malware (sin persistencia, sin autopropagación, sin ejecución remota). Es una utilidad legítima de administración y privacidad.

---

## 1. STACK TECNOLÓGICO (decídelo justificándolo en PLAN.md; esta es mi propuesta por defecto)

- **Núcleo (core)**: Rust, como librería `voidforge-core` + CLI `voidforge-cli` con salida JSON. Debe poder usarse sin GUI.
- **Helper privilegiado**: binario Rust separado `voidforge-helper`, comunicación por IPC (socket Unix / named pipe en Windows) con autenticación y esquema de mensajes versionado.
- **GUI**: **Tauri 2 + React + TypeScript + Vite + Tailwind + Framer Motion** (un solo código de UI para Linux y Windows, binarios ligeros).
- **Recuperación**: motor propio en Rust (carving por firmas + parsers de MFT/NTFS, FAT/exFAT, ext4 en modo solo-lectura), con la posibilidad de integrar TestDisk/PhotoRec como motor opcional si está instalado.
- **Tests**: `cargo test`, `proptest` (property-based), Vitest + Testing Library para la UI, Playwright/WebDriver para e2e de la app Tauri, scripts de integración en Bash y PowerShell.
- **Empaquetado**: AppImage + .deb en Linux, instalador MSI/NSIS en Windows, vía GitHub Actions (CI con matriz Linux/Windows).

Estructura de monorepo sugerida:

```
voidforge/
├─ crates/core/        # lógica: dispositivos, wipe, format, recover, verify
├─ crates/helper/      # servicio privilegiado
├─ crates/cli/         # CLI
├─ app/                # Tauri + React UI
├─ tests/integration/  # linux/ y windows/
├─ scripts/            # setup de VM, creación de discos de prueba
├─ docs/
├─ PLAN.md  TESTING.md  SECURITY.md  PROGRESS.md
└─ .env.example
```

---

## 2. ENTORNO DE PRUEBAS (VM)

### 2.1 VM Windows (ya existe y está accesible)
- IP: `192.168.5.133`
- Usuario: `diseo`
- Contraseña: `diseo`
- Guarda estos datos **únicamente** en un `.env` local (listado en `.gitignore`) como `WIN_VM_HOST`, `WIN_VM_USER`, `WIN_VM_PASS`. **Nunca los escribas en el código, en commits, ni en logs.** `.env.example` solo lleva los nombres de las variables.
- Tiene un **disco extra vacío para pruebas**. Debes: 
  1. Comprobar conectividad (ping, puertos 22/5985/5986/3389). 
  2. Detectar si hay OpenSSH Server o WinRM disponible; si no, guíame con los comandos exactos para habilitarlo (PowerShell como admin) y espera mi confirmación.
  3. Identificar el disco extra con `Get-Disk` y **verificar que NO es el disco del sistema** (comprobar `IsBoot`, `IsSystem`, tamaño, número) antes de tocarlo. Muéstrame lo detectado y espera confirmación **la primera vez**. Guarda ese número de disco como `WIN_TEST_DISK` en la lista blanca.
  4. Crear un script `scripts/windows/remote-test.ps1` / `.sh` que copie el build, lo ejecute remotamente y recoja resultados y logs.
- Para la GUI en Windows: como es remota, además de los tests headless por CLI, prepara una forma de verla (build para que yo la abra por RDP en la VM, y capturas de pantalla automatizadas con Playwright dentro de la VM si es viable).

### 2.2 Linux (esta máquina o VM Linux)
- Para tests destructivos usa **loop devices** (`losetup`) sobre ficheros `.img` creados con `truncate`, y si es posible una VM Linux (QEMU/KVM o VirtualBox) con un disco virtual extra.
- Script `scripts/linux/make-test-disks.sh` que genere discos de prueba: vacío, con GPT+ext4 y datos conocidos, con MBR+NTFS, con FAT32, con exFAT, con datos sembrados (ficheros de distintos tipos con hashes conocidos para validar recuperación), y un disco "sucio" lleno de patrón aleatorio conocido.

### 2.3 Datos de prueba sembrados (para validar recuperación)
Genera un corpus determinista: JPG, PNG, PDF, DOCX, XLSX, ZIP, MP3, MP4, SQLite, TXT, 7z, fragmentados y sin fragmentar. Guarda `manifest.json` con nombre, tamaño y SHA-256. Después: bórralos (borrado lógico), formatea rápido, y comprueba qué porcentaje y qué hashes recupera la herramienta.

---

## 3. FUNCIONALIDADES

### 3.1 Descubrimiento y detalle de dispositivos
- Listado de discos físicos, virtuales, USB, NVMe, SATA, SSD/HDD (rotacional vs. no rotacional), tamaño, modelo, serie, bus, particiones, FS, etiquetas, puntos de montaje, estado SMART básico cuando esté disponible, flags de "sistema/en uso".
- Actualización en caliente al conectar/desconectar (udev / eventos de Windows).
- Vista visual del mapa de particiones (barra segmentada interactiva).

### 3.2 Borrado seguro (WIPE)
Métodos (cada uno con descripción, nº de pasadas, velocidad estimada, idoneidad HDD/SSD):
- **Zero fill** (1 pasada de 0x00) — el modo principal "dejar a 0".
- **One fill** (0xFF) y patrón personalizado.
- **Random** (CSPRNG: ChaCha20 / AES-CTR rápido).
- **DoD 5220.22-M** (3 pasadas) y **DoD ECE** (7 pasadas).
- **Schneier** (7 pasadas), **Gutmann** (35 pasadas), **HMG IS5**, **NIST 800-88 Clear** (con documentación de cuándo basta).
- **Borrado por hardware** cuando el dispositivo lo soporte: **ATA Secure Erase / Enhanced**, **NVMe Format / Sanitize** (crypto erase, block erase), **TRIM/discard** (`blkdiscard` en Linux; en Windows `Optimize-Volume -ReTrim` / `Clear-Disk -RemoveData`). Detectar capacidades y desactivar lo que no aplique, explicando por qué.
- **Borrado de espacio libre** de un volumen montado (sin destruir los datos existentes).
- **Triturador de archivos/carpetas** (shred) con arrastrar y soltar.
- **Borrado de cabeceras/metadatos rápido** (MBR/GPT, primeros y últimos MB, firmas de FS) vs. **borrado completo**.
- Opciones: tamaño de bloque configurable, escritura directa (O_DIRECT / FILE_FLAG_NO_BUFFERING), flush, **verificación posterior** (lectura completa comprobando el patrón, o muestreo estadístico), reintento ante sectores defectuosos con registro de bloques fallidos, **pausa/reanudar/cancelar** con seguridad, y **reanudación tras fallo** mediante checkpoint.
- Telemetría en vivo: % progreso, MB/s, ETA, pasada actual, temperatura si hay SMART, errores.
- **Certificado de borrado** exportable (PDF + JSON firmado con hash): dispositivo, serie, método, fecha, duración, resultado de la verificación, versión de la herramienta.

### 3.3 Formateo y particionado
- Tablas de particiones: **GPT** y **MBR**.
- Sistemas de archivos: **ext4, ext3, xfs, btrfs, NTFS, exFAT, FAT32, FAT16**, y swap en Linux.
- Formato rápido y completo, etiqueta, tamaño de clúster/bloque, crear varias particiones con un editor visual (arrastrar para redimensionar), alineación 1 MiB.
- Plantillas predefinidas: "USB universal (exFAT)", "Disco Linux (GPT+ext4)", "Disco Windows (GPT+NTFS)", "Pendrive arrancable (FAT32+MBR)".
- Usar las herramientas nativas del SO cuando existan (mkfs.*, parted/sfdisk; diskpart/Storage cmdlets en Windows) a través de una capa de abstracción testeable, con salida parseada y errores tipados.

### 3.4 Recuperación de datos
- **Modo solo lectura garantizado**: la recuperación jamás escribe en el disco origen; los archivos recuperados van a otro destino y se bloquea la restauración al mismo dispositivo.
- Crear y trabajar sobre **imagen de disco** (clonado sector a sector con hash) como paso previo recomendado.
- **Recuperación rápida**: leer tablas de archivos (MFT NTFS, FAT/exFAT directorios, inodos/journal ext4) y listar archivos borrados con nombre, ruta, fecha y probabilidad de recuperación.
- **Recuperación profunda (carving)** por firmas de cabecera/pie para ≥ 40 tipos (JPG, PNG, GIF, PDF, DOC/DOCX/XLSX/PPTX, ZIP, RAR, 7z, MP3, MP4, MKV, AVI, WAV, SQLite, PST, EXE, ELF, etc.), con soporte básico de ficheros fragmentados.
- **Recuperación de particiones perdidas**: escanear firmas de FS y reconstruir la tabla de particiones.
- UI de resultados: árbol de archivos, filtros por tipo/tamaño/fecha, **vista previa** (imágenes, texto, hex), selección múltiple, exportar, barra de calidad de recuperación.
- Guardar/reanudar sesiones de escaneo.
- Informe de la recuperación (qué se halló, qué se recuperó, hashes).
- **Honestidad técnica en la UI**: advertir claramente que un disco tras *zero fill* / *secure erase* **no es recuperable** (es el objetivo del borrado), y que en SSD con TRIM la recuperación puede ser imposible.

### 3.5 Modos y extras
- **Modo simulación (dry-run)** visible en toda la UI.
- **Modo "Laboratorio"**: crea discos virtuales/imágenes de prueba desde la propia app para practicar sin riesgo.
- Cola de trabajos (varios discos en paralelo), historial, perfiles guardados, exportar/importar configuración.
- CLI completa equivalente a la GUI (`voidforge wipe --device ... --method zero --verify --json`).
- Internacionalización: **español e inglés** desde el principio (i18n).
- Actualización de progreso por eventos, nunca bloqueando la UI.

---

## 4. DISEÑO Y EXPERIENCIA (que se vea espectacular)

Quiero una interfaz **creativa, atractiva, moderna y con personalidad**, nada genérico:

- Estética **"forja digital / cyber-industrial"**: modo oscuro por defecto con acentos neón (ámbar fuego ↔ cian eléctrico), glassmorphism sutil, bordes luminosos, tipografía técnica (Inter + JetBrains Mono) y un logotipo propio (SVG animado: un yunque/vórtice que "borra" píxeles).
- Tema claro opcional y selector de acento.
- **Visualización del disco en vivo**: un mapa de sectores/bloques tipo "mapa de calor" que se va "apagando"/"limpiando" mientras avanza el borrado; en la recuperación, un mapa donde se iluminan las zonas con datos hallados.
- Animaciones fluidas (Framer Motion): transiciones entre pantallas, gauges de velocidad, ondas de progreso, micro-interacciones, confeti sobrio al completar con éxito, shake y rojo pulsante en operaciones peligrosas.
- **Asistente paso a paso (wizard)**: 1) Elegir disco → 2) Elegir acción → 3) Configurar → 4) Revisión y confirmación de seguridad → 5) Ejecución → 6) Informe.
- Pantallas: Inicio/Dashboard, Discos, Borrar, Formatear, Recuperar, Triturador, Laboratorio, Historial/Certificados, Ajustes, Acerca de.
- Componentes: tarjetas de disco con iconos por tipo, medidor de salud, gráficas de velocidad en tiempo real, terminal/log desplegable, tooltips explicativos de cada método de borrado, modo "novato" vs. "experto".
- **Accesibilidad**: contraste AA, navegación por teclado, `prefers-reduced-motion`, textos escalables.
- Responsive dentro de ventana redimensionable; rendimiento fluido (virtualización de listas largas).
- Sistema de diseño documentado (tokens de color, espaciado, tipografía) y catálogo de componentes (Storybook).

---

## 5. FASES DE DESARROLLO

**FASE 0 — Descubrimiento y plan**
Revisa el entorno (SO, versiones de Rust/Node, herramientas disponibles). Verifica el acceso a la VM Windows y el disco extra (sección 2.1). Entrega PLAN.md, arquitectura (diagrama), SECURITY.md (modelo de amenazas) y TESTING.md (estrategia). 
*DoD*: plan aprobado, VM accesible, disco de prueba identificado y en lista blanca.

**FASE 1 — Esqueleto, seguridad y CI**
Monorepo, CI en GitHub Actions (Linux+Windows), linters (clippy, rustfmt, eslint), capa de seguridad (dry-run, lista blanca, protección del disco del sistema, auditoría), abstracción de dispositivos con **implementaciones mock** para tests unitarios.
*DoD*: tests unitarios de las protecciones (intentar borrar el disco del sistema debe fallar siempre), cobertura ≥ 85 % en el módulo de seguridad.

**FASE 2 — Descubrimiento de dispositivos (Linux + Windows)**
Enumeración, metadatos, hot-plug, detección de "en uso/sistema".
*DoD*: test en Linux (loop devices) y en la VM Windows (por remoto) que listen correctamente el disco de prueba y marquen el disco del sistema como protegido.

**FASE 3 — Motor de borrado**
Todos los métodos de la sección 3.2, E/S directa, verificación, checkpoints, certificado.
*DoD*: sobre imágenes y el disco extra: tras *zero fill* el 100 % de los sectores es 0x00 (verificado independientemente con `cmp`/`Get-FileHash`/lectura raw); tras DoD/Gutmann se verifica cada pasada; pausa/reanudar/cancelar y recuperación tras kill -9 funcionan; benchmark de MB/s documentado.

**FASE 4 — Formateo y particionado**
GPT/MBR, todos los FS soportados, editor de particiones en el núcleo.
*DoD*: matriz de tests (tabla × FS × tamaño) en loop devices y en la VM Windows; cada resultado se monta/valida (`fsck`, `chkdsk`, `blkid`, `Get-Volume`).

**FASE 5 — Motor de recuperación**
Imagen, análisis rápido de FS, carving, recuperación de particiones.
*DoD*: con el corpus sembrado, tasa de recuperación y hashes SHA-256 contra `manifest.json`; informe de métricas (precisión/recall por tipo de archivo); verificación de que el origen no se modifica (hash del disco antes/después).

**FASE 6 — Helper privilegiado e IPC**
Separación de privilegios, protocolo versionado, fuzzing del parser IPC.
*DoD*: tests de seguridad (parámetros maliciosos, rutas traversal, dispositivos no autorizados) rechazados correctamente.

**FASE 7 — GUI**
Sistema de diseño, todas las pantallas, wizard, mapa visual del disco en vivo, i18n ES/EN, accesibilidad.
*DoD*: tests de componentes + e2e de los flujos principales (borrar, formatear, recuperar) sobre discos virtuales; capturas de pantalla de cada pantalla en `docs/screenshots/`.

**FASE 8 — Integración total y pruebas en la VM Windows**
Ejecutar la suite completa, de principio a fin, en Windows (disco extra) y en Linux (loop/VM): flujos GUI + CLI, escenarios de fallo (desconectar el disco a mitad, disco lleno, permisos insuficientes, cancelación), pruebas de estrés con discos grandes y repetición.
*DoD*: informe `TEST_REPORT.md` con tabla de todos los casos, resultado por plataforma y evidencias (logs, capturas, hashes). Cero fallos críticos.

**FASE 9 — Empaquetado, documentación y entrega**
Instaladores/AppImage, README atractivo con capturas/GIFs, manual de usuario ES/EN, guía de contribución, licencia, SECURITY.md final, changelog, versión 1.0.0.
*DoD*: instalación limpia probada en la VM Windows y en Linux; checklist final.

---

## 6. ESTRATEGIA DE PRUEBAS (resumen; detalla en TESTING.md)

- **Unitarias**: parseo de salidas de herramientas, cálculo de pasadas/patrones, máquina de estados de los trabajos, validadores de seguridad.
- **Propiedades (proptest)**: "para cualquier tamaño/offset, el patrón escrito = el patrón leído"; "la recuperación nunca escribe en el origen".
- **Integración con discos reales virtuales**: loop devices en Linux; VHDX y el disco extra en Windows.
- **Matriz de compatibilidad**: método de borrado × tipo de disco × tamaño × SO.
- **Fallos inyectados**: errores de E/S simulados, desconexión, sin espacio, interrupción de energía (kill del proceso).
- **E2E de la GUI** con capturas y vídeo de los flujos.
- **Regresión de seguridad**: batería que intenta, de todas las formas posibles, saltarse las protecciones.
- **Rendimiento**: benchmark documentado de MB/s por método y tamaño de bloque.
- **Verificación independiente**: nunca confíes solo en la propia herramienta para validar un borrado; contrasta con utilidades del SO (`cmp`, `hexdump`, `sha256sum`, `Get-FileHash`).

---

## 7. FORMA DE TRABAJAR CONMIGO

- Trabaja de forma autónoma dentro de cada fase, pero **detente y pregunta** antes de: cualquier operación destructiva por primera vez en cada plataforma, cambios de arquitectura importantes, o si detectas riesgo para un disco que no sea el de prueba.
- Al final de cada fase, imprime un resumen: ✅ hecho, 🧪 probado (con números), ⚠️ riesgos, ➡️ siguiente fase.
- Mantén `PROGRESS.md` actualizado para poder retomar la sesión si se corta.
- Commits pequeños y descriptivos; ramas por fase; no subas secretos.
- Si algo no se puede probar (por ejemplo, ATA Secure Erase en discos virtuales), dilo claramente, implementa la detección de capacidades y deja el test marcado como "requiere hardware real" en lugar de fingir que pasa.
- Comienza ahora por la **FASE 0**.
