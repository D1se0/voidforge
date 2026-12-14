#!/usr/bin/env bash
# Authenticode-signs PE files (exe/dll/installer) with the project's self-signed code-signing certificate.
# env: SIGN_PFX (path to .pfx), SIGN_PFX_PASSWORD. Usage: sign-windows.sh file...
set -euo pipefail
: "${SIGN_PFX:?}" "${SIGN_PFX_PASSWORD:?}"
for f in "$@"; do
  tmp="$f.signed"
  args=(sign -pkcs12 "$SIGN_PFX" -pass "$SIGN_PFX_PASSWORD" -h sha256 -n "VoidForge" -i "https://d1se0.github.io/voidforge/" -in "$f" -out "$tmp")
  # RFC 3161 timestamp keeps the signature verifiable after the certificate expires; fall back to none when offline
  if ! osslsigncode "${args[@]}" -ts http://timestamp.digicert.com >/dev/null 2>&1; then
    echo "warn: timestamp server unreachable, signing $f without timestamp" >&2
    osslsigncode "${args[@]}" >/dev/null
  fi
  mv "$tmp" "$f"; echo "signed $f"
done
