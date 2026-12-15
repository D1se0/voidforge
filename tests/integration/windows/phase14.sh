#!/usr/bin/env bash
# Phase 14 DoD (Windows VM): "Prepare disk" on WIN_TEST_DISK only. A freshly formatted disk gets a drive letter only when
# asked (--mount) and stays without one otherwise (--no-mount); partition table / filesystem / label are cross-checked
# independently with the Storage cmdlets. The system disk is never touched (abort if WIN_TEST_DISK is the system disk).
set -uo pipefail
cd "$(dirname "$0")/../../.."
set -a; . ./.env; set +a; export SSHPASS=$WIN_VM_PASS
. ~/.cargo/env 2>/dev/null || true
cargo build --release --target x86_64-pc-windows-gnu -p voidforge-cli 2>&1 | tail -1
OPTS=(-o PreferredAuthentications=password -o PubkeyAuthentication=no -o StrictHostKeyChecking=accept-new)
R() { sshpass -e ssh "${OPTS[@]}" "$WIN_VM_USER@$WIN_VM_HOST" "$1"; }
SCP() { sshpass -e scp "${OPTS[@]}" "$@"; }
PASS=0; FAILN=0
ok(){ echo "  PASS: $*"; PASS=$((PASS+1)); }; bad(){ echo "  FAIL: $*"; FAILN=$((FAILN+1)); }
EXE='C:\voidforge\voidforge.exe'; N=${WIN_TEST_DISK:-1}; D="DISK-$N"
R 'powershell -NoProfile -Command "New-Item -ItemType Directory -Force C:\voidforge | Out-Null"' >/dev/null
SCP target/x86_64-pc-windows-gnu/release/voidforge.exe "$WIN_VM_USER@$WIN_VM_HOST:C:/voidforge/voidforge.exe"
LIST=$(R "$EXE list --json")
SYSID=$(echo "$LIST" | python3 -c "import sys,json;print([x['id'] for x in json.load(sys.stdin) if x['os_system_flag']][0])")
[ "$SYSID" != "$D" ] && ok "$D is not the system disk ($SYSID)" || { echo "ABORT: $D is the system disk"; exit 2; }
ENVS="set \"VOIDFORGE_ALLOW_DESTRUCTIVE=1\"&& set \"VOIDFORGE_TEST_DEVICES=$D\"&& set \"VOIDFORGE_AUDIT_LOG=C:\\voidforge\\audit.jsonl\"&&"
fmt() { R "$ENVS $EXE format --device $D --yes --release --json $*" | tr -d '\r' | tail -1; }
# what Windows itself says about the first data partition: "style letter fs label"
info() { R "powershell -NoProfile -Command \"\$d=Get-Disk -Number $N; \$p=Get-Partition -DiskNumber $N | Where-Object { \$_.Type -ne 'Reserved' -and \$_.Type -ne 'System' } | Select-Object -First 1; \$v=\$p | Get-Volume -ErrorAction SilentlyContinue; Write-Output ('INFO ' + \$d.PartitionStyle + '|' + [string]\$p.DriveLetter + '|' + \$v.FileSystem + '|' + \$v.FileSystemLabel + '|' + \$v.HealthStatus)\"" | tr -d '\r\000' | grep -a '^INFO ' | sed 's/^INFO //'; }
J(){ python3 -c "import json,sys; r=json.loads(sys.stdin.read())['report']; print($1)"; }

try() { # table fs label mount(1|0)
  local table=$1 fs=$2 label=$3 mount=$4 flag; [ "$mount" = 1 ] && flag=--mount || flag=--no-mount
  echo "--- $table + $fs \"$label\" $flag"
  O=$(fmt --table "$table" --part "$fs:rest:$label" $flag); echo "  $(echo "$O" | cut -c1-200)"
  check_ok=$(echo "$O" | J 'r["verified"]' 2>/dev/null)
  [ "$check_ok" = True ] && ok "$fs: format verified (layout, filesystem and label match the plan)" || bad "$fs: format not verified: $O"
  IFS='|' read -r STYLE LETTER FSN LBL HEALTH <<<"$(info)"; echo "  windows says: style=$STYLE letter='$LETTER' fs=$FSN label=$LBL health=$HEALTH"
  [ "$STYLE" = "$(echo $table | tr a-z A-Z)" ] && ok "partition style is $STYLE" || bad "partition style '$STYLE' != $table"
  [ "${FSN,,}" = "$fs" ] && ok "filesystem is $FSN" || bad "filesystem '$FSN' != $fs"
  [ "${LBL,,}" = "${label,,}" ] && ok "volume label is $LBL" || bad "label '$LBL' != $label"
  if [ "$mount" = 1 ]; then
    [ -n "$LETTER" ] && ok "$fs: it IS mounted as ${LETTER}: (drive letter assigned)" || bad "$fs: no drive letter although --mount"
    [ "$(echo "$O" | J 'r["mounted"][0]["mountpoint"]' 2>/dev/null)" = "${LETTER}:\\" ] && ok "$fs: the report names the same drive ${LETTER}:\\" || bad "$fs: report mountpoint differs ($(echo "$O" | J 'r["mounted"]' 2>/dev/null))"
    R "powershell -NoProfile -Command \"Set-Content -Path ${LETTER}:\\prueba.txt -Value hola; (Get-Content ${LETTER}:\\prueba.txt); Remove-Item ${LETTER}:\\prueba.txt\"" | tr -d '\r\000' | grep -aqx hola && ok "$fs: a file can be written, read and deleted on ${LETTER}:" || bad "$fs: cannot use the volume"
  else
    [ -z "$LETTER" ] && ok "$fs: NOT mounted: no drive letter, as asked" || bad "$fs: got letter '$LETTER' although --no-mount"
    [ "$(echo "$O" | J 'r["mounted"]' 2>/dev/null)" = "[]" ] && ok "$fs: report lists no mounted volume" || bad "$fs: report lists a mount"
  fi
  [ "$HEALTH" = Healthy ] && ok "$fs: volume health is Healthy" || bad "$fs: health '$HEALTH'"
}
try gpt ntfs MontaWin 1
try gpt ntfs SinLetra 0
try mbr fat32 USBDISK 1
try gpt exfat Compartido 0
try gpt exfat Compartido2 1
echo; echo "phase14 windows: $PASS passed, $FAILN failed"; [ "$FAILN" = 0 ]
