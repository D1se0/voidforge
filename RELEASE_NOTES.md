Novedades de la v1.2.1: **botón QUIT, navegación protegida durante los procesos, «Preparar disco» (tabla de particiones, sistema de archivos y montaje opcional) y corrección del registro de auditoría**.

### Descargas
| Sistema | Archivo | Qué incluye |
|---|---|---|
| Debian / Ubuntu | `voidforge_<versión>_amd64.deb` (+ repositorio apt) | GUI, CLI, helper, polkit, claves y documentación |
| Fedora / RHEL | `voidforge-<versión>-1.x86_64.rpm` (+ repositorio dnf) | Igual que el .deb |
| Windows 11 x64 | `VoidForge_<versión>_x64-setup.exe` | Instalador con GUI, CLI y helper (firmado con certificado autofirmado) |

### Novedades
- **QUIT**: botón en la barra lateral que cierra la aplicación **y el helper** (cancelando antes lo que esté en marcha, con aviso). La X de la ventana hace lo mismo; no quedan procesos huérfanos.
- **Navegación protegida**: con un proceso en marcha solo se puede navegar dentro de su sección; el resto y el cambio de modo quedan bloqueados hasta que termine. Si el helper desaparece, el bloqueo se libera y el trabajo queda como `interrupted`.
- **Preparar disco**: para discos borrados/vacíos, elige tabla de particiones (GPT/MBR), sistema de archivos, nombre y si montarlo al terminar (Linux `/run/media/<usuario>/…`, Windows letra de unidad). CLI: `format --mount` / `--no-mount`.
- **Corregido**: el helper no arrancaba con «chain broken at line N» si dos procesos escribían a la vez en el registro de auditoría; ahora las escrituras se serializan con `flock`.
- La barra lateral es fija y los diálogos se pintan sobre el resto de la página.
- **Corregido**: en Windows, la recuperación fallaba con `path is outside the allowed output folders` (rutas con prefijo `\\?\`, separadores mixtos y mayúsculas). Reproducido y verificado en una VM Windows.
- **Hot-plug**: los discos conectados con la herramienta abierta aparecen solos (con aviso); los identificadores no se renumeran.
- **Tipo de disco** (HDD/SSD/NVMe/USB/SD/virtual…), **etiquetas** y **recomendaciones** por acción; método desaconsejado avisado en el asistente.
- **Salud**: SMART (ATA) y registro de salud NVMe, bajo demanda; en Windows vía Storage. **Informe de hardware por modelo** (JSON + Markdown).
- **Linux**: diálogo de arranque que pide privilegios; autenticación del sistema (polkit) o contraseña de sudo en el propio diálogo.
- **Firmas**: `.deb`/`.rpm`/`SHA256SUMS` firmados con GPG, repositorios apt y dnf, ejecutables e instalador de Windows con Authenticode (autofirmado, con sello de tiempo).

### Limitaciones conocidas
- Certificado **autofirmado**: SmartScreen seguirá avisando en Windows; hay que importar el `.cer` publicado para que se considere de confianza.
- El informe por modelo lista capacidades ATA/NVMe/TRIM pero **no** se ha validado destructivamente en hardware físico real (`validated_on_hardware: false`).
- Diálogos reales de polkit/UAC con paquetes instalados y el `.rpm` en Fedora no se han probado aquí (sí con simulaciones y la GUI real bajo Xvfb).
- Comprueba siempre los SHA-256 de abajo antes de instalar.
