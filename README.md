<div align="center">

<img src="app/src-tauri/icons/icon.png" width="120" alt="VoidForge logo" />

# V O I D F O R G E

**La forja donde los discos se borran de verdad, se formatean sin sorpresas y se recuperan sin tocar el original.**

*Secure disk wipe · Format & partition · Data recovery — for Linux and Windows*

[![CI](https://img.shields.io/github/actions/workflow/status/D1se0/voidforge/ci.yml?branch=main&style=for-the-badge&label=CI&logo=githubactions&logoColor=white&color=2ea043)](https://github.com/D1se0/voidforge/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/D1se0/voidforge?style=for-the-badge&color=ff6a00&logo=github)](https://github.com/D1se0/voidforge/releases/latest)
[![Web](https://img.shields.io/badge/docs-sitio_web-35e0d0?style=for-the-badge&logo=githubpages&logoColor=black)](https://d1se0.github.io/voidforge/)
[![Rust](https://img.shields.io/badge/Rust-core-b7410e?style=for-the-badge&logo=rust&logoColor=white)](#-arquitectura)
[![Tauri](https://img.shields.io/badge/Tauri-2-24c8db?style=for-the-badge&logo=tauri&logoColor=white)](#-interfaz-gráfica)
[![License](https://img.shields.io/badge/licencia-MIT-8a93a3?style=for-the-badge)](LICENSE)

[**🌐 Documentación interactiva**](https://d1se0.github.io/voidforge/) ·
[**⬇️ Descargas**](https://github.com/D1se0/voidforge/releases/latest) ·
[**📘 Guía de usuario**](USER_GUIDE.md) ·
[**🛡️ Seguridad**](SECURITY.md) ·
[**🧪 Informe de pruebas**](TEST_REPORT.md)

<br/>

<img src="docs/screenshots/07-wipe-running-heatmap.png" width="860" alt="Borrado en curso con mapa de calor por bloque" />

</div>

---

## ✨ En una frase

VoidForge es una suite gráfica y de línea de comandos escrita en **Rust** que borra discos de forma segura, los formatea y particiona, y recupera datos borrados — diseñada alrededor de una idea: **que sea imposible destruir lo que no querías destruir.**

<table>
<tr>
<td width="33%" valign="top">

### 🔥 Borrado seguro
11 métodos (NIST Clear, DoD, Gutmann…), verificación por lectura, checkpoint para reanudar, E/S directa y **certificado** JSON/PDF con HMAC.

</td>
<td width="33%" valign="top">

### 🧱 Formato y particionado
GPT/MBR, hasta 16 particiones, **ext4 · xfs · btrfs · NTFS · exFAT · FAT32** y más. El plan se valida antes de tocar nada.

</td>
<td width="33%" valign="top">

### 🔎 Recuperación
Solo lectura. Escaneo del sistema de ficheros + *carving* por firmas de **48 tipos**. **Explorador visual** de lo borrado: árbol de carpetas, búsqueda, filtros, vista previa (imagen/texto/hex) y recuperación de **un archivo, una selección, lo filtrado o todo**. Verifica con SHA-256 que el origen no cambió.

### ◎ Verificación visual (v1.1)
Tras un borrado con ceros, **comprueba el disco** en solo lectura: mapa animado de toda la superficie, veredicto **DISCO LIMPIO / QUEDAN DATOS**, entropía, SHA-256 de la superficie completa y volcados hexadecimales de muestras.

### 🩺 Tipo de disco, salud y consejos (v1.2)
Detecta solo el tipo (**HDD, SSD, NVMe, USB flash/HDD, tarjeta SD, virtual, imagen**), muestra **etiquetas** (TRIM, desgaste, extraíble…) y da **recomendaciones** al borrar, formatear o recuperar (p. ej. «en SSD/NVMe prefiere Secure Erase / Sanitize; el borrado por sobrescritura no alcanza las celdas reservadas»). **Salud SMART / registro NVMe** bajo demanda, e **informe de hardware por modelo** (JSON + Markdown, con solo los 4 últimos dígitos del nº de serie). Los discos nuevos **aparecen sin cerrar la herramienta** (hot-plug).

### ⌗ Preparar un disco recién borrado (v1.2.1)
Un disco borrado con ceros **no se monta** al conectarlo: no tiene tabla de particiones ni sistema de archivos, está vacío. La pestaña **Preparar disco** lo deja listo: eliges **tabla de particiones** (GPT/MBR), **sistema de archivos** (ext4, exFAT, NTFS, FAT32, XFS, Btrfs en Linux; NTFS, exFAT y FAT32 en Windows), el **nombre del volumen** y si quieres **montarlo al terminar**. Sin marcar «montar», el disco queda formateado pero sin montar (en Linux, sin montaje; en Windows, sin letra de unidad). Marcado, se monta para ti (Linux: `/run/media/<usuario>/<nombre>`, con tus permisos; Windows: letra de unidad). Lo mismo desde la línea de comandos: `voidforge format --device … --table gpt --part exfat:rest:MiUSB --mount` (o `--no-mount`).

### ⏻ QUIT y navegación protegida (v1.2.1)
El botón **QUIT** de la barra lateral cierra la aplicación **y el helper privilegiado** (si hay un proceso en marcha lo cancela, avisando antes); la X de la ventana hace lo mismo, así no quedan procesos huérfanos. Mientras hay un proceso en marcha (borrado, formato, verificación, escaneo o recuperación) el resto de secciones quedan **bloqueadas**: solo puedes moverte dentro de la sección activa hasta que termine o lo detengas.

### 🔐 Arranque con privilegios (Linux)
Al abrir VoidForge sin privilegios aparece un diálogo: aceptas y se pide la autenticación del sistema (polkit) o, si lo prefieres, **tu contraseña de sudo directamente en el diálogo** (se envía solo a `sudo` por stdin y se descarta). La ventana sigue siendo tu usuario; solo se eleva el helper.

</td>
</tr>
</table>

## 🛡️ Seguro por diseño

Cada operación destructiva atraviesa **seis capas independientes**. Si una falla, las otras siguen protegiendo.

| # | Capa | Qué garantiza |
|:-:|---|---|
| 1 | **Simulación por defecto** | Sin `VOIDFORGE_ALLOW_DESTRUCTIVE=1` todo es *dry-run*: ni un byte se escribe. |
| 2 | **Lista blanca de pruebas** | `VOIDFORGE_TEST_DEVICES` limita las operaciones reales a los dispositivos listados. |
| 3 | **Protección del sistema** | `/`, `/boot`, `C:\`, EFI, swap y volúmenes en uso quedan bloqueados. Solo la **CLI** con `--i-know-what-im-doing` puede saltarlo; la GUI y el helper **no pueden, ni por protocolo**. |
| 4 | **Confirmación multipaso** | Resumen → casilla → escribir el id del disco o los 4 últimos del serial → cuenta atrás cancelable. Impuesta también **en el servidor**. |
| 5 | **Helper saneado** | La GUI no tiene privilegios. Esquema JSON cerrado, ids en lugar de rutas, límite de tasa y autenticación por token + `SO_PEERCRED`. |
| 6 | **Auditoría inmutable** | Cada petición y rechazo se registra en un JSONL **encadenado por hash**; se comprueba con `voidforge-helper audit-verify`. |

## 🏗️ Arquitectura

```mermaid
flowchart LR
    subgraph U["👤 Tu usuario (sin privilegios)"]
        GUI["🖥️ GUI<br/>React + Tauri 2"]
        RELAY["Relay Tauri<br/>(inyecta el token)"]
        CLI["⌨️ CLI<br/><code>voidforge</code>"]
    end
    subgraph P["🔐 Privilegiado (pkexec / UAC)"]
        HELPER["Helper<br/><code>voidforge-helper</code>"]
        GUARD{{"Guard de seguridad"}}
        AUDIT[("Auditoría<br/>hash-chained")]
    end
    CORE["⚙️ Motor Rust<br/><code>voidforge-core</code>"]
    DISK[("💽 Disco")]

    GUI --> RELAY -->|"JSONL · socket local<br/>token + peercred"| HELPER
    HELPER --> GUARD --> CORE
    CLI --> GUARD
    HELPER -.-> AUDIT
    CORE --> DISK
```

| Crate / carpeta | Responsabilidad |
|---|---|
| [`crates/core`](crates/core) | Motor: descubrimiento de discos, borrado, formato, recuperación, `Guard`, auditoría, protocolo IPC |
| [`crates/cli`](crates/cli) | Binario `voidforge` |
| [`crates/helper`](crates/helper) | Binario `voidforge-helper`: único componente que toca discos |
| [`app/`](app) | GUI Tauri 2 + React 18 + TypeScript + Tailwind + Framer Motion |
| [`site/`](site) | Sitio web de documentación (GitHub Pages) |
| [`packaging/`](packaging) | `.deb` + política polkit, instalador NSIS |
| [`tests/`](tests) | Scripts de integración Linux y Windows |

## 📥 Instalación

| Sistema | Archivo | Pasos |
|---|---|---|
| 🐧 **Debian / Ubuntu** | `voidforge_<versión>_amd64.deb` | Con repositorio firmado (recomendado): ver abajo. O `sudo apt install ./voidforge_1.2.1_amd64.deb`. |
| 🐧 **Fedora / RHEL** | `voidforge-<versión>-1.x86_64.rpm` | Repositorio firmado (abajo) o `sudo dnf install ./voidforge-1.2.1-1.x86_64.rpm`. |
| 🪟 **Windows 11 x64** | `VoidForge_<versión>_x64-setup.exe` | Ejecuta el instalador (por máquina). Al abrir la app aceptará el aviso de UAC para el helper. Silencioso: `…-setup.exe /S`. |

Descárgalos desde [**Releases**](https://github.com/D1se0/voidforge/releases/latest) y **comprueba siempre `SHA256SUMS`**:

```bash
sha256sum -c SHA256SUMS --ignore-missing
```

### Repositorios firmados (apt / dnf)
```bash
# Debian / Ubuntu
sudo install -d /usr/share/keyrings
curl -fsSL https://d1se0.github.io/voidforge/voidforge-archive-keyring.gpg | sudo tee /usr/share/keyrings/voidforge-archive-keyring.gpg >/dev/null
echo "deb [signed-by=/usr/share/keyrings/voidforge-archive-keyring.gpg] https://d1se0.github.io/voidforge/apt stable main" | sudo tee /etc/apt/sources.list.d/voidforge.list
sudo apt update && sudo apt install voidforge

# Fedora / RHEL
sudo curl -fsSL -o /etc/yum.repos.d/voidforge.repo https://d1se0.github.io/voidforge/voidforge.repo
sudo dnf install voidforge
```
Huella GPG: `4ADC AA1F 7B33 070D 638C F0FC 64A5 554E F4D2 08B5` (comprueba también `packaging/signing/FINGERPRINTS.txt`).

> [!WARNING]
> Las firmas son **autofirmadas** (sin coste, verificables con la huella publicada). En Windows, SmartScreen **seguirá avisando** hasta que ganes reputación o uses un certificado de una CA; para confiar en el nuestro importa `voidforge-codesign.cer` (ver [docs/SIGNING.md](docs/SIGNING.md)).

## 🚀 Primeros pasos con la CLI

```bash
# 1 · Mira los discos (los de sistema aparecen bloqueados)
voidforge list

# 2 · Simula: sin VOIDFORGE_ALLOW_DESTRUCTIVE no se escribe nada
voidforge wipe --device DISK-2 --method nist-clear --verify last --cert cert.json

# 3 · Cuando estés seguro, en real, con certificado PDF
VOIDFORGE_ALLOW_DESTRUCTIVE=1 \
  voidforge wipe --device DISK-2 --method nist-clear --verify last --cert cert.json --cert-pdf

# 4 · Verifica el certificado
voidforge cert-verify cert.json
```

<details>
<summary><b>📋 Todos los comandos</b></summary>

| Comando | Para qué sirve |
|---|---|
| `list` · `watch` | Dispositivos con modelo, bus, particiones y motivos de protección · vigilancia hot-plug |
| `methods` | Métodos de borrado, pasadas y si son útiles en SSD |
| `wipe` | Borrado seguro de un dispositivo completo |
| `format` | Tabla de particiones + formato (`--template` o `--part FS:MiB:ETIQUETA`) |
| `image` | Imagen bit a bit de solo lectura |
| `recover scan · list · extract · partitions · types` | Recuperación sobre dispositivo o imagen |
| `hw-caps` · `hw-erase` | Capacidades y borrado por hardware (TRIM, ATA Secure Erase, NVMe Sanitize) |
| `shred` · `free-space` | Destruir un fichero · sobrescribir el espacio libre |
| `cert-verify` | Verificar un certificado de borrado |

Todos aceptan `--json`. Referencia completa y constructor interactivo en la [web](https://d1se0.github.io/voidforge/#cli).

</details>

<details>
<summary><b>🧮 Métodos de borrado</b></summary>

| Método | Pasadas | Notas |
|---|:-:|---|
| `zero` · `one` · `random` | 1 | 0x00 · 0xFF · ChaCha20 CSPRNG |
| `nist-clear` | 1 | NIST 800-88 Clear + verificación |
| `hmg-baseline` | 1 | HMG IS5 baseline |
| `dod` · `hmg-enhanced` | 3 | 0x00, 0xFF, aleatorio |
| `dod-ece` · `schneier` | 7 | DoD ECE · Schneier |
| `gutmann` | 35 | Pensado para discos MFM/RLL; excesivo hoy |
| `headers` | 1 | Solo primeros/últimos 16 MiB. **No** es un borrado seguro |
| `pattern:XX` | 1 | Patrón de 1 a 3 bytes hex |

</details>

## 🖥️ Interfaz gráfica

<div align="center">
<img src="docs/screenshots/01-devices-es.png" width="49%" alt="Dispositivos" />
<img src="docs/screenshots/06-wipe-confirm.png" width="49%" alt="Confirmación" />
<img src="docs/screenshots/09-recover.png" width="49%" alt="Recuperación" />
<img src="docs/screenshots/10-format.png" width="49%" alt="Formato" />
</div>

Asistente de borrado de 4 pasos, mapa de calor en vivo, diseñador visual de particiones, verificación visual, explorador de recuperación, ES/EN y navegación completa por teclado. **0 violaciones de accesibilidad** (axe-core, WCAG A/AA) en 7 pantallas y en los diálogos.

<div align="center">
<img src="docs/screenshots/25-prepare-blank-disk.png" width="49%" alt="Preparar un disco vacío" />
<img src="docs/screenshots/26-prepare-mounted.png" width="49%" alt="Disco preparado y montado" />
<img src="docs/screenshots/27-nav-locked-while-running.png" width="49%" alt="Secciones bloqueadas mientras hay un proceso" />
<img src="docs/screenshots/28-quit-dialog-running.png" width="49%" alt="QUIT con un proceso en marcha" />
</div>

<div align="center">
<img src="docs/screenshots/17-verify-clean.png" width="49%" alt="Verificación: disco limpio" />
<img src="docs/screenshots/18-recover-explorer.png" width="49%" alt="Explorador de recuperación" />
<img src="docs/screenshots/14-real-mode-dialog.png" width="49%" alt="Activar modo real" />
<img src="docs/screenshots/15-unlock.png" width="49%" alt="Desbloquear disco" />
</div>

**Modo real y «Desbloquear».** La GUI arranca en simulación. El botón *Activar modo real* reinicia el helper con `VOIDFORGE_ALLOW_DESTRUCTIVE=1` y el sistema pide la contraseña de administrador (polkit) o UAC. Los discos en uso por montajes normales se pueden **desbloquear** (el helper elevado los desmonta al ejecutar); el **disco del sistema nunca** se desbloquea: solo admite escaneo, recuperación y verificación en solo lectura. La GUI **nunca** se ejecuta como root.

<div align="center">
<img src="docs/screenshots/12-windows-gui-real-helper.png" width="70%" alt="GUI real en Windows hablando con el helper elevado" />
<br/><sub>La GUI real en Windows 11 hablando con el helper elevado.</sub>
</div>

## 🧪 Calidad y pruebas

| Área | Resultado |
|---|---|
| Tests Rust (core · cli · helper) | **113 / 113** |
| Linux · borrado (incluye disco real de 20 GiB) | 32 / 32 |
| Linux · formato y particionado | 61 / 61 |
| Linux · recuperación | 40 / 40 |
| Linux · helper + IPC | 32 / 32 |
| Windows · borrado, formato y helper (VM real) | 9 + 14 + 10 |
| Empaquetado · `.deb` / instalador Windows | 13 / 11 |
| Fuzzing de analizadores (`cargo-fuzz`) | 7,2 M ejecuciones sin fallos |
| Accesibilidad (axe-core) | 0 violaciones |

La verificación del borrado es **independiente**: `cmp` contra `/dev/zero` en Linux y SHA-256 del disco completo en Windows. Detalle en [`TEST_REPORT.md`](TEST_REPORT.md).

> [!NOTE]
> **Lo que no se ha podido validar:** ATA Secure Erase, NVMe Sanitize/Format y TRIM requieren **hardware real**; están implementados y marcados como tal. En SSD/NVMe sobrescribir no garantiza borrar todas las celdas (nivelado de desgaste): usa `hw-caps` / `hw-erase` cuando el disco lo soporte.

## 🗺️ Hoja de ruta

- [x] Núcleo, CLI, helper, GUI e instaladores 1.0 (Linux + Windows)
- [ ] Validación destructiva en hardware real (ATA / NVMe / TRIM): v1.2 genera el informe por modelo (capacidades), pero **no** lo marca como validado
- [x] Instaladores firmados (autofirmado) y repositorios `.deb`/`.rpm` (v1.2)
- [ ] AppImage y MSI
- [ ] Canal seguro en Windows con *named pipe* + ACL (equivalente a `SO_PEERCRED`)
- [x] Salud del disco (SMART / NVMe log), tipo de disco y consejos (v1.2)
- [ ] Medio de arranque *VoidForge Live*
- [ ] macOS

Seguimiento detallado en la [web](https://d1se0.github.io/voidforge/#roadmap).

## 🛠️ Compilar desde el código

```bash
# Núcleo, CLI y helper
cargo build --release -p voidforge-cli -p voidforge-helper
cargo test --workspace

# GUI
(cd app && npm ci && npm run build)
(cd app/src-tauri && cargo build --release --features custom-protocol)

# Paquetes
packaging/linux/build-deb.sh                  # dist/voidforge_<ver>_amd64.deb
makensis packaging/windows/voidforge.nsi      # dist/VoidForge_<ver>_x64-setup.exe
```

Detalles en [`PACKAGING.md`](PACKAGING.md). Los lanzamientos los publica automáticamente el workflow [`release.yml`](.github/workflows/release.yml) al subir un tag `v*`; la web se despliega con [`pages.yml`](.github/workflows/pages.yml).

## ⚠️ Aviso

Esta herramienta **destruye datos de forma irreversible** cuando se activa el modo real. Úsala solo sobre discos que te pertenezcan o para los que tengas autorización expresa, y prueba siempre primero en modo simulación.

## 📄 Licencia

[MIT](LICENSE) © 2026 D1se0

<div align="center"><sub>Hecho con Rust 🦀 y bastante paranoia.</sub></div>
