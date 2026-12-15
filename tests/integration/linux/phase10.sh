#!/usr/bin/env bash
# Phase 10 DoD (Linux): the helper's disk inspection proves what a wipe left behind, end to end on a real block device.
# Destructive steps only touch a loop device created here (and, with USE_SDB=1, the designated 20 GiB test disk) and
# whitelisted via VOIDFORGE_TEST_DEVICES. Verification is cross-checked independently with cmp and sha256sum.
set -uo pipefail
cd "$(dirname "$0")/../../.."
H=${H:-$PWD/target/release/voidforge-helper}
WORK=${WORKDIR:-$HOME/.voidforge-work}; mkdir -p "$WORK"
TMP=$(mktemp -d -p "$WORK"); sudo chmod 777 "$TMP"
UIDN=$(stat -c %u "$HOME"); GIDN=$(stat -c %g "$HOME")
OUT="$TMP/out"; mkdir -p "$OUT"; sudo chown "$UIDN:$GIDN" "$OUT"
TOKEN=$(head -c 32 /dev/urandom | od -An -tx1 | tr -d ' \n'); echo "$TOKEN" > "$TMP/token"; chmod 600 "$TMP/token"; sudo chown "$UIDN" "$TMP/token"
SOCK="$TMP/h.sock"; AUDIT="$TMP/audit.jsonl"; LOOP=""; HPID=""
cleanup() { [ -n "$HPID" ] && sudo pkill -f -- "voidforge-helper serve .*--socket $SOCK" 2>/dev/null; sudo kill "$HPID" 2>/dev/null; [ -n "$LOOP" ] && sudo losetup -d "$LOOP" 2>/dev/null; sudo rm -rf "$TMP"; }
trap cleanup EXIT
PASS=0; FAILN=0
ok(){ PASS=$((PASS+1)); echo "  PASS: $*"; }
bad(){ FAILN=$((FAILN+1)); echo "  FAIL: $*"; }
check(){ if eval "$2"; then ok "$1"; else bad "$1"; fi; }

truncate -s 64M "$TMP/disk.img"; head -c 5M /dev/urandom > "$TMP/rnd"; dd if="$TMP/rnd" of="$TMP/disk.img" conv=notrunc status=none
printf 'STRAY' | dd of="$TMP/disk.img" bs=1 seek=$((40*1024*1024+777)) conv=notrunc status=none
LOOP=$(sudo losetup --find --show -P "$TMP/disk.img"); echo "== loop device $LOOP"
WL="$LOOP"
if [ "${USE_SDB:-}" = 1 ] && [ -b /dev/sdb ] && [ "$(lsblk -dn -o SIZE /dev/sdb)" = "20G" ] && ! lsblk -n -o MOUNTPOINT /dev/sdb | grep -q .; then WL="$LOOP,/dev/sdb"; echo "== also using the designated 20 GiB test disk /dev/sdb"; fi

( echo "$TOKEN" | sudo env VOIDFORGE_ALLOW_DESTRUCTIVE=1 VOIDFORGE_TEST_DEVICES="$WL" "$H" serve --uid "$UIDN" --gid "$GIDN" --socket "$SOCK" --audit-log "$AUDIT" \
    --output-root "$OUT" --checkpoint-dir "$TMP/ckpt" --delay 1 > "$TMP/h.out" 2> "$TMP/h.err" ) &
HPID=$!
for _ in $(seq 50); do grep -q LISTENING "$TMP/h.out" 2>/dev/null && break; sleep 0.2; done
grep -q LISTENING "$TMP/h.out" || { bad "helper did not start: $(cat "$TMP/h.err")"; exit 1; }

DRIVER="$TMP/drive.py"; cat > "$DRIVER" <<'PY'
import json, os, socket, sys, time
sock, tf, uid, gid, action, path = sys.argv[1:7]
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
call({"op": "hello", "token": open(tf).read().strip(), "client": "it", "version": 1})
devs = call({"op": "list_devices"})["result"]["devices"]
d = next(x for x in devs if x["path"] == path)
if action == "inspect":
    r = call({"op": "inspect", "source": {"kind": "device", "device_id": d["id"]}, "cells": 256})
    done = wait(r["result"]["job_id"]); rep = done["result"]["report"]
    streamed = "".join(e["data"]["cells"] for e in events if e["event"] == "progress" and e["data"].get("phase") == "inspect")
    print(json.dumps({"status": done["status"], "all_zero": rep["all_zero"], "zero_percent": rep["zero_percent"], "first_nonzero": rep["first_nonzero"],
                      "sha256": rep["sha256"], "cells": rep["cells"], "stream_equals_final": streamed == rep["cells"], "samples": [x["label"] for x in rep["samples"]]}))
elif action == "wipe":
    p = call({"op": "prepare", "action": {"kind": "wipe", "device_id": d["id"], "method": "zero", "verify": "last", "release": True}})
    if not p["ok"]: print(json.dumps({"error": p["error"]})); sys.exit(0)
    time.sleep(1.6)
    e = call({"op": "execute", "confirm_id": p["result"]["confirm_id"], "acknowledged": True, "typed": d["id"]})
    if not e["ok"]: print(json.dumps({"error": e["error"]})); sys.exit(0)
    done = wait(e["result"]["job_id"]); print(json.dumps({"status": done["status"], "mode": e["result"]["mode"]}))
elif action == "shutdown":
    r = call({"op": "shutdown"}); print(json.dumps(r))
PY
drive(){ sudo python3 "$DRIVER" "$SOCK" "$TMP/token" "$UIDN" "$GIDN" "$1" "$2"; }
field(){ python3 -c "import json,sys; d=json.loads(sys.stdin.read()); print(d.get('$1'))"; }

for DEV in "$LOOP" $( [ "$WL" != "$LOOP" ] && echo /dev/sdb ); do
  echo "--- $DEV"
  if [ "$DEV" = /dev/sdb ]; then sudo dd if=/dev/urandom of=/dev/sdb bs=1M count=64 status=none; sudo dd if=/dev/urandom of=/dev/sdb bs=1M count=8 seek=12000 status=none; fi
  B=$(drive inspect "$DEV"); echo "  before: $(echo "$B" | cut -c1-170)"
  check "$DEV: surface with data is NOT reported clean" '[ "$(echo "$B" | field all_zero)" = False ]'
  check "$DEV: the map streamed live equals the final map" '[ "$(echo "$B" | field stream_equals_final)" = True ]'
  check "$DEV: the map shows data first and zeros later" '[ "$(echo "$B" | python3 -c "import json,sys; c=json.load(sys.stdin)[\"cells\"]; print(c[0]==\"d\" and c.count(\"0\")>10)")" = True ]'
  if [ "$DEV" = "$LOOP" ]; then
    check "$DEV: the stray bytes written at a known offset are the data found (first_nonzero < 4096, random header)" '[ "$(echo "$B" | field first_nonzero)" -lt 4096 ]'
  fi
  W=$(drive wipe "$DEV"); echo "  wipe: $W"
  check "$DEV: real zero wipe completed" '[ "$(echo "$W" | field status)" = completed ] && [ "$(echo "$W" | field mode)" = real ]'
  A=$(drive inspect "$DEV"); echo "  after:  $(echo "$A" | cut -c1-170)"
  check "$DEV: inspection now PROVES the disk all zero" '[ "$(echo "$A" | field all_zero)" = True ] && [ "$(echo "$A" | field zero_percent)" = 100.0 ]'
  SIZE=$(sudo blockdev --getsize64 "$DEV")
  EXPECT=$(head -c "$SIZE" /dev/zero | sha256sum | cut -d' ' -f1)
  check "$DEV: helper SHA-256 equals the SHA-256 of $SIZE zero bytes (independent)" '[ "$(echo "$A" | field sha256)" = "$EXPECT" ]'
  check "$DEV: independent cmp against /dev/zero agrees" 'sudo cmp -n "$SIZE" "$DEV" /dev/zero'
  check "$DEV: samples include sector 0 and the last sector" 'echo "$A" | field samples | grep -q "Sector 0" && echo "$A" | field samples | grep -q "ltimo sector"'
done

echo "--- shutdown op (only the real binary enables it)"
S=$(drive shutdown "$LOOP"); check "authenticated shutdown is accepted when idle" 'echo "$S" | grep -q stopping'
sleep 1; check "helper process exited" '! sudo kill -0 "$HPID" 2>/dev/null'; HPID=""
echo "phase10 linux: $PASS passed, $FAILN failed"; [ "$FAILN" = 0 ]
