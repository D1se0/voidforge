#!/usr/bin/env bash
# Phase 4 DoD (Windows VM): partition + format WIN_TEST_DISK only; verified with Get-Partition/Get-Volume/chkdsk.
set -uo pipefail
cd "$(dirname "$0")/../../.."
set -a; . ./.env; set +a; export SSHPASS=$WIN_VM_PASS
. ~/.cargo/env 2>/dev/null || true
cargo build --release --target x86_64-pc-windows-gnu -p voidforge-cli 2>&1 | tail -1
OPTS=(-o PreferredAuthentications=password -o PubkeyAuthentication=no -o StrictHostKeyChecking=accept-new)
R() { sshpass -e ssh "${OPTS[@]}" "$WIN_VM_USER@$WIN_VM_HOST" "$1"; }
PASS=0; FAILN=0
ok(){ echo "  PASS: $*"; PASS=$((PASS+1)); }; bad(){ echo "  FAIL: $*"; FAILN=$((FAILN+1)); }
R 'powershell -NoProfile -Command "New-Item -ItemType Directory -Force C:\voidforge | Out-Null"' >/dev/null
sshpass -e scp "${OPTS[@]}" target/x86_64-pc-windows-gnu/release/voidforge.exe "$WIN_VM_USER@$WIN_VM_HOST:C:/voidforge/voidforge.exe"
sshpass -e scp "${OPTS[@]}" scripts/windows/verify-layout.ps1 "$WIN_VM_USER@$WIN_VM_HOST:C:/voidforge/verify-layout.ps1"
D="DISK-$WIN_TEST_DISK"; EXE='C:\voidforge\voidforge.exe'
LIST=$(R "$EXE list --json")
SYSID=$(echo "$LIST" | python3 -c "import sys,json;print([x['id'] for x in json.load(sys.stdin) if x['os_system_flag']][0])")
[ "$SYSID" != "$D" ] && ok "$D is not the system disk ($SYSID)" || { echo "ABORT: $D is the system disk"; exit 2; }
ENVS="set \"VOIDFORGE_ALLOW_DESTRUCTIVE=1\"&& set \"VOIDFORGE_TEST_DEVICES=$D\"&& set \"VOIDFORGE_AUDIT_LOG=C:\\voidforge\\audit.jsonl\"&&"
FMT() { R "$ENVS $EXE format --device $D --yes --release --json $*" | tail -1; }
LAY() { R "powershell -NoProfile -ExecutionPolicy Bypass -File C:\\voidforge\\verify-layout.ps1 -Disk $WIN_TEST_DISK"; }
# expect: style  then list of  fs:label[:blocksize[:active]]
CHECK() { # name json style specs...
  local name=$1 json=$2 style=$3; shift 3
  python3 - "$name" "$json" "$style" "$@" <<'PY'
import sys,json
name,js,style,*specs=sys.argv[1:]
d=json.loads(js); errs=[]
if d["IsSystem"]: errs.append("disk is system!")
if d["Style"]!=style: errs.append(f'style {d["Style"]}!={style}')
parts=[p for p in d["Parts"] if p["Type"] not in("Reserved","System") ]
if len(parts)!=len(specs): errs.append(f"{len(parts)} data partitions, expected {len(specs)}")
else:
  for p,s in zip(parts,specs):
    fs,label,*extra=s.split(":")
    if p["FileSystem"].lower()!=fs.lower(): errs.append(f'fs {p["FileSystem"]}!={fs}')
    if p["Label"].lower()!=label.lower(): errs.append(f'label {p["Label"]}!={label}')
    if p["Offset"]%1048576: errs.append(f'offset {p["Offset"]} not 1MiB aligned')
    if extra and extra[0] and p["BlockSize"]!=int(extra[0]): errs.append(f'block size {p["BlockSize"]}!={extra[0]}')
    if len(extra)>1 and extra[1]=="active" and not p["IsActive"]: errs.append("not active")
    if p["ChkdskExit"] not in (0,None): errs.append(f'chkdsk exit {p["ChkdskExit"]}')
print(("FAIL " + "; ".join(errs)) if errs else "OK")
PY
}
run_case() { local name=$1 style=$2; shift 2; local plan=$1; shift
  local out; out=$(FMT $plan); local st; st=$(echo "$out" | python3 -c "import sys,json;d=json.loads(sys.stdin.read());print(d.get('report',{}).get('verified',d))" 2>/dev/null)
  [ "$st" = True ] || { bad "$name: tool did not verify: $out"; return; }
  local r; r=$(CHECK "$name" "$(LAY)" "$style" "$@"); [ "$r" = OK ] && ok "$name" || bad "$name: $r"; }

echo "[1] single NTFS volume, GPT"
run_case "gpt ntfs rest" GPT "--table gpt --part ntfs:rest:Data" "NTFS:Data"
echo "[2] three partitions, cluster size, mixed filesystems"
run_case "gpt ntfs+exfat+fat32" GPT "--table gpt --part ntfs:2000:Docs:cluster=8 --part exfat:3000:Media --part fat32:rest:Boot" "NTFS:Docs:8192" "exFAT:Media" "FAT32:Boot"
echo "[3] MBR with active FAT32"
run_case "mbr fat32(active)+ntfs" MBR "--table mbr --part fat32:1000:BOOT:boot --part ntfs:rest:DATA" "FAT32:BOOT::active" "NTFS:DATA"
echo "[4] templates"
run_case "template usb-universal" GPT "--template usb-universal" "exFAT:USB"
run_case "template windows-disk" GPT "--template windows-disk" "NTFS:Windows"
run_case "template bootable-usb" MBR "--template bootable-usb" "FAT32:BOOT::active"
echo "[5] safety and validation"
O=$(R "$EXE format --device $SYSID --template windows-disk --yes --release" 2>&1); echo "$O" | grep -qi protected && ok "system disk refused (dry-run)" || bad "system disk not refused: $O"
O=$(R "$ENVS $EXE format --device $SYSID --template windows-disk --yes --release" 2>&1); echo "$O" | grep -qiE "protected|whitelist" && ok "system disk refused (real mode)" || bad "REAL MODE ACCEPTED SYSTEM DISK: $O"
O=$(R "$ENVS $EXE format --device $D --table gpt --part ext4:rest:x --yes --release" 2>&1); echo "$O" | grep -qi "not supported on Windows" && ok "ext4 rejected on Windows" || bad "ext4 not rejected: $O"
O=$(R "$ENVS $EXE format --device $D --table gpt --part ntfs:rest:\"a;b\" --yes --release" 2>&1); echo "$O" | grep -qi "invalid" && ok "malicious label rejected" || bad "label accepted: $O"
FMT "--template usb-universal" >/dev/null
BEFORE=$(LAY)
case "$BEFORE" in *exFAT*) ok "disk has a real layout before the checks";; *) bad "no layout to compare: $BEFORE";; esac
# invalid plans (even with --release) must not destroy that layout
R "$ENVS $EXE format --device $D --table gpt --part ext4:rest:x --yes --release" >/dev/null 2>&1
R "$ENVS $EXE format --device $D --table gpt --part ntfs:rest:\"a;b\" --yes --release" >/dev/null 2>&1
[ "$(LAY)" = "$BEFORE" ] && ok "invalid plans with --release leave the disk untouched" || bad "an invalid plan modified the disk"
R "set \"VOIDFORGE_TEST_DEVICES=$D\"&& $EXE format --device $D --template windows-disk --yes --release" >/dev/null 2>&1; AFTER=$(LAY)
[ "$BEFORE" = "$AFTER" ] && ok "dry-run leaves the layout identical" || bad "dry-run changed the disk"
echo; echo "RESULT: $PASS passed, $FAILN failed"; [ $FAILN -eq 0 ]
