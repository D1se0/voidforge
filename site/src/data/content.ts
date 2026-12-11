// Single source of truth for the facts shown on the site. Keep in sync with the repo docs (README, SECURITY, RECOVERY, TEST_REPORT).
export const REPO = (import.meta.env.VITE_REPO_URL as string | undefined) ?? "https://github.com/OWNER/voidforge";
export const VERSION = "1.0.0";

export interface Method { id: string; passes: number; ssd: boolean; desc: string; patterns: string[] }
export const METHODS: Method[] = [
  { id: "zero", passes: 1, ssd: true, desc: "Una pasada de 0x00. Suficiente para discos modernos (NIST 800-88 Clear).", patterns: ["00"] },
  { id: "one", passes: 1, ssd: true, desc: "Una pasada de 0xFF.", patterns: ["FF"] },
  { id: "random", passes: 1, ssd: true, desc: "Una pasada de datos de un CSPRNG ChaCha20.", patterns: ["RND"] },
  { id: "nist-clear", passes: 1, ssd: true, desc: "NIST 800-88 Clear: 1 pasada + verificación. Suficiente salvo que el disco salga de la organización con datos muy sensibles.", patterns: ["00"] },
  { id: "hmg-baseline", passes: 1, ssd: true, desc: "HMG IS5 baseline: 1 pasada de ceros.", patterns: ["00"] },
  { id: "dod", passes: 3, ssd: false, desc: "DoD 5220.22-M: 0x00, 0xFF, aleatorio (3 pasadas).", patterns: ["00", "FF", "RND"] },
  { id: "hmg-enhanced", passes: 3, ssd: false, desc: "HMG IS5 enhanced: 0x00, 0xFF, aleatorio con verificación.", patterns: ["00", "FF", "RND"] },
  { id: "dod-ece", passes: 7, ssd: false, desc: "DoD 5220.22-M ECE: 7 pasadas.", patterns: ["00", "FF", "RND", "00", "FF", "RND", "RND"] },
  { id: "schneier", passes: 7, ssd: false, desc: "Schneier: 0xFF, 0x00 y 5 pasadas aleatorias.", patterns: ["FF", "00", "RND", "RND", "RND", "RND", "RND"] },
  { id: "gutmann", passes: 35, ssd: false, desc: "Gutmann, 35 pasadas: pensado para discos MFM/RLL obsoletos, excesivo hoy.", patterns: Array.from({ length: 35 }, (_, i) => (i < 4 || i > 30 ? "RND" : ["55", "AA", "92", "49", "24", "00", "11", "22", "33", "44", "66", "77", "88", "99", "BB", "CC", "DD", "EE", "FF"][i % 19])) },
  { id: "headers", passes: 1, ssd: true, desc: "Rápido: pone a cero los primeros y últimos 16 MiB (tablas de particiones, firmas de FS). NO es un borrado seguro.", patterns: ["00"] },
];

export interface Flag { name: string; arg?: string; desc: string }
export interface Command { id: string; summary: string; destructive: boolean; flags: Flag[]; example: string }
export const COMMANDS: Command[] = [
  { id: "list", summary: "Lista los dispositivos con modelo, bus, particiones y motivos de protección.", destructive: false, flags: [{ name: "--json", desc: "Salida JSON legible por máquinas." }], example: "voidforge list --json" },
  { id: "watch", summary: "Vigila altas y bajas de dispositivos (hot-plug).", destructive: false, flags: [], example: "voidforge watch" },
  { id: "methods", summary: "Muestra los métodos de borrado disponibles, sus pasadas y si son útiles en SSD.", destructive: false, flags: [], example: "voidforge methods" },
  { id: "wipe", summary: "Borrado seguro de un dispositivo completo. Simulación (dry-run) salvo VOIDFORGE_ALLOW_DESTRUCTIVE=1.", destructive: true, example: "voidforge wipe --device /dev/sdb --method dod --verify last --yes",
    flags: [
      { name: "--device", arg: "ID|RUTA", desc: "Dispositivo (DISK-1, /dev/sdb, \\\\.\\PHYSICALDRIVE1). Obligatorio." },
      { name: "--method", arg: "MÉTODO", desc: "zero, one, random, nist-clear, dod, dod-ece, schneier, gutmann, hmg-baseline, hmg-enhanced, headers o pattern:XX (1 a 3 bytes en hex)." },
      { name: "--verify", arg: "none|last|every|sample:N", desc: "Verificación por lectura: ninguna, última pasada, cada pasada o N muestras aleatorias." },
      { name: "--block-size", arg: "BYTES", desc: "Tamaño de bloque de E/S (por defecto 1 MiB)." },
      { name: "--checkpoint", arg: "FICHERO", desc: "Guarda el progreso para poder reanudar tras un corte." },
      { name: "--resume", desc: "Reanuda desde el checkpoint (valida que es el mismo disco)." },
      { name: "--no-direct", desc: "Desactiva O_DIRECT / FILE_FLAG_NO_BUFFERING (por defecto se usa E/S directa)." },
      { name: "--release", desc: "Desmonta/desactiva automáticamente volúmenes montables antes de borrar (nunca discos de sistema)." },
      { name: "--yes", desc: "Salta la confirmación interactiva (solo CLI; la GUI no puede)." },
      { name: "--confirm", arg: "ID|SERIE4", desc: "Confirmación no interactiva: id del disco o últimos 4 del número de serie." },
      { name: "--cert", arg: "FICHERO", desc: "Escribe el certificado de borrado en JSON (con HMAC si hay clave en VOIDFORGE_CERT_KEY)." },
      { name: "--cert-pdf", desc: "Además del JSON, escribe el PDF junto a él (mismo nombre, extensión .pdf)." },
      { name: "--audit-log", arg: "FICHERO", desc: "Ruta del log de auditoría encadenado por hash (o VOIDFORGE_AUDIT_LOG; por defecto voidforge-audit.jsonl)." },
      { name: "--json", desc: "Informe final en JSON." },
      { name: "--i-know-what-im-doing", desc: "Único modo de saltar la protección del disco de sistema. Solo CLI, nunca GUI/helper." },
    ] },
  { id: "format", summary: "Crea la tabla de particiones y formatea. Valida el plan antes de tocar nada.", destructive: true, example: "voidforge format --device DISK-1 --table gpt --part ntfs:1024:Datos --part ext4:rest:Linux --yes",
    flags: [
      { name: "--device", arg: "ID|RUTA", desc: "Dispositivo destino." },
      { name: "--template", arg: "NOMBRE", desc: "usb-universal (GPT+exFAT), linux-disk (GPT+ext4), windows-disk (GPT+NTFS), bootable-usb (MBR+FAT32 arrancable)." },
      { name: "--table", arg: "gpt|mbr", desc: "Tipo de tabla de particiones." },
      { name: "--part", arg: "FS:TAMAÑO_MiB|rest:ETIQUETA[:opciones]", desc: "Una partición; repetible hasta 16. FS: ext4, ext3, xfs, btrfs, ntfs, exfat, fat32, fat16, swap." },
      { name: "--full", desc: "Formato completo: rellena de ceros antes (por defecto es rápido)." },
      { name: "--release / --yes / --confirm / --json", desc: "Igual que en wipe." },
    ] },
  { id: "image", summary: "Crea una imagen bit a bit de un dispositivo (solo lectura) para recuperar sobre la copia.", destructive: false, example: "voidforge image --source /dev/sdb --dest ~/VoidForge/sdb.img", flags: [{ name: "--source", arg: "ID|RUTA", desc: "Origen (solo se abre en lectura)." }, { name: "--dest", arg: "FICHERO", desc: "Imagen de destino; se rechaza si está en el propio origen." }] },
  { id: "recover scan", summary: "Escanea un origen buscando archivos (sistema de ficheros + carving por firmas).", destructive: false, example: "voidforge recover scan --source disk.img --session s.json --types jpg,pdf --only-deleted",
    flags: [
      { name: "--source", arg: "ID|RUTA|IMG", desc: "Dispositivo o imagen. Se abre siempre en solo lectura." },
      { name: "--session", arg: "FICHERO", desc: "Sesión JSON reanudable: se guarda el progreso." },
      { name: "--types", arg: "jpg,pdf,…", desc: "Limita a estos tipos (48 disponibles: ver `recover types`)." },
      { name: "--only-deleted", desc: "Solo archivos marcados como borrados." },
      { name: "--no-quick / --no-deep", desc: "Desactiva el escaneo rápido de metadatos / el profundo (carving)." },
      { name: "--size", arg: "BYTES", desc: "Limita la zona examinada (útil en discos enormes)." },
      { name: "--align", arg: "512..4096", desc: "Alineación del carving." },
      { name: "--stop-at", arg: "BYTES", desc: "Detiene el carving en este desplazamiento (reanudable)." },
      { name: "--fresh", desc: "Ignora la sesión existente y empieza de cero." },
    ] },
  { id: "recover list", summary: "Lista lo encontrado en una sesión con calidad, tamaño y origen.", destructive: false, example: "voidforge recover list --session s.json --json", flags: [{ name: "--session", arg: "FICHERO", desc: "Sesión creada por scan." }, { name: "--json", desc: "Salida JSON." }] },
  { id: "recover extract", summary: "Extrae archivos de la sesión a una carpeta que NO esté en el origen.", destructive: false, example: "voidforge recover extract --source disk.img --session s.json --dest ~/VoidForge/rec --verify-source",
    flags: [
      { name: "--dest", arg: "CARPETA", desc: "Destino. Se rechaza (y no se crea nada) si está en un sistema de ficheros del origen." },
      { name: "--ids", arg: "1,2,3", desc: "Solo estos ids." },
      { name: "--min-quality", arg: "0-100", desc: "Calidad mínima." },
      { name: "--keep-paths", desc: "Conserva la estructura de carpetas original." },
      { name: "--verify-source", desc: "Calcula SHA-256 del origen antes y después y falla si cambió." },
      { name: "--report", arg: "FICHERO", desc: "Informe JSON de la extracción." },
    ] },
  { id: "recover partitions", summary: "Detecta particiones (incluidas borradas) en un origen.", destructive: false, example: "voidforge recover partitions --source disk.img", flags: [{ name: "--source", arg: "ID|RUTA|IMG", desc: "Origen." }] },
  { id: "recover types", summary: "Lista los 48 tipos de archivo reconocidos por firma.", destructive: false, example: "voidforge recover types", flags: [] },
  { id: "hw-caps", summary: "Detecta las capacidades de borrado por hardware (TRIM, ATA Secure Erase, NVMe Sanitize…).", destructive: false, example: "voidforge hw-caps --device /dev/nvme0n1", flags: [{ name: "--device", arg: "ID|RUTA", desc: "Dispositivo a consultar." }] },
  { id: "hw-erase", summary: "Borrado por hardware cuando el disco lo soporta. REQUIERE HARDWARE REAL: no validado en discos virtuales.", destructive: true, example: "voidforge hw-erase --device /dev/nvme0n1 --confirm DISK-2", flags: [{ name: "--device", arg: "ID|RUTA", desc: "Dispositivo." }, { name: "--yes / --confirm", desc: "Confirmación." }] },
  { id: "shred", summary: "Destruye un fichero concreto (sobrescritura + borrado).", destructive: true, example: "voidforge shred ~/secreto.txt --method dod", flags: [{ name: "--method", arg: "MÉTODO", desc: "Método de sobrescritura." }] },
  { id: "free-space", summary: "Sobrescribe el espacio libre de un directorio (limpia restos de archivos borrados).", destructive: true, example: "voidforge free-space ~/ --method zero", flags: [{ name: "--method", arg: "MÉTODO", desc: "Método de sobrescritura." }] },
  { id: "cert-verify", summary: "Verifica la integridad (hash y HMAC) de un certificado de borrado.", destructive: false, example: "voidforge cert-verify cert.json", flags: [] },
];

export const FILE_TYPES = "7z apk avi bmp bz2 cab class dex dll doc docx elf evtx exe flac flv gif gz iso jar jpg lnk m4a macho mid mkv mov mp3 mp4 odp ods odt ogg pcap pdf png ppt pptx psd pst rar regf rtf sqlite tar tif wav webm webp wmv xls xlsx xz zip zst".split(" ");

export const RINGS = [
  { name: "Simulación por defecto", body: "Sin VOIDFORGE_ALLOW_DESTRUCTIVE=1 todo es un dry-run: se calcula, se valida y se registra, pero no se escribe ni un byte." },
  { name: "Lista blanca de pruebas", body: "VOIDFORGE_TEST_DEVICES restringe las operaciones reales a los dispositivos listados (id o ruta). Cualquier otro se rechaza." },
  { name: "Protección del sistema", body: "Se bloquean discos con /, /boot, C:\\, EFI, swap, volúmenes montados o en uso. Solo la CLI con --i-know-what-im-doing puede saltarlo: la GUI y el helper no pueden, ni por protocolo." },
  { name: "Confirmación multipaso", body: "Resumen, casilla, escribir el id del disco o los 4 últimos del serial y cuenta atrás cancelable. El helper la impone en el servidor: un token de un solo uso, con caducidad y retardo mínimo." },
  { name: "Helper saneado", body: "La GUI no tiene privilegios. Habla con un helper por un socket local, con esquema estricto (sin campos desconocidos), ids sin rutas, tope de tamaño, límite de tasa y autenticación con token + peercred." },
  { name: "Auditoría inmutable", body: "Cada petición y cada paso (también los rechazos) se escribe en un JSONL encadenado por hash, propiedad del helper (0600). Se verifica con voidforge-helper audit-verify." },
];

export const IPC_STEPS: { dir: "→" | "←"; text: string; note: string }[] = [
  { dir: "→", text: '{"id":1,"op":"hello","token":"•••••","client":"voidforge-gui","version":1}', note: "La GUI se identifica. El token lo inyecta el relay de Tauri: el contenido web nunca lo ve." },
  { dir: "←", text: '{"id":1,"ok":true,"result":{"mode":"dry-run","protocol":1,"min_confirm_delay_secs":5}}', note: "El helper informa del modo y del retardo mínimo de confirmación." },
  { dir: "→", text: '{"id":2,"op":"prepare","action":{"kind":"wipe","device_id":"DISK-1","method":"dod","verify":"last","release":true}}', note: "Paso 1: prepare. El helper vuelve a enumerar el disco por su cuenta y pasa el Guard." },
  { dir: "←", text: '{"id":2,"ok":true,"result":{"confirm_id":"9f2c…","mode":"dry-run","summary":["ERASE ALL DATA on DISK-1 …"],"min_delay_secs":5}}', note: "Devuelve un confirm_id aleatorio de un solo uso (caduca a los 120 s)." },
  { dir: "→", text: '{"id":3,"op":"execute","confirm_id":"9f2c…","acknowledged":true,"typed":"DISK-1"}', note: "Paso 2: execute con la casilla y la frase escrita." },
  { dir: "←", text: '{"id":3,"ok":true,"result":{"job_id":1,"mode":"dry-run"}}', note: "Se comprueba la huella del disco (ruta, tamaño, serie, modelo) y se vuelve a pasar el Guard." },
  { dir: "←", text: '{"event":"progress","job":1,"data":{"pass":2,"passes":3,"overall_percent":41.2,"mb_per_s":1033}}', note: "Eventos de progreso limitados a ~4/s." },
  { dir: "←", text: '{"event":"job_done","job":1,"status":"completed","result":{"certificate":"…/voidforge-cert-disk-1-1.json"}}', note: "Fin del trabajo: certificado JSON + PDF y entradas de auditoría." },
];

export const IPC_OPS = [
  ["hello", "Autenticación (obligatorio el primero)"], ["ping", "Latido"], ["list_devices", "Dispositivos y protección"],
  ["prepare", "Valida y prepara wipe/format"], ["execute", "Ejecuta con confirmación"], ["cancel", "Cancela un trabajo"], ["jobs", "Estado de trabajos"],
  ["image", "Imagen de solo lectura"], ["recover_scan", "Escaneo de recuperación"], ["recover_list", "Lista de resultados"], ["recover_extract", "Extracción confinada"],
];

export const TESTS = [
  { label: "Tests Rust (core, cli, helper)", value: 113, total: 113 },
  { label: "Linux · borrado (incl. disco real de 20 GiB)", value: 32, total: 32 },
  { label: "Linux · formato y particionado", value: 61, total: 61, note: "4 omitidos (herramientas ausentes)" },
  { label: "Linux · recuperación", value: 40, total: 40 },
  { label: "Linux · helper + IPC", value: 32, total: 32 },
  { label: "Windows · borrado (Disk 1, SHA-256 independiente)", value: 9, total: 9 },
  { label: "Windows · formato y particionado", value: 14, total: 14 },
  { label: "Windows · helper por TCP loopback", value: 10, total: 10 },
  { label: "Empaquetado · Linux .deb", value: 13, total: 13 },
  { label: "Empaquetado · Windows instalador", value: 11, total: 11 },
  { label: "GUI · accesibilidad WCAG A/AA", value: 5, total: 5, note: "0 violaciones en 5 pantallas" },
];

export const RECALL = [
  { fs: "NTFS · borrado (Windows)", recall: 1.0, precision: 0.91 },
  { fs: "NTFS · formato rápido (Windows)", recall: 0.9, precision: 0.9 },
  { fs: "ext4 · formato rápido", recall: 1.0, precision: 0.87 },
  { fs: "ext4 · borrado", recall: 0.75, precision: 0.63 },
  { fs: "ext4 + discard (TRIM)", recall: 0, precision: 0 },
  { fs: "Disco puesto a ceros", recall: 0, precision: 0 },
];

export type Status = "done" | "next" | "research" | "later";
export const ROADMAP: { title: string; status: Status; body: string; tag: string }[] = [
  { title: "Validación en hardware real", status: "next", tag: "Seguridad", body: "ATA Secure Erase, NVMe Sanitize/Format y TRIM en SSD/NVMe físicos, con informe por modelo. Hoy solo se prueba en discos virtuales." },
  { title: "Instaladores firmados", status: "next", tag: "Distribución", body: "Firma de código en Windows (SmartScreen) y paquetes .deb/.rpm firmados con repositorio propio." },
  { title: "AppImage y MSI", status: "next", tag: "Distribución", body: "Más formatos de instalación; el helper necesitará instalarse en ruta fija por la política polkit." },
  { title: "CI ejecutada en GitHub", status: "next", tag: "Calidad", body: "Los workflows existen: validar matriz Linux/Windows en runners reales y publicar los artefactos automáticamente." },
  { title: "Canal seguro en Windows (named pipe)", status: "research", tag: "Seguridad", body: "Sustituir TCP loopback + token por una named pipe con ACL por usuario, equivalente al SO_PEERCRED de Linux." },
  { title: "Salud del disco (SMART/NVMe log)", status: "research", tag: "Funciones", body: "Pantalla de salud previa al borrado/recuperación y alertas de sectores defectuosos." },
  { title: "Medio de arranque VoidForge Live", status: "later", tag: "Funciones", body: "ISO arrancable para borrar el disco del sistema desde fuera, sin tocar el sistema operativo en ejecución." },
  { title: "Más idiomas y plantillas", status: "later", tag: "Experiencia", body: "Traducciones de la GUI más allá de ES/EN, y plantillas de formato y de informes personalizables." },
  { title: "Más tipos de archivo y reconstrucción", status: "later", tag: "Recuperación", body: "Más firmas, mejor reconstrucción de archivos fragmentados y formatos de contenedor (RAW de cámaras, bases de datos)." },
  { title: "Programación y políticas", status: "later", tag: "Funciones", body: "Borrados programados y perfiles de política (método por tipo de medio) para flotas de equipos." },
  { title: "macOS", status: "later", tag: "Plataformas", body: "Descubrimiento y borrado en macOS (diskutil) con el mismo modelo de seguridad." },
  { title: "Núcleo, CLI, helper y GUI 1.0", status: "done", tag: "Hecho", body: "Motor de borrado, formato, recuperación, helper con IPC endurecido, GUI Tauri, instaladores y pruebas en Linux y Windows." },
];

export const FAQ = [
  ["¿Puede borrar el disco de mi sistema por error?", "No. Está bloqueado por defecto; la GUI y el helper no tienen forma de saltarse la protección y la CLI exige el flag explícito --i-know-what-im-doing. Además todo es simulación hasta activar VOIDFORGE_ALLOW_DESTRUCTIVE=1."],
  ["¿Es válido para SSD y NVMe?", "Sobrescribir no garantiza borrar todas las celdas por el nivelado de desgaste y el sobreaprovisionamiento. Usa el Secure Erase/Sanitize del disco cuando exista (hw-caps / hw-erase); está marcado como pendiente de validar en hardware real."],
  ["¿Puede recuperar archivos de un SSD con TRIM?", "Normalmente no: tras un TRIM/discard el controlador devuelve ceros. En las pruebas, ext4 con discard y un disco a ceros dan 0 % de recuperación, por diseño."],
  ["¿Por qué pide contraseña o UAC al abrir la GUI?", "Porque arranca el helper, la única parte con privilegios. La GUI en sí nunca se ejecuta como administrador y se niega a arrancar como root."],
  ["¿Dónde se guardan los certificados y los logs?", "Certificados y archivos recuperados bajo ~/VoidForge. El log de auditoría en /var/log/voidforge (Linux) o %ProgramData%\\VoidForge (Windows), solo legible por el helper."],
  ["¿Cómo verifico que el borrado fue real?", "Con la verificación integrada (--verify), con el certificado (cert-verify) y de forma independiente: cmp contra /dev/zero en Linux o un SHA-256 del disco completo contra el de la misma cantidad de ceros en Windows, como hacen nuestras pruebas."],
  ["¿Por qué los instaladores no están firmados?", "Todavía no hay certificado de firma de código. Aparecerán avisos de SmartScreen/paquete hasta que se firmen (está en la hoja de ruta). Comprueba siempre los SHA256SUMS de la release."],
  ["¿Qué sistemas son compatibles?", "Linux (probado con .deb, polkit, webkit2gtk 4.1) y Windows 11 x64 (WebView2). macOS está en la hoja de ruta."],
];
