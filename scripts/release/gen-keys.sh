#!/usr/bin/env bash
# Creates the project's own signing identities (idempotent: refuses to overwrite).
#   * GPG key (RSA 4096)      -> signs .deb/.rpm, apt/yum repository metadata and SHA256SUMS
#   * self-signed Authenticode certificate (RSA 3072, code-signing EKU) -> signs the Windows executables and installer
# Private material goes to .deploy/signing (git-ignored, 0700); public material to packaging/signing (committed).
set -euo pipefail
cd "$(dirname "$0")/../.."
P=.deploy/signing; PUB=packaging/signing
[ -e "$P/gpg-private.asc" ] && { echo "keys already exist in $P (delete them deliberately to rotate)"; exit 0; }
mkdir -p "$P/gnupg" "$PUB"; chmod 700 "$P" "$P/gnupg" 2>/dev/null || true
export GNUPGHOME=$PWD/$P/gnupg
UID_="VoidForge Releases <164921056+D1se0@users.noreply.github.com>"
gpg --batch --pinentry-mode loopback --passphrase '' --quick-gen-key "$UID_" rsa4096 sign 10y
FPR=$(gpg --list-keys --with-colons | awk -F: '/^fpr/{print $10; exit}')
gpg --export "$FPR" > "$PUB/voidforge-archive-keyring.gpg"
gpg --armor --export "$FPR" > "$PUB/voidforge.asc"
gpg --armor --export-secret-keys "$FPR" > "$P/gpg-private.asc"
# --- Authenticode (self-signed)
PASS=$(head -c 24 /dev/urandom | base64 | tr -d '/+=\n')
openssl req -x509 -newkey rsa:3072 -sha256 -days 3650 -nodes -keyout "$P/codesign-key.pem" -out "$P/codesign-cert.pem" \
  -subj "/CN=VoidForge (self-signed)/O=VoidForge" \
  -addext "basicConstraints=critical,CA:false" -addext "keyUsage=critical,digitalSignature" -addext "extendedKeyUsage=critical,codeSigning" 2>/dev/null
openssl pkcs12 -export -inkey "$P/codesign-key.pem" -in "$P/codesign-cert.pem" -out "$P/voidforge-codesign.pfx" -passout "pass:$PASS" -name "VoidForge"
echo -n "$PASS" > "$P/pfx.pass"; base64 -w0 "$P/voidforge-codesign.pfx" > "$P/pfx.b64"
openssl x509 -in "$P/codesign-cert.pem" -outform der -out "$PUB/voidforge-codesign.cer"
cp "$P/codesign-cert.pem" "$PUB/voidforge-codesign.pem"
chmod 600 "$P"/* 2>/dev/null || true
{
  echo "GPG key fingerprint (apt/rpm/checksums):"; gpg --fingerprint "$FPR" | sed -n 2p | tr -d ' '
  echo "Authenticode certificate SHA-1 thumbprint:"; openssl x509 -in "$PUB/voidforge-codesign.pem" -noout -fingerprint -sha1 | cut -d= -f2 | tr -d :
  echo "Authenticode certificate SHA-256:"; openssl x509 -in "$PUB/voidforge-codesign.pem" -noout -fingerprint -sha256 | cut -d= -f2 | tr -d :
} > "$PUB/FINGERPRINTS.txt"
cat > "$P/GITHUB-SECRETS.txt" <<T
Add these three repository secrets (Settings -> Secrets and variables -> Actions) so the Release workflow signs automatically:
  SIGN_PFX_BASE64   = contents of $P/pfx.b64
  SIGN_PFX_PASSWORD = contents of $P/pfx.pass
  GPG_PRIVATE_KEY   = contents of $P/gpg-private.asc
Never commit these files. Losing them only means generating new keys; users must then trust the new public keys.
T
cat "$PUB/FINGERPRINTS.txt"
