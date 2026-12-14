#!/usr/bin/env bash
# Phase 11 DoD (Windows VM): output-folder confinement with Windows paths (the "outside the allowed output folders" bug),
# disk profile, health, hardware report. Read-only: nothing is written to any disk.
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
SCP scripts/windows/helper-phase11.ps1 "$WIN_VM_USER@$WIN_VM_HOST:C:/voidforge/"
OUT=$(R "powershell -NoProfile -ExecutionPolicy Bypass -File C:\\voidforge\\helper-phase11.ps1 -Disk ${WIN_TEST_DISK:-1}" | tr -d '\r')
sec(){ echo "$OUT" | awk -v n="== $1" '$0==n{f=1;next} /^== /{f=0} f'; }
echo "$OUT" | cut -c1-200 | sed 's/^/    /' | head -40
echo "$OUT" | grep -q NOSTART && { bad "helper did not start"; exit 1; }
sec list | grep -qE 'tags=.+' && ok "list_devices carries the disk profile (tags: $(sec list | head -2 | tr '\n' ' '))" || bad "no profile in list"
sec list | grep -qE 'kind=(hdd|ssd|nvme|virtual|usb_flash|unknown)' && ok "disk type detected on Windows" || bad "no kind"
sec health | grep -q 'HEALTH available=' && ok "health op answered for the test disk ($(sec health))" || bad "health"
sec health-system | grep -q 'HEALTH available=' && ok "health (read-only) allowed on the system disk ($(sec health-system))" || bad "health system"
sec report-gui-path | grep -q '^SAVED' && ok "hw_report accepted the GUI-style path <root>\\reports (no 'outside the allowed output folders')" || bad "report path rejected: $(sec report-gui-path)"
sec report-lowercase | grep -q '^SAVED' && ok "paths are matched case-insensitively on NTFS" || bad "lower-case path rejected: $(sec report-lowercase)"
sec report-outside | grep -q forbidden && ok "a path outside the output folder is still refused" || bad "outside path accepted"
sec report-dotdot | grep -qE 'forbidden|invalid_parameter' && ok "'..' escapes are refused" || bad "dotdot accepted"
sec evil-exists | grep -q False && ok "nothing was created outside the output folder" || bad "evil dir exists"
sec session-nested | grep -q "outside the allowed" && bad "nested session path rejected as outside: $(sec session-nested)" || ok "nested non-existent session path below the root resolves ($(sec session-nested | cut -c1-80))"
sec files | grep -q '\.json' && sec files | grep -q '\.md' && ok "report JSON + Markdown written" || bad "report files missing"
echo "phase11 windows: $PASS passed, $FAILN failed"; [ "$FAILN" = 0 ]
