#!/usr/bin/env bash
# Phase 8: focused re-check of "recovery destination on the source disk is refused" on WIN_TEST_DISK (NTFS 256 MiB).
set -uo pipefail
cd "$(dirname "$0")/../../.."
set -a; . ./.env; set +a; export SSHPASS=$WIN_VM_PASS
OPTS=(-o PreferredAuthentications=password -o PubkeyAuthentication=no -o StrictHostKeyChecking=accept-new)
R() { sshpass -e ssh "${OPTS[@]}" "$WIN_VM_USER@$WIN_VM_HOST" "$1"; }
EXE='C:\voidforge\voidforge.exe'; D="DISK-$WIN_TEST_DISK"; DEV="\\\\.\\PHYSICALDRIVE$WIN_TEST_DISK"
[ "$WIN_TEST_DISK" != 0 ] || exit 2
ENVS="set \"VOIDFORGE_ALLOW_DESTRUCTIVE=1\"&& set \"VOIDFORGE_TEST_DEVICES=$D\"&& set \"VOIDFORGE_AUDIT_LOG=C:\\voidforge\\audit8.jsonl\"&&"
R "$ENVS $EXE format --device $D --yes --release --json --table gpt --part ntfs:256:Data" | tail -1 | grep -q '"verified":true' || { echo "FAIL format"; exit 1; }
for i in $(seq 1 30); do L=$(R "powershell -NoProfile -Command \"(Get-Partition -DiskNumber $WIN_TEST_DISK | Where-Object DriveLetter | Select-Object -First 1).DriveLetter\"" | tr -d '\r\n\000 '); [ -n "$L" ] && break; sleep 2; done
echo "volume letter: ${L:-none}"; [ -n "$L" ] || { echo "FAIL no letter"; exit 1; }
R "$EXE recover scan --source $DEV --session C:\\voidforge\\s8.json --size 300000000 --quick" >/dev/null 2>&1
OUT=$(R "$EXE recover extract --source $DEV --session C:\\voidforge\\s8.json --size 300000000 --dest ${L}:\\out" 2>&1)
echo "$OUT" | tail -2
if echo "$OUT" | grep -qi refused; then R "if exist ${L}:\\out (echo CREATED)" | grep -q CREATED && { echo "FAIL: refused but dir created"; exit 1; }; echo "PASS: destination on the source disk refused, nothing created"; else echo "FAIL: not refused"; exit 1; fi
