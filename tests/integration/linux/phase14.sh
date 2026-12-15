#!/usr/bin/env bash
# Phase 14 DoD (Linux): a zero-wiped disk has nothing to mount; "Prepare disk" gives it a partition table + filesystem and,
# only if asked, mounts it for the user. Destructive steps only touch loop devices created here, whitelisted via
# VOIDFORGE_TEST_DEVICES. Results are cross-checked independently (findmnt, blkid, sfdisk, writing as the user).
set -uo pipefail
cd "$(dirname "$0")/../../.."
H=${H:-$PWD/target/release/voidforge-helper}
WORK=${WORKDIR:-$HOME/.voidforge-work}; mkdir -p "$WORK"
TMP=$(mktemp -d -p "$WORK"); sudo chmod 777 "$TMP"
UIDN=$(stat -c %u "$HOME"); GIDN=$(stat -c %g "$HOME"); UNAME=$(id -un "$UIDN")
OUT="$TMP/out"; mkdir -p "$OUT"; sudo chown "$UIDN:$GIDN" "$OUT"
TOKEN=$(head -c 32 /dev/urandom | od -An -tx1 | tr -d ' \n'); echo "$TOKEN" > "$TMP/token"; chmod 600 "$TMP/token"; sudo chown "$UIDN" "$TMP/token"
SOCK="$TMP/h.sock"; AUDIT="$TMP/audit.jsonl"; LOOP=""; HPID=""
cleanup() {
  [ -n "$HPID" ] && sudo pkill -f -- "voidforge-helper serve .*--socket $SOCK" 2>/dev/null; sudo kill "$HPID" 2>/dev/null
  if [ -n "$LOOP" ]; then for m in $(findmnt -rn -o TARGET -S "${LOOP}p1" 2>/dev/null) $(findmnt -rn -o TARGET -S "${LOOP}p2" 2>/dev/null); do sudo umount "$m" 2>/dev/null; done; sudo losetup -d "$LOOP" 2>/dev/null; fi
  sudo rmdir /run/media/"$UNAME"/* 2>/dev/null; sudo rm -rf "$TMP"
}
trap cleanup EXIT
PASS=0; FAILN=0
ok(){ PASS=$((PASS+1)); echo "  PASS: $*"; }
bad(){ FAILN=$((FAILN+1)); echo "  FAIL: $*"; }
check(){ if eval "$2"; then ok "$1"; else bad "$1"; fi; }

truncate -s 512M "$TMP/disk.img"
LOOP=$(sudo losetup --find --show -P "$TMP/disk.img"); echo "== loop device $LOOP (user $UNAME)"
( echo "$TOKEN" | sudo env VOIDFORGE_ALLOW_DESTRUCTIVE=1 VOIDFORGE_TEST_DEVICES="$LOOP" "$H" serve --uid "$UIDN" --gid "$GIDN" --socket "$SOCK" --audit-log "$AUDIT" \
    --output-root "$OUT" --checkpoint-dir "$TMP/ckpt" --delay 1 > "$TMP/h.out" 2> "$TMP/h.err" ) &
HPID=$!
for _ in $(seq 50); do grep -q LISTENING "$TMP/h.out" 2>/dev/null && break; sleep 0.2; done
grep -q LISTENING "$TMP/h.out" || { bad "helper did not start: $(cat "$TMP/h.err")"; exit 1; }

DRIVER="$TMP/drive.py"; cat > "$DRIVER" <<'PY'
import json, os, socket, sys, time
sock, tf, uid, gid, action, path = sys.argv[1:7]
extra = sys.argv[7:]
os.setgid(int(gid)); os.setuid(int(uid))
s = socket.socket(socket.AF_UNIX); s.connect(sock); f = s.makefile("rw")
n = [0]; events = []
def call(o):
    n[0] += 1; o["id"] = n[0]; f.write(json.dumps(o) + "\n"); f.flush()
    while True:
        m = json.loads(f.readline())
        if "event" in m: events.append(m); continue
        if m["id"] == n[0]: return m
def wait(job):
    while True:
        for e in events:
            if e["event"] == "job_done" and e["job"] == job: return e
        m = json.loads(f.readline()); events.append(m)
def run(action):
    p = call({"op": "prepare", "action": action})
    if not p["ok"]: return {"error": p["error"]}
    summary = p["result"]["summary"]
    time.sleep(1.6)
    e = call({"op": "execute", "confirm_id": p["result"]["confirm_id"], "acknowledged": True, "typed": d["id"]})
    if not e["ok"]: return {"error": e["error"]}
    done = wait(e["result"]["job_id"])
    return {"status": done["status"], "summary": summary, "result": done["result"]}
call({"op": "hello", "token": open(tf).read().strip(), "client": "it", "version": 1})
devs = call({"op": "list_devices"})["result"]["devices"]
d = next(x for x in devs if x["path"] == path)
if action == "wipe":
    print(json.dumps(run({"kind": "wipe", "device_id": d["id"], "method": "zero", "verify": "last", "release": True})["status"]))
elif action == "format":
    table, fs, label, mount = extra
    r = run({"kind": "format", "device_id": d["id"], "table": table, "parts": [f"{fs}:rest:{label}"], "full": False, "release": True, "mount": mount == "1"})
    rep = (r.get("result") or {}).get("report") or {}
    print(json.dumps({"status": r.get("status"), "error": r.get("error") or (r.get("result") or {}).get("error"), "mounted": rep.get("mounted"), "mismatches": rep.get("mismatches"), "summary": r.get("summary")}))
PY
drive(){ sudo python3 "$DRIVER" "$SOCK" "$TMP/token" "$UIDN" "$GIDN" "$@"; }
J(){ python3 -c "import json,sys; d=json.loads(sys.stdin.read()); print($1)"; }
mounts(){ findmnt -rn -o TARGET -S "${LOOP}p1" 2>/dev/null | head -1; }
settle(){ sudo udevadm settle; sleep 0.5; }

echo "--- a disk wiped with zeros has nothing to mount"
sudo dd if=/dev/urandom of="$LOOP" bs=1M count=8 status=none
W=$(drive wipe "$LOOP"); echo "  wipe: $W"; settle
check "wipe completed" '[ "$W" = "\"completed\"" ]'
check "no filesystem signature is left (blkid finds nothing)" '[ -z "$(sudo blkid -p "$LOOP" 2>/dev/null)" ]'
check "no partitions, so nothing can be mounted" '! [ -b "${LOOP}p1" ]'
check "the surface is all zeros" 'sudo cmp -n 67108864 "$LOOP" /dev/zero >/dev/null'

try() { # table fs label mount expected_type
  local table=$1 fs=$2 label=$3 mount=$4 want=$5
  echo "--- $table + $fs \"$label\" mount=$mount"
  R=$(drive format "$LOOP" "$table" "$fs" "$label" "$mount"); echo "  $(echo "$R" | cut -c1-260)"; settle
  check "$fs: format completed without mismatches" '[ "$(echo "$R" | J "d[\"status\"]")" = completed ] && [ "$(echo "$R" | J "d[\"mismatches\"]")" = "[]" ]'
  check "$fs: partition table is $table (sfdisk)" '[ "$(sudo sfdisk -d "$LOOP" 2>/dev/null | sed -n "s/^label: //p")" = "$( [ "$table" = gpt ] && echo gpt || echo dos )" ]'
  check "$fs: blkid sees $want with label $label" 'sudo blkid -p -o export "${LOOP}p1" | grep -qx "TYPE=$want" && sudo blkid -p -o export "${LOOP}p1" | grep -qix "LABEL=$label"'
  MP=$(mounts)
  if [ "$mount" = 1 ]; then
    check "$fs: it IS mounted (findmnt, independent of the helper)" '[ -n "$MP" ]'
    check "$fs: mounted under /run/media/$UNAME/ where file managers look" '[[ "$MP" == /run/media/$UNAME/* ]]'
    check "$fs: the helper reported the same mount point" '[ "$(echo "$R" | J "d[\"mounted\"][0][\"mountpoint\"]")" = "$MP" ]'
    check "$fs: the user can create and delete files there (not root-only)" 'sudo -u "$UNAME" sh -c "echo hola > \"$MP/prueba.txt\" && cat \"$MP/prueba.txt\" >/dev/null && rm \"$MP/prueba.txt\""'
    check "$fs: mounted nosuid,nodev" 'findmnt -rn -o OPTIONS -M "$MP" | grep -q nosuid && findmnt -rn -o OPTIONS -M "$MP" | grep -q nodev'
    sudo umount "$MP"
  else
    check "$fs: NOT mounted when the user did not ask for it" '[ -z "$MP" ]'
    check "$fs: report lists no mounted volume" '[ "$(echo "$R" | J "d[\"mounted\"]")" = "[]" ]'
  fi
  check "$fs: nothing stays mounted afterwards" '[ -z "$(mounts)" ]'
}
try gpt ext4 Datos 1 ext4
try mbr fat32 USBDISK 1 vfat
try gpt exfat Compartido 1 exfat
try gpt ntfs Windows 1 ntfs
try gpt ext4 Solo 0 ext4
try mbr exfat Vacio 0 exfat
echo "--- a second mount point is chosen when the name is taken"
sudo mkdir -p "/run/media/$UNAME/Datos"; sudo mount -t tmpfs tmpfs "/run/media/$UNAME/Datos"
R=$(drive format "$LOOP" gpt ext4 Datos 1); settle; MP=$(mounts); echo "  mounted at: $MP"
check "name collision: mounted at a different, free mount point" '[ -n "$MP" ] && [ "$MP" != "/run/media/$UNAME/Datos" ]'
sudo umount "$MP" 2>/dev/null; sudo umount "/run/media/$UNAME/Datos"; sudo rmdir "/run/media/$UNAME/Datos" 2>/dev/null
echo "--- command line: --mount / --no-mount (sudo user is the owner)"
CLI=${CLI:-$PWD/target/release/voidforge}
cli(){ sudo env VOIDFORGE_ALLOW_DESTRUCTIVE=1 VOIDFORGE_TEST_DEVICES="$LOOP" VOIDFORGE_AUDIT_LOG="$TMP/cli-audit.jsonl" "$CLI" format --device "$LOOP" --yes --release --json --table gpt "$@" 2>&1 | tail -1; }
RC=$(cli --part ext4:rest:CliDisk --mount); settle; MP=$(mounts); echo "  mounted at: $MP"
check "CLI --mount: mounted under /run/media/$UNAME/" '[[ "$MP" == /run/media/$UNAME/CliDisk* ]]'
check "CLI --mount: the JSON report lists the volume" 'echo "$RC" | python3 -c "import json,sys; r=json.load(sys.stdin)[\"report\"]; sys.exit(0 if r[\"mounted\"] and r[\"verified\"] else 1)"'
check "CLI --mount: the sudo user (not root) can write there" 'sudo -u "$UNAME" sh -c "touch \"$MP/x\" && rm \"$MP/x\""'
sudo umount "$MP" 2>/dev/null
RC=$(cli --part exfat:rest:CliOff --no-mount); settle
check "CLI --no-mount: formatted, verified and left unmounted" '[ -z "$(mounts)" ] && echo "$RC" | grep -q "\"verified\":true"'
RC=$(cli --part ext4:rest:X --mount --no-mount)
check "CLI: --mount and --no-mount together are refused" 'echo "$RC" | grep -qi "exclude"'
echo "--- audit"
check "the audit chain is intact after all of this" 'sudo python3 - "$AUDIT" <<EOF
import json,sys,hashlib
L=[json.loads(x) for x in open(sys.argv[1]).read().splitlines()]
sys.exit(0 if len(L)>10 and all(L[i]["prev_hash"]==L[i-1]["hash"] for i in range(1,len(L))) else 1)
EOF'
echo; echo "phase14 linux: $PASS passed, $FAILN failed"; [ "$FAILN" = 0 ]
