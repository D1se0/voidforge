#!/usr/bin/env bash
# Phase 3 DoD (Windows VM): wipe WIN_TEST_DISK only. Refuses to run if that disk is the system disk.
set -uo pipefail
cd "$(dirname "$0")/../../.."
set -a; . ./.env; set +a; export SSHPASS=$WIN_VM_PASS
. ~/.cargo/env 2>/dev/null || true
cargo build --release --target x86_64-pc-windows-gnu -p voidforge-cli 2>&1 | tail -1
OPTS=(-o PreferredAuthentications=password -o PubkeyAuthentication=no -o StrictHostKeyChecking=accept-new)
R() { sshpass -e ssh "${OPTS[@]}" "$WIN_VM_USER@$WIN_VM_HOST" "$1"; }
PASS=0; FAILN=0
ok(){ echo "  PASS: $*"; PASS=$((PASS+1)); }; bad(){ echo "  FAIL: $*"; FAILN=$((FAILN+1)); }
J() { python3 -c "import sys,json; d=json.load(sys.stdin); print($1)"; }
R 'powershell -NoProfile -Command "New-Item -ItemType Directory -Force C:\voidforge | Out-Null"' >/dev/null
sshpass -e scp "${OPTS[@]}" target/x86_64-pc-windows-gnu/release/voidforge.exe "$WIN_VM_USER@$WIN_VM_HOST:C:/voidforge/voidforge.exe"
sshpass -e scp "${OPTS[@]}" scripts/windows/verify-zero.ps1 "$WIN_VM_USER@$WIN_VM_HOST:C:/voidforge/verify-zero.ps1"
D="DISK-$WIN_TEST_DISK"; EXE='C:\voidforge\voidforge.exe'
LIST=$(R "$EXE list --json")
SYSID=$(echo "$LIST" | J '[x["id"] for x in d if x["os_system_flag"]][0]')
SIZE=$(echo "$LIST" | J "[x['size_bytes'] for x in d if x['id']=='$D'][0]")
[ "$SYSID" != "$D" ] && [ -n "$SIZE" ] && ok "$D is not the system disk ($SYSID); size=$SIZE" || { echo "ABORT: $D is the system disk or missing"; exit 2; }

echo "[1] system disk refused (dry-run, then with real flags but whitelist = test disk)"
O=$(R "$EXE wipe --device $SYSID --method zero --yes" 2>&1); echo "$O" | grep -qi protected && ok "dry-run on $SYSID rejected" || bad "system disk accepted: $O"
O=$(R "set \"VOIDFORGE_ALLOW_DESTRUCTIVE=1\"&& set \"VOIDFORGE_TEST_DEVICES=$D\"&& $EXE wipe --device $SYSID --method zero --yes --release" 2>&1); echo "$O" | grep -qiE "protected|whitelist" && ok "real mode on $SYSID rejected" || bad "REAL MODE ACCEPTED SYSTEM DISK: $O"

ENVS="set \"VOIDFORGE_ALLOW_DESTRUCTIVE=1\"&& set \"VOIDFORGE_TEST_DEVICES=$D\"&& set \"VOIDFORGE_AUDIT_LOG=C:\\voidforge\\audit.jsonl\"&&"
echo "[2] random fill (unmounts via Clear-Disk), then independent non-zero check"
OUT=$(R "$ENVS $EXE wipe --device $D --method random --verify last --yes --release --json --checkpoint C:\\voidforge\\cp.json" | tail -1)
echo "    $(echo "$OUT" | J '"status=%s MB/s=%d direct=%s"%(d["report"]["status"],d["report"]["avg_mb_per_s"],d["report"]["direct_io"])')"
V=$(R "powershell -NoProfile -ExecutionPolicy Bypass -File C:\\voidforge\\verify-zero.ps1 -Disk $WIN_TEST_DISK -Size $SIZE")
[ "$(echo "$V" | J 'd["all_zero"]')" = False ] && ok "disk has random data (not zero)" || bad "disk unexpectedly zero after random"

echo "[3] zero fill + verify, then independent SHA-256 of the raw disk"
OUT=$(R "$ENVS $EXE wipe --device $D --method zero --verify last --yes --json --checkpoint C:\\voidforge\\cp.json --cert C:\\voidforge\\cert.json --cert-pdf" | tail -1)
echo "    $(echo "$OUT" | J '"status=%s MB/s=%d direct=%s"%(d["report"]["status"],d["report"]["avg_mb_per_s"],d["report"]["direct_io"])')"
[ "$(echo "$OUT" | J 'd["report"]["status"]')" = Completed ] && ok "tool reports Completed" || bad "tool status: $OUT"
V=$(R "powershell -NoProfile -ExecutionPolicy Bypass -File C:\\voidforge\\verify-zero.ps1 -Disk $WIN_TEST_DISK -Size $SIZE")
[ "$(echo "$V" | J 'd["all_zero"]')" = True ] && ok "independent SHA-256(disk) == SHA-256(zeros): 100% of sectors are 0x00" || bad "disk not zero: $V"
[ "$(echo "$OUT" | J 'd["report"]["verification"]["final_sha256"]')" = "$(echo "$V" | J 'd["disk_sha256"]')" ] && ok "tool's final hash == independent hash" || bad "hash mismatch"
R "$EXE cert-verify C:\\voidforge\\cert.json" | grep -q '"valid":true' && ok "certificate verifies" || bad "certificate invalid"

echo "[4] DoD 3 passes, every pass verified (on the same disk; takes a while)"
OUT=$(R "$ENVS $EXE wipe --device $D --method dod --verify every --yes --json --checkpoint C:\\voidforge\\cp.json" | tail -1)
[ "$(echo "$OUT" | J 'str(d["report"]["status"])+str(d["report"]["verification"]["checked_bytes"]==3*d["report"]["size_bytes"])')" = CompletedTrue ] && ok "DoD completed, 3 x size verified" || bad "DoD: $OUT"
echo; echo "RESULT: $PASS passed, $FAILN failed"; [ $FAILN -eq 0 ]
