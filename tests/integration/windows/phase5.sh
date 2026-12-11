#!/usr/bin/env bash
# Phase 5 DoD (Windows VM): NTFS on WIN_TEST_DISK only. Corpus -> delete (and quick format) -> recover from
# \\.\PHYSICALDRIVE<n> (read-only, aligned raw reads) -> compare SHA-256 with the manifest on the Linux side.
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
WORK=${WORKDIR:-$HOME/.voidforge-work}; CORPUS="$WORK/corpus"; mkdir -p "$WORK"
[ -f "$CORPUS/manifest.json" ] || python3 scripts/linux/corpus.py gen "$CORPUS" --seed 42 >/dev/null
AREA=1200000000   # 1 MiB + 1 GiB partition + margin: only this area is read and hashed
EXE='C:\voidforge\voidforge.exe'; D="DISK-$WIN_TEST_DISK"; DEV="\\\\.\\PHYSICALDRIVE$WIN_TEST_DISK"
R 'powershell -NoProfile -Command "New-Item -ItemType Directory -Force C:\voidforge | Out-Null"' >/dev/null
SCP target/x86_64-pc-windows-gnu/release/voidforge.exe "$WIN_VM_USER@$WIN_VM_HOST:C:/voidforge/voidforge.exe"
( cd "$WORK" && tar cf corpus.tar corpus ) && SCP "$WORK/corpus.tar" "$WIN_VM_USER@$WIN_VM_HOST:C:/voidforge/corpus.tar"
R 'powershell -NoProfile -Command "Remove-Item C:\voidforge\corpus -Recurse -Force -ErrorAction SilentlyContinue; tar -xf C:\voidforge\corpus.tar -C C:\voidforge; (Get-ChildItem C:\voidforge\corpus -Recurse -File).Count"' | tail -1 | grep -q 21 && ok "corpus copied to the VM (21 files)" || bad "corpus copy"

LIST=$(R "$EXE list --json")
SYSID=$(echo "$LIST" | python3 -c "import sys,json;print([x['id'] for x in json.load(sys.stdin) if x['os_system_flag']][0])")
[ "$SYSID" != "$D" ] && ok "$D is not the system disk ($SYSID)" || { echo "ABORT: $D is the system disk"; exit 2; }
ENVS="set \"VOIDFORGE_ALLOW_DESTRUCTIVE=1\"&& set \"VOIDFORGE_TEST_DEVICES=$D\"&& set \"VOIDFORGE_AUDIT_LOG=C:\\voidforge\\audit.jsonl\"&&"
fmt_ntfs() { R "$ENVS $EXE format --device $D --yes --release --json --table gpt --part ntfs:1024:Data" | tail -1 | grep -q '"verified":true' ; }
letter() { R "powershell -NoProfile -Command \"\$p=Get-Partition -DiskNumber $WIN_TEST_DISK | Where-Object Type -eq Basic | Select-Object -First 1; if(-not \$p.DriveLetter){Add-PartitionAccessPath -DiskNumber $WIN_TEST_DISK -PartitionNumber \$p.PartitionNumber -AssignDriveLetter}; (Get-Partition -DiskNumber $WIN_TEST_DISK -PartitionNumber \$p.PartitionNumber).DriveLetter\"" | tr -d '\r\n '; }
evalrun() { python3 scripts/linux/corpus.py eval "$CORPUS/manifest.json" "$2" > "$WORK/eval.json"; RECALL=$(python3 -c "import json;print(json.load(open('$WORK/eval.json'))['recall'])"); PREC=$(python3 -c "import json;print(json.load(open('$WORK/eval.json'))['precision'])")
  echo "== $1: recall=$RECALL precision=$PREC" | tee -a "$WORK/phase5-win-results.txt"
  python3 -c "
import json; d=json.load(open('$WORK/eval.json'))
for t,v in d['by_type'].items(): print(f\"   {t:7} {v['exact']}/{v['expected']}\")"; }

scenario() { local mode=$1 min=$2
  echo "--- NTFS on $D: $mode"
  fmt_ntfs && ok "formatted $D as NTFS (verified)" || { bad "format $D"; return; }
  L=$(letter | tr -d '\000'); [ -n "$L" ] && ok "volume mounted as ${L}:" || { bad "no drive letter"; return; }
  R "robocopy C:\\voidforge\\corpus ${L}:\\ /E /NFL /NDL /NJH /NJS /NP /XF manifest.json" >/dev/null
  R "powershell -NoProfile -Command \"(Get-ChildItem ${L}:\\ -Recurse -File).Count; Write-VolumeCache ${L}\"" | head -1 | grep -q "^20" && ok "corpus written (20 files)" || { bad "corpus not on volume"; return; }
  if [ "$mode" = delete ]; then R "powershell -NoProfile -Command \"Remove-Item ${L}:\\* -Recurse -Force; Write-VolumeCache ${L}\"" >/dev/null
  else R "powershell -NoProfile -Command \"Format-Volume -DriveLetter ${L} -FileSystem NTFS -Force | Out-Null\"" >/dev/null; fi
  R "powershell -NoProfile -Command \"Get-Disk -Number $WIN_TEST_DISK | Set-Disk -IsOffline ([bool]1)\"" >/dev/null 2>&1   # nobody may touch it while we read
  local out; out="C:\\voidforge\\out-$mode"
  R "rmdir /s /q $out 2>nul & del /q C:\\voidforge\\s-$mode.json 2>nul" >/dev/null
  R "$EXE recover scan --source $DEV --session C:\\voidforge\\s-$mode.json --fresh --json --size $AREA" | tail -1 | python3 -c "import sys,json;d=json.loads(sys.stdin.read());print('  scan: files=%d deleted=%d carved=%d warnings=%s'%(d['files'],d['deleted'],d['carved'],d['warnings']))" || { bad "$mode scan"; return; }
  local ex; ex=$(R "$EXE recover extract --source $DEV --session C:\\voidforge\\s-$mode.json --dest $out --keep-paths --verify-source --size $AREA")
  echo "$ex" | tail -1 | grep -q '"source_unchanged":true' && ok "$mode: disk SHA-256 identical before/after recovery" || bad "$mode: source changed or check failed: $ex"
  rm -rf "$WORK/win-$mode"; SCP -r "$WIN_VM_USER@$WIN_VM_HOST:C:/voidforge/out-$mode" "$WORK/win-$mode" >/dev/null 2>&1
  evalrun "windows ntfs $mode" "$WORK/win-$mode"
  python3 -c "import sys;sys.exit(0 if $RECALL >= $min else 1)" && ok "$mode recall $RECALL >= $min" || bad "$mode recall $RECALL < $min"
}
: > "$WORK/phase5-win-results.txt"
scenario delete 0.90
scenario qformat 0.0   # Windows may TRIM on quick format: result is reported, not asserted
echo "--- destination on the source disk is refused"
R "powershell -NoProfile -Command \"Get-Disk -Number $WIN_TEST_DISK | Set-Disk -IsOffline ([bool]0)\"" >/dev/null 2>&1
for i in $(seq 1 30); do L=$(R "powershell -NoProfile -Command \"(Get-Partition -DiskNumber $WIN_TEST_DISK | Where-Object DriveLetter | Select-Object -First 1).DriveLetter\"" | tr -d '\r\n\000 '); [ -n "$L" ] && break; sleep 2; done   # wait for the volume (and its letter) to come back
R "$EXE recover extract --source $DEV --session C:\\voidforge\\s-delete.json --size $AREA --dest ${L}:\\out" 2>&1 | grep -qi "refused" && ok "destination on the source disk refused" || bad "extract to source volume was not refused"
R "if exist ${L}:\\out (echo CREATED) else (echo NOT-CREATED)" | grep -q NOT-CREATED && ok "refusal left nothing on the source volume" || bad "refused extract created a folder on the source"
echo; echo "windows phase5: $PASS passed, $FAILN failed"
[ "$FAILN" = 0 ]
