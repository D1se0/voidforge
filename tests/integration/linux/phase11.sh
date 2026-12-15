#!/usr/bin/env bash
# Phase 11 DoD (Linux): hot-plug without restarting the helper, stable disk ids, disk type profile, health, hardware report,
# output-folder confinement. Only read-only operations touch real disks; the "new disk" is a loop device created here.
set -uo pipefail
cd "$(dirname "$0")/../../.."
H=${H:-$PWD/target/release/voidforge-helper}
WORK=${WORKDIR:-$HOME/.voidforge-work}; mkdir -p "$WORK"
TMP=$(mktemp -d -p "$WORK"); sudo chmod 777 "$TMP"
UIDN=$(stat -c %u "$HOME"); GIDN=$(stat -c %g "$HOME")
OUT="$TMP/out"; mkdir -p "$OUT"; sudo chown "$UIDN:$GIDN" "$OUT"
TOKEN=$(head -c 32 /dev/urandom | od -An -tx1 | tr -d ' \n'); echo "$TOKEN" > "$TMP/token"; chmod 600 "$TMP/token"; sudo chown "$UIDN" "$TMP/token"
SOCK="$TMP/h.sock"; AUDIT="$TMP/audit.jsonl"; LOOP=""; LOOP2=""; HPID=""
cleanup() { [ -n "$HPID" ] && sudo pkill -f -- "voidforge-helper serve .*--socket $SOCK" 2>/dev/null; sudo kill "$HPID" 2>/dev/null; for l in $LOOP $LOOP2; do sudo losetup -d "$l" 2>/dev/null; done; sudo rm -rf "$TMP"; }
trap cleanup EXIT
PASS=0; FAILN=0
ok(){ PASS=$((PASS+1)); echo "  PASS: $*"; }
bad(){ FAILN=$((FAILN+1)); echo "  FAIL: $*"; }
check(){ if eval "$2"; then ok "$1"; else bad "$1"; fi; }

( echo "$TOKEN" | sudo "$H" serve --uid "$UIDN" --gid "$GIDN" --socket "$SOCK" --audit-log "$AUDIT" --output-root "$OUT" --checkpoint-dir "$TMP/ckpt" > "$TMP/h.out" 2> "$TMP/h.err" ) &
HPID=$!
for _ in $(seq 50); do grep -q LISTENING "$TMP/h.out" 2>/dev/null && break; sleep 0.2; done
grep -q LISTENING "$TMP/h.out" || { bad "helper did not start: $(cat "$TMP/h.err")"; exit 1; }

# One persistent connection = the GUI's view: it never reconnects between listings.
cat > "$TMP/drive.py" <<'PY'
import json, os, socket, sys
sock, tf, uid, gid, out = sys.argv[1:6]
os.setgid(int(gid)); os.setuid(int(uid))
s = socket.socket(socket.AF_UNIX); s.connect(sock); f = s.makefile("rw"); n = [0]
def call(o):
    n[0] += 1; o["id"] = n[0]; f.write(json.dumps(o) + "\n"); f.flush()
    while True:
        m = json.loads(f.readline())
        if "event" not in m and m["id"] == n[0]: return m
call({"op": "hello", "token": open(tf).read().strip(), "client": "it", "version": 1})
def devs(): return {d["path"]: d for d in call({"op": "list_devices"})["result"]["devices"]}
res = {}
for cmd in sys.stdin:
    cmd = cmd.strip()
    if cmd == "list":
        d = devs(); print(json.dumps({p: {"id": x["id"], "kind": x["profile"]["kind"], "tags": x["profile"]["tags"], "protected": x["protected"]} for p, x in d.items()}))
    elif cmd.startswith("health "):
        d = devs()[cmd.split()[1]]; r = call({"op": "health", "device_id": d["id"]}); print(json.dumps(r["result"]["health"] if r["ok"] else r))
    elif cmd.startswith("report "):
        d = devs()[cmd.split()[1]]; r = call({"op": "hw_report", "device_id": d["id"], "out_dir": out + "/reports"}); print(json.dumps({"ok": r["ok"], "saved": r.get("result", {}).get("saved"), "err": r.get("error"), "kind": r.get("result", {}).get("report", {}).get("profile", {}).get("kind")}))
    elif cmd.startswith("report_outside "):
        d = devs()[cmd.split()[1]]; r = call({"op": "hw_report", "device_id": d["id"], "out_dir": "/etc/cron.d/x"}); print(json.dumps({"ok": r["ok"], "code": r.get("error", {}).get("code")}))
    elif cmd == "sessions_path":  # mixed separators / non-existent nested path, as the Windows GUI builds them
        r = call({"op": "recover_list", "session": out + "/sessions/never-created.json"}); print(json.dumps({"code": r.get("error", {}).get("code"), "msg": r.get("error", {}).get("message")}))
PY
drive(){ printf '%s\n' "$@" | sudo python3 "$TMP/drive.py" "$SOCK" "$TMP/token" "$UIDN" "$GIDN" "$OUT"; }
fld(){ python3 -c "import json,sys; d=json.loads(sys.stdin.read().splitlines()[$2]); print($1)"; }

truncate -s 32M "$TMP/a.img"; truncate -s 48M "$TMP/b.img"
LOOP=$(sudo losetup --find --show "$TMP/a.img"); echo "== first loop $LOOP"
# three driver sessions against the SAME helper process (it keeps the stable-id registry for its whole life)
L1=$(drive list)
LOOP2=$(sudo losetup --find --show "$TMP/b.img"); echo "== hot-plugged $LOOP2"
L2=$(drive list)
sudo losetup -d "$LOOP2"; PLUGGED=$LOOP2; LOOP2=""; L3=$(drive list)
pyj(){ python3 -c "import json,sys; a=json.loads(sys.argv[1]); b=json.loads(sys.argv[2]); c=json.loads(sys.argv[3]); print($1)" "$L1" "$L2" "$L3"; }
check "loop device present in the first listing" '[ "$(pyj "\"$LOOP\" in a")" = True ]'
check "the hot-plugged disk shows up WITHOUT restarting the helper" '[ "$(pyj "\"$PLUGGED\" in b and \"$PLUGGED\" not in a")" = True ]'
check "unplugging removes it again" '[ "$(pyj "\"$PLUGGED\" not in c")" = True ]'
check "existing ids are identical before and after the hot-plug (ids are stable)" '[ "$(pyj "all(a[p][\"id\"]==b[p][\"id\"]==c[p][\"id\"] for p in a)")" = True ]'
check "the new disk got an id nobody else has" '[ "$(pyj "b[\"$PLUGGED\"][\"id\"] not in [x[\"id\"] for p,x in b.items() if p != \"$PLUGGED\"]")" = True ]'
check "loop devices are profiled as image files" '[ "$(pyj "a[\"$LOOP\"][\"kind\"]")" = file_backed ]'
SYSDEV=$(echo "$L1" | python3 -c "import json,sys; d=json.load(sys.stdin); print(next((p for p,x in d.items() if x['protected']), ''))")
check "the system disk is listed as protected and profiled ($SYSDEV: $(echo "$L1" | python3 -c "import json,sys; d=json.load(sys.stdin); print(d['$SYSDEV']['kind'], d['$SYSDEV']['tags'])" 2>/dev/null))" '[ -n "$SYSDEV" ]'

echo "--- health (read-only, also on the system disk)"
HL=$(drive "health $LOOP"); echo "  loop: $(echo "$HL" | cut -c1-160)"
check "health of a loop device: unavailable with a reason, no crash" '[ "$(echo "$HL" | fld "d[\"available\"]" 0)" = False ] && echo "$HL" | grep -q "no physical drive"'
HS=$(drive "health $SYSDEV"); echo "  system: $(echo "$HS" | cut -c1-200)"
check "health of the system disk is answered (read-only op allowed)" 'echo "$HS" | grep -q "\"source\""'
check "smartctl output is classified (available or explained)" '[ "$(echo "$HS" | fld "bool(d[\"available\"] or d[\"reason\"])" 0)" = True ]'

echo "--- hardware report"
RP=$(drive "report $LOOP"); echo "  $RP"
check "hw_report saved JSON + Markdown inside the output folder" '[ "$(echo "$RP" | fld "d[\"ok\"]" 0)" = True ] && ls "$OUT"/reports/*.json "$OUT"/reports/*.md >/dev/null 2>&1'
check "the saved report is valid JSON and has capabilities + health" 'python3 -c "import json,glob; d=json.load(open(glob.glob(\"$OUT/reports/*.json\")[0])); assert \"capabilities\" in d and \"health\" in d and d[\"profile\"][\"kind\"]==\"file_backed\""'
RO=$(drive "report_outside $LOOP"); check "a report cannot be written outside the output folder ($RO)" '[ "$(echo "$RO" | fld "d[\"code\"]" 0)" = forbidden ] && [ ! -e /etc/cron.d/x ]'
SP=$(drive "sessions_path"); check "nested output paths below the output root resolve (no 'outside the allowed output folders': $SP)" '! echo "$SP" | grep -q "outside the allowed"'

echo "--- CLI on the designated test disk (read-only)"
if [ -b /dev/sdb ]; then
  CL=$(sudo ./target/release/voidforge hw-report --device /dev/sdb 2>&1 | head -3); echo "  $CL"
  check "voidforge hw-report works on /dev/sdb" 'echo "$CL" | grep -q "Hardware report"'
  check "voidforge health works on /dev/sdb" 'sudo ./target/release/voidforge health --device /dev/sdb | grep -q "\"available\""'
fi
echo "phase11 linux: $PASS passed, $FAILN failed"; [ "$FAILN" = 0 ]
