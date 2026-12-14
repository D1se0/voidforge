# Firma de instaladores y repositorios

VoidForge firma sus artefactos con **claves propias del proyecto** (autofirmadas): no hay una autoridad certificadora
detrás, así que el sistema operativo no las reconoce por defecto. Lo que aportan es **integridad y autoría verificables**:
si alguien altera un paquete, la firma deja de coincidir.

| Artefacto | Firma | Qué verificar |
|---|---|---|
| `VoidForge_<v>_x64-setup.exe`, `voidforge-gui.exe`, `voidforge-helper.exe`, `voidforge.exe` | Authenticode SHA-256 + marca de tiempo RFC 3161 | `Get-AuthenticodeSignature` / propiedades del archivo |
| `voidforge_<v>_amd64.deb` | GPG (`.deb.asc`) y repositorio APT firmado | `gpg --verify` / `apt update` |
| `voidforge-<v>-1.x86_64.rpm` | Firma GPG incrustada y repositorio dnf/yum firmado | `rpm -K` / `dnf` |
| `SHA256SUMS` | GPG (`SHA256SUMS.asc`) | `gpg --verify SHA256SUMS.asc SHA256SUMS` |

Huellas (también en `packaging/signing/FINGERPRINTS.txt`): compruébalas siempre por un segundo canal.

## Windows y SmartScreen

Un certificado autofirmado **no elimina la advertencia de SmartScreen**: esa reputación solo la dan certificados emitidos por
una CA (OV/EV) y el tiempo. Para que *tu* equipo confíe en VoidForge:

```powershell
Import-Certificate -FilePath voidforge-codesign.cer -CertStoreLocation Cert:\LocalMachine\Root
Import-Certificate -FilePath voidforge-codesign.cer -CertStoreLocation Cert:\LocalMachine\TrustedPublisher
Get-AuthenticodeSignature .\VoidForge_*_x64-setup.exe     # Status: Valid
```

Comprueba antes que la huella SHA-1 mostrada es la de `FINGERPRINTS.txt`. Importar un certificado raíz es una decisión de
confianza: hazlo solo en equipos que controlas.

## Debian / Ubuntu (APT)

```bash
curl -fsSL https://d1se0.github.io/voidforge/voidforge-archive-keyring.gpg | sudo tee /usr/share/keyrings/voidforge-archive-keyring.gpg >/dev/null
echo "deb [signed-by=/usr/share/keyrings/voidforge-archive-keyring.gpg] https://d1se0.github.io/voidforge/apt stable main" | sudo tee /etc/apt/sources.list.d/voidforge.list
sudo apt update && sudo apt install voidforge
```

## Fedora / RHEL (dnf)

```bash
sudo curl -fsSL -o /etc/yum.repos.d/voidforge.repo https://d1se0.github.io/voidforge/voidforge.repo
sudo dnf install voidforge
```

## Cómo se firma (para mantenedores)

* `scripts/release/gen-keys.sh` crea la clave GPG (RSA 4096) y el certificado de firma de código (RSA 3072). Lo privado queda en
  `.deploy/signing/` (ignorado por git); lo público en `packaging/signing/`.
* El workflow **Release** firma si existen los secretos `SIGN_PFX_BASE64`, `SIGN_PFX_PASSWORD` y `GPG_PRIVATE_KEY`
  (instrucciones en `.deploy/signing/GITHUB-SECRETS.txt`). Sin ellos publica **sin firmar** y lo avisa.
* `scripts/release/build-repos.sh` firma .deb/.rpm, genera los repositorios y `SHA256SUMS(.asc)`;
  `scripts/release/verify-repo.py` comprueba que lo ensamblado coincide con los hashes firmados.
* El job de Pages descarga los paquetes de la última release y los sirve junto a los metadatos firmados.
* Rotar claves: genera unas nuevas y publica las huellas nuevas; los usuarios deben volver a importar la clave pública.
