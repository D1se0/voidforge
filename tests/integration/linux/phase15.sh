#!/usr/bin/env bash
# Phase 15 DoD (Linux): quitting the app closes the privileged helper too, even in the middle of a process.
#  A. the real helper binary: `shutdown` is refused while a wipe runs; `shutdown {force}` cancels it, audits it and the process exits.
#  B. (see phase15-gui.sh) the real GUI: the QUIT button leaves neither a window nor a helper behind.
# Destructive steps only touch a loop device created here, whitelisted via VOIDFORGE_TEST_DEVICES.
set -uo pipefail
cd "$(dirname "$0")/../../.."
H=${H:-$PWD/target/release/voidforge-helper}
WORK=${WORKDIR:-$HOME/.voidforge-work}; mkdir -p "$WORK"
TMP=$(mktemp -d -p "$WORK"); sudo chmod 777 "$TMP"
UIDN=$(stat -c %u "$HOME"); GIDN=$(stat -c %g "$HOME")
OUT="$TMP/out"; mkdir -p "$OUT"; sudo chown "$UIDN:$GIDN" "$OUT"
TOKEN=$(head -c 32 /dev/urandom | od -An -tx1 | tr -d ' \n'); echo "$TOKEN" > "$TMP/token"; chmod 600 "$TMP/token"; sudo chown "$UIDN" "$TMP/token"
SOCK="$TMP/h.sock"; AUDIT="$TMP/audit.jsonl"; LOOP=""
cleanup() { sudo pkill -f "serve --uid $UIDN --gid $GIDN --socket $SOCK" 2>/dev/null; [ -n "$LOOP" ] && sudo losetup -d "$LOOP" 2>/dev/null; sudo rm -rf "$TMP"; }
trap cleanup EXIT
PASS=0; FAILN=0
ok(){ PASS=$((PASS+1)); echo "  PASS: $*"; }
bad(){ FAILN=$((FAILN+1)); echo "  FAIL: $*"; }
check(){ if eval "$2"; then ok "$1"; else bad "$1"; fi; }
helper_pids(){ pgrep -f "voidforge-helper serve --uid $UIDN --gid $GIDN --socket $SOCK" | tr '\n' ' '; }

truncate -s 96M "$TMP/disk.img"; LOOP=$(sudo losetup --find --show "$TMP/disk.img"); echo "== loop device $LOOP"
( echo "$TOKEN" | sudo env VOIDFORGE_ALLOW_DESTRUCTIVE=1 VOIDFORGE_TEST_DEVICES="$LOOP" "$H" serve --uid "$UIDN" --gid "$GIDN" --socket "$SOCK" --audit-log "$AUDIT" \
    --output-root "$OUT" --checkpoint-dir "$TMP/ckpt" --delay 1 > "$TMP/h.out" 2> "$TMP/h.err" ) &
for _ in $(seq 50); do grep -q LISTENING "$TMP/h.out" 2>/dev/null && break; sleep 0.2; done
grep -q LISTENING "$TMP/h.out" || { bad "helper did not start: $(cat "$TMP/h.err")"; exit 1; }
check "the helper is running (one process)" '[ -n "$(helper_pids)" ]'

cat > "$TMP/drive.py" <<'PY'
import json, os, socket, sys, time
sock, tf, uid, gid, path = sys.argv[1:6]
os.setgid(int(gid)); os.setuid(int(uid))
s = socket.socket(socket.AF_UNIX); s.connect(sock); f = s.makefile("rw"); n = [0]; events = []
def call(o):
    n[0] += 1; o["id"] = n[0]; f.write(json.dumps(o) + "\n"); f.flush()
    while True:
        line = f.readline()
        if not line: return {"closed": True}          # the helper closed the connection: it exited
        m = json.loads(line)
        if "event" in m: events.append(m); continue
        if m["id"] == n[0]: return m
call({"op": "hello", "token": open(tf).read().strip(), "client": "it", "version": 1})
d = next(x for x in call({"op": "list_devices"})["result"]["devices"] if x["path"] == path)
p = call({"op": "prepare", "action": {"kind": "wipe", "device_id": d["id"], "method": "gutmann", "verify": "none", "release": True}})
time.sleep(1.6)
e = call({"op": "execute", "confirm_id": p["result"]["confirm_id"], "acknowledged": True, "typed": d["id"]})
job = e["result"]["job_id"]; time.sleep(1.0)                      # let it get going
running = [j for j in call({"op": "jobs"})["result"]["jobs"] if j["id"] == job][0]["status"]
r1 = call({"op": "shutdown"})                                      # polite: must be refused, the wipe keeps going
still = [j for j in call({"op": "jobs"})["result"]["jobs"] if j["id"] == job][0]["status"]
t = time.time(); r2 = call({"op": "shutdown", "force": True})      # the user quit: cancel and exit
print(json.dumps({"job": job, "running_before": running, "polite_code": r1.get("error", {}).get("code"), "status_after_polite": still,
                  "force_ok": r2.get("ok"), "cancelled": (r2.get("result") or {}).get("cancelled_jobs"), "took": round(time.time() - t, 1)}))
PY
R=$(sudo python3 "$TMP/drive.py" "$SOCK" "$TMP/token" "$UIDN" "$GIDN" "$LOOP"); echo "  $R"
J(){ echo "$R" | python3 -c "import json,sys; d=json.load(sys.stdin); print($1)"; }
check "a wipe was running when quitting was requested" '[ "$(J "d[\"running_before\"]")" = running ]'
check "polite shutdown is refused while the wipe runs (code busy)" '[ "$(J "d[\"polite_code\"]")" = busy ]'
check "...and the wipe is still running afterwards" '[ "$(J "d[\"status_after_polite\"]")" = running ]'
check "forced shutdown is accepted and reports the job it cancelled" '[ "$(J "d[\"force_ok\"]")" = True ] && [ "$(J "d[\"cancelled\"]")" = "[$(J "d[\"job\"]")]" ]'
check "forced shutdown did not hang (took $(J "d[\"took\"]")s)" '[ "$(J "d[\"took\"]" | cut -d. -f1)" -lt 15 ]'
for _ in $(seq 40); do [ -z "$(helper_pids)" ] && break; sleep 0.25; done
check "no voidforge-helper process is left" '[ -z "$(helper_pids)" ]'
check "audit: the shutdown was recorded as forced, with the cancelled job" 'sudo grep "\"method\":\"shutdown\"" "$AUDIT" | grep -q "\"forced\":true" && sudo grep "\"method\":\"shutdown\"" "$AUDIT" | grep -q "cancelled_jobs"'
check "audit: the wipe is recorded as cancelled, not completed" 'sudo grep -i "cancel" "$AUDIT" | grep -q wipe || sudo grep -q "\"result\":\"cancelled\"" "$AUDIT"'
check "audit chain intact" 'sudo python3 - "$AUDIT" <<EOP
import json,sys
L=[json.loads(x) for x in open(sys.argv[1]).read().splitlines()]
sys.exit(0 if all(L[i]["prev_hash"]==L[i-1]["hash"] for i in range(1,len(L))) else 1)
EOP'
echo; echo "phase15 linux (helper): $PASS passed, $FAILN failed"; [ "$FAILN" = 0 ]
