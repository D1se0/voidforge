#!/usr/bin/env bash
# Phase 12 DoD (Windows): Authenticode signatures (self-signed) on executables and an NSIS installer are valid for Windows
# once the project certificate is trusted, invalid before, and tampering is detected. The certificate is removed afterwards.
set -uo pipefail
cd "$(dirname "$0")/../../.."
set -a; . ./.env; set +a; export SSHPASS=$WIN_VM_PASS
. scripts/release/env-local.sh 2>/dev/null || true
OPTS=(-o PreferredAuthentications=password -o PubkeyAuthentication=no -o StrictHostKeyChecking=accept-new)
R() { sshpass -e ssh "${OPTS[@]}" "$WIN_VM_USER@$WIN_VM_HOST" "$1"; }
SCP() { sshpass -e scp "${OPTS[@]}" "$@"; }
PASS=0; FAILN=0
ok(){ echo "  PASS: $*"; PASS=$((PASS+1)); }; bad(){ echo "  FAIL: $*"; FAILN=$((FAILN+1)); }
T=$(mktemp -d -p "$HOME/.voidforge-work"); sudo chmod 777 "$T"; trap 'sudo rm -rf "$T"' EXIT
EXE=target/x86_64-pc-windows-gnu/release/voidforge-helper.exe
[ -f $EXE ] || cargo build --release --target x86_64-pc-windows-gnu -p voidforge-helper 2>&1 | tail -1
cp $EXE $T/helper.exe; cp $EXE $T/unsigned.exe
cat > $T/mini.nsi <<N
Unicode true
OutFile "$T\\mini-setup.exe"
InstallDir "\$TEMP\\vf-mini"
Section
  SetOutPath "\$INSTDIR"
  File "$T/helper.exe"
SectionEnd
N
makensis -V1 $T/mini.nsi >/dev/null 2>&1 && ok "NSIS installer built" || bad "makensis"
scripts/release/sign-windows.sh $T/helper.exe | tail -1
cp $T/helper.exe $T/tampered.exe; printf 'X' | dd of=$T/tampered.exe bs=1 seek=4096 conv=notrunc status=none
scripts/release/sign-windows.sh $T/mini-setup.exe | tail -1
V=$(osslsigncode verify -CAfile packaging/signing/voidforge-codesign.pem $T/helper.exe 2>&1); echo "$V" | grep -E "Signature verification|Current cert|Timestamp" | sed 's/^/    /'
echo "$V" | grep -q "Signature verification: ok" && ok "osslsigncode: exe signature verifies against the project certificate" || bad "exe verify"
osslsigncode verify -CAfile packaging/signing/voidforge-codesign.pem $T/mini-setup.exe 2>&1 | grep -q "Signature verification: ok" && ok "osslsigncode: NSIS installer signature verifies" || bad "installer verify"
osslsigncode verify -CAfile packaging/signing/voidforge-codesign.pem $T/tampered.exe 2>&1 | grep -q "Signature verification: ok" && bad "tampered exe still verifies" || ok "tampered exe is rejected by osslsigncode"
R 'powershell -NoProfile -Command "New-Item -ItemType Directory -Force C:\voidforge\sig | Out-Null"' >/dev/null
SCP $T/helper.exe $T/tampered.exe $T/unsigned.exe $T/mini-setup.exe packaging/signing/voidforge-codesign.cer scripts/windows/verify-signature.ps1 "$WIN_VM_USER@$WIN_VM_HOST:C:/voidforge/sig/"
OUT=$(R 'powershell -NoProfile -ExecutionPolicy Bypass -File C:\voidforge\sig\verify-signature.ps1 -Cer C:\voidforge\sig\voidforge-codesign.cer -FileList C:\voidforge\sig\helper.exe,C:\voidforge\sig\mini-setup.exe,C:\voidforge\sig\tampered.exe,C:\voidforge\sig\unsigned.exe' | tr -d '\r')
echo "$OUT" | sed 's/^/    /'
want=$(sed -n 4p packaging/signing/FINGERPRINTS.txt)
echo "$OUT" | grep -q "THUMBPRINT $want" && ok "certificate thumbprint equals the published SHA-1 ($want)" || bad "thumbprint differs"
echo "$OUT" | grep -q "SIG-BEFORE-TRUST helper.exe UnknownError\|SIG-BEFORE-TRUST helper.exe NotTrusted" && ok "before trusting the certificate Windows does NOT consider the file trusted (self-signed)" || bad "unexpected pre-trust status"
echo "$OUT" | grep -q "SIG-AFTER-TRUST helper.exe Valid" && ok "exe is Valid once the project certificate is trusted" || bad "exe not valid"
echo "$OUT" | grep -q "SIG-AFTER-TRUST mini-setup.exe Valid" && ok "NSIS installer is Valid once the certificate is trusted" || bad "installer not valid"
echo "$OUT" | grep -q "SIG-AFTER-TRUST tampered.exe HashMismatch" && ok "a modified signed exe is reported as HashMismatch" || bad "tamper not detected"
echo "$OUT" | grep -q "SIG-AFTER-TRUST unsigned.exe NotSigned" && ok "an unsigned exe is reported NotSigned" || bad "unsigned status"
echo "$OUT" | grep -q "timestamp=True" && ok "signature carries an RFC 3161 timestamp" || echo "  note: no timestamp (offline signing server?)"
echo "$OUT" | grep -q "CLEANED True" && ok "the test certificate was removed from the VM stores" || bad "certificate left behind"
R 'powershell -NoProfile -Command "Remove-Item -Recurse -Force C:\voidforge\sig"' >/dev/null
echo "phase12 windows: $PASS passed, $FAILN failed"; [ "$FAILN" = 0 ]
