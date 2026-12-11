#!/usr/bin/env bash
# Phase 6 DoD (Windows VM): helper on loopback TCP + token. Dry-run then real wipe of WIN_TEST_DISK only.
set -uo pipefail
cd "$(dirname "$0")/../../.."
set -a; . ./.env; set +a; export SSHPASS=$WIN_VM_PASS
. ~/.cargo/env 2>/dev/null || true
cargo build --release --target x86_64-pc-windows-gnu -p voidforge-helper 2>&1 | tail -1
OPTS=(-o PreferredAuthentications=password -o PubkeyAuthentication=no -o StrictHostKeyChecking=accept-new)
R() { sshpass -e ssh "${OPTS[@]}" "$WIN_VM_USER@$WIN_VM_HOST" "$1"; }
SCP() { sshpass -e scp "${OPTS[@]}" "$@"; }
PASS=0; FAILN=0
ok(){ echo "  PASS: $*"; PASS=$((PASS+1)); }; bad(){ echo "  FAIL: $*"; FAILN=$((FAILN+1)); }
R 'powershell -NoProfile -Command "New-Item -ItemType Directory -Force C:\voidforge | Out-Null"' >/dev/null
SCP target/x86_64-pc-windows-gnu/release/voidforge-helper.exe "$WIN_VM_USER@$WIN_VM_HOST:C:/voidforge/voidforge-helper.exe"
SCP scripts/windows/helper-session.ps1 scripts/windows/verify-zero.ps1 "$WIN_VM_USER@$WIN_VM_HOST:C:/voidforge/"
SIZE=$(R "powershell -NoProfile -Command \"(Get-Disk -Number $WIN_TEST_DISK).Size\"" | tr -d '\r\n ')
[ "$WIN_TEST_DISK" != 0 ] || { echo "ABORT: WIN_TEST_DISK must not be 0"; exit 2; }
S() { R "powershell -NoProfile -ExecutionPolicy Bypass -File C:\\voidforge\\helper-session.ps1 -Mode $1 -Disk $WIN_TEST_DISK" | tr -d '\r'; }

echo "--- dry-run helper"
OUT=$(S dry); echo "$OUT" | cut -c1-220 | sed 's/^/    /'
echo "$OUT" | grep -q '"id":"DISK-0"\|"id": "DISK-0"' && ok "devices listed" || bad "list"
echo "$OUT" | sed -n '/== system-disk/,/== override/p' | grep -q forbidden && ok "system disk refused" || bad "system disk not refused"
echo "$OUT" | sed -n '/== override/,/== badtoken/p' | grep -q '"ok":false' && ok "override_system rejected by protocol" || bad "override accepted?"
echo "$OUT" | sed -n '/== badtoken/,/== execute/p' | grep -q auth_failed && ok "wrong token refused" || bad "bad token"
echo "$OUT" | grep -q '"mode":"dry-run"' && ok "dry-run mode reported" || bad "mode"
echo "$OUT" | grep -q 'audit chain OK' && ok "audit chain verifies" || bad "audit"

echo "--- real helper (whitelist DISK-$WIN_TEST_DISK)"
OUT=$(S real); echo "$OUT" | cut -c1-260 | sed 's/^/    /'
echo "$OUT" | sed -n '/== system-disk/,/== override/p' | grep -q forbidden && ok "system disk refused in real mode" || bad "system disk not refused (real)"
echo "$OUT" | grep -q 'JOB_STATUS completed' && ok "wipe via IPC completed" || bad "wipe job"
V=$(R "powershell -NoProfile -ExecutionPolicy Bypass -File C:\\voidforge\\verify-zero.ps1 -Disk $WIN_TEST_DISK -Size $SIZE" | tr -d '\r')
echo "    $V" | tail -2; echo "$V" | grep -qi "match\|identical\|ZERO.*true\|equal" && ok "independent SHA-256: disk is all zeros" || bad "disk not zero ($V)"
echo "$OUT" | grep -q 'audit chain OK' && ok "audit chain verifies" || bad "audit"
echo; echo "phase6 windows: $PASS passed, $FAILN failed"; [ "$FAILN" = 0 ]
