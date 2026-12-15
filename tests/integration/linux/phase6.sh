#!/usr/bin/env bash
# Phase 6 DoD (Linux): privileged helper over a Unix socket, driven as an unprivileged user (uid 1000).
# Destructive steps only touch a loop device created here and whitelisted via VOIDFORGE_TEST_DEVICES.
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
ok(){ PASS=$((PASS+1)); [ -n "${VERBOSE:-}" ] && echo "  PASS: $*"; return 0; }
bad(){ FAILN=$((FAILN+1)); echo "  FAIL: $*"; }
check(){ if eval "$2"; then ok "$1"; else bad "$1"; fi; }
asuser(){ sudo setpriv --reuid="$UIDN" --regid="$GIDN" --clear-groups "$@"; }
call(){ asuser "$H" call --socket "$SOCK" --token-file "$TMP/token" "$@"; }
jq_(){ python3 -c "import json,sys
for l in sys.stdin:
    try: d=json.loads(l)
    except Exception: continue
    $1"; }

start_helper(){ # env assignments in "$@" ; token on stdin
  [ -n "$HPID" ] && { sudo pkill -f -- "voidforge-helper serve .*--socket $SOCK" 2>/dev/null; sudo kill "$HPID" 2>/dev/null; wait "$HPID" 2>/dev/null; HPID=""; }
  rm -f "$SOCK"; : > "$TMP/h.out"
  ( echo "$TOKEN" | sudo env "$@" "$H" serve --uid "$UIDN" --gid "$GIDN" --socket "$SOCK" --audit-log "$AUDIT" \
      --output-root "$OUT" --checkpoint-dir "$TMP/ckpt" --delay 1 > "$TMP/h.out" 2> "$TMP/h.err" ) &
  HPID=$!
  for _ in $(seq 50); do grep -q LISTENING "$TMP/h.out" 2>/dev/null && break; sleep 0.2; done
  grep -q LISTENING "$TMP/h.out" || { bad "helper did not start: $(cat "$TMP/h.err")"; return 1; }
}

truncate -s 64M "$TMP/disk.img"; head -c 3M /dev/urandom > "$TMP/rnd"; dd if="$TMP/rnd" of="$TMP/disk.img" conv=notrunc status=none
LOOP=$(sudo losetup --find --show -P "$TMP/disk.img")
echo "== loop device $LOOP"

echo "--- dry-run helper (no VOIDFORGE_ALLOW_DESTRUCTIVE)"
start_helper VOIDFORGE_ALLOW_DESTRUCTIVE= || exit 1
LIST=$(call '{"op":"list_devices"}')
ID=$(echo "$LIST" | jq_ "
    if d.get('ok') and 'devices' in d.get('result',{}):
        for x in d['result']['devices']:
            if x['path']=='$LOOP': print(x['id'])")
SYS=$(echo "$LIST" | jq_ "
    if d.get('ok') and 'devices' in d.get('result',{}):
        for x in d['result']['devices']:
            if x['protected'] and x['path']!='$LOOP': print(x['id']); break")
check "loop device listed with an id ($ID)" '[ -n "$ID" ]'
check "a protected (system) device exists and is flagged ($SYS)" '[ -n "$SYS" ]'
[ -z "$ID" ] && { echo "cannot continue"; exit 1; }

# kernel peer-credential check: another local user cannot even talk to the socket
check "socket is 0600 and owned by the served user" '[ "$(sudo stat -c "%a %u" "$SOCK")" = "600 $UIDN" ]'
R=$(sudo setpriv --reuid=65534 --regid=65534 --clear-groups "$H" call --socket "$SOCK" --token-file "$TMP/token" '{"op":"ping"}' 2>&1)
check "other uid (nobody) cannot use the helper" '! echo "$R" | grep -q pong'
echo wrongtokenwrongtokenwrongtokenwrongtoken > "$TMP/badtoken"
R=$(asuser "$H" call --socket "$SOCK" --token-file "$TMP/badtoken" '{"op":"ping"}' 2>&1)
check "wrong token refused" 'echo "$R" | grep -q auth_failed && ! echo "$R" | grep -q pong'
R=$(call '{"op":"prepare","action":{"kind":"wipe","device_id":"'$SYS'","method":"zero","verify":"none"}}')
check "system disk refused at prepare" 'echo "$R" | grep -q "\"code\":\"forbidden\""'
R=$(call '{"op":"prepare","override_system":true,"action":{"kind":"wipe","device_id":"'$SYS'","method":"zero","verify":"none"}}')
check "override_system is not part of the protocol" 'echo "$R" | grep -q "\"ok\":false"'
R=$(call '{"op":"prepare","action":{"kind":"wipe","device_id":"/dev/sda","method":"zero","verify":"none"}}')
check "raw device paths are not accepted as ids" 'echo "$R" | grep -q "invalid_parameter\|bad_request"'
cmp -s <(head -c 3M "$LOOP") "$TMP/rnd" && ok "data intact after refusals" || bad "data changed after refusals"

echo "--- dry-run wipe through the helper writes nothing"
P=$(call '{"op":"prepare","action":{"kind":"wipe","device_id":"'$ID'","method":"zero","verify":"none"}}')
CID=$(echo "$P" | jq_ "print(d['result']['confirm_id']) if 'confirm_id' in d.get('result',{}) else None")
check "prepare answers mode dry-run" 'echo "$P" | grep -q "\"mode\":\"dry-run\""'
R=$(call '{"sleep_secs":2}' '{"op":"execute","confirm_id":"'$CID'","acknowledged":true,"typed":"'$ID'"}')
check "dry-run job completes" 'echo "$R" | grep -q "\"status\":\"completed\""'
cmp -s <(head -c 3M "$LOOP") "$TMP/rnd" && ok "loop device untouched by dry-run" || bad "dry-run modified the device"

echo "--- real helper (whitelist: $LOOP)"
start_helper VOIDFORGE_ALLOW_DESTRUCTIVE=1 VOIDFORGE_TEST_DEVICES="$LOOP" || exit 1
R=$(call '{"op":"prepare","action":{"kind":"wipe","device_id":"'$SYS'","method":"zero","verify":"none"}}')
check "system disk still refused in real mode" 'echo "$R" | grep -q "\"code\":\"forbidden\""'
R=$(call '{"op":"prepare","action":{"kind":"wipe","device_id":"'$ID'","method":"zero","verify":"last","cert_dir":"'$OUT'/certs"}}' )
CID=$(echo "$R" | jq_ "print(d['result']['confirm_id']) if 'confirm_id' in d.get('result',{}) else None")
R2=$(call '{"op":"execute","confirm_id":"'$CID'","acknowledged":true,"typed":"'$ID'"}')
check "execute before the countdown is refused" 'echo "$R2" | grep -q too_early'
R=$(call '{"op":"prepare","action":{"kind":"wipe","device_id":"'$ID'","method":"zero","verify":"last","cert_dir":"'$OUT'/certs"}}' '{"sleep_secs":2}' )
CID=$(echo "$R" | jq_ "print(d['result']['confirm_id']) if 'confirm_id' in d.get('result',{}) else None" | tail -1)
# wrong phrase burns the token; nothing written
R=$(call '{"sleep_secs":0}' '{"op":"execute","confirm_id":"'$CID'","acknowledged":true,"typed":"WRONG"}')
sleep 0
cmp -s <(head -c 3M "$LOOP") "$TMP/rnd" && ok "wrong confirmation phrase writes nothing" || bad "wrong phrase modified device"
# correct flow in one connection: prepare, wait, execute, follow until job_done
FLOW=$(python3 - "$H" "$SOCK" "$TMP/token" "$ID" "$OUT" "$UIDN" "$GIDN" <<'PY'
import json,socket,subprocess,sys,time,os
h,sock,tf,dev,out,uid,gid=sys.argv[1:8]
os.setgid(int(gid)); os.setuid(int(uid))
s=socket.socket(socket.AF_UNIX); s.connect(sock); f=s.makefile('rw')
def send(o): f.write(json.dumps(o)+"\n"); f.flush()
def rd():
    return json.loads(f.readline())
tok=open(tf).read().strip()
send({"id":1,"op":"hello","token":tok,"client":"it","version":1}); rd()
send({"id":2,"op":"prepare","action":{"kind":"wipe","device_id":dev,"method":"zero","verify":"last","cert_dir":out+"/certs"}})
p=rd(); cid=p["result"]["confirm_id"]; time.sleep(1.5)
send({"id":3,"op":"execute","confirm_id":cid,"acknowledged":True,"typed":dev.lower().replace("loop","LOOP")})
e=rd(); print("execute",json.dumps(e)[:200])
job=e["result"]["job_id"]; prog=0
while True:
    m=rd()
    if m.get("event")=="progress": prog+=1
    if m.get("event")=="job_done": print("done",m["status"],"progress_events",prog,"cert",m["result"].get("certificate")); break
PY
)
echo "$FLOW" | sed 's/^/    /'
check "wipe via IPC completed" 'echo "$FLOW" | grep -q "^done completed"'
check "progress events were streamed" 'echo "$FLOW" | grep -Eq "progress_events [1-9]"'
check "device is zeroed (cmp with /dev/zero)" 'sudo cmp -n 67108864 "$LOOP" /dev/zero'
check "certificate JSON + PDF written and owned by the user" '[ "$(ls $OUT/certs/*.json $OUT/certs/*.pdf 2>/dev/null | wc -l)" = 2 ] && [ "$(stat -c %u $OUT/certs)" = "$UIDN" ]'
check "audit log chain verifies" 'sudo "$H" audit-verify "$AUDIT"'
check "audit has prepare/blocked/started/finished entries" 'sudo grep -q "\"prepare\"" "$AUDIT" && sudo grep -q "blocked" "$AUDIT" && sudo grep -q "started" "$AUDIT" && sudo grep -q "Completed" "$AUDIT"'
check "audit log is mode 0600 owned by root (the helper), not by the user" '[ "$(sudo stat -c "%a %u" "$AUDIT")" = "600 0" ]'

echo "--- format through the helper"
FLOW=$(python3 - "$SOCK" "$TMP/token" "$ID" "$UIDN" "$GIDN" <<'PY'
import json,socket,sys,time,os
sock,tf,dev,uid,gid=sys.argv[1:6]
os.setgid(int(gid)); os.setuid(int(uid))
s=socket.socket(socket.AF_UNIX); s.connect(sock); f=s.makefile('rw')
def send(o): f.write(json.dumps(o)+"\n"); f.flush()
rd=lambda: json.loads(f.readline())
send({"id":1,"op":"hello","token":open(tf).read().strip(),"client":"it","version":1}); rd()
send({"id":2,"op":"prepare","action":{"kind":"format","device_id":dev,"table":"gpt","parts":["ext4:rest:HELPER"]}})
p=rd(); cid=p["result"]["confirm_id"]; time.sleep(1.5)
send({"id":3,"op":"execute","confirm_id":cid,"acknowledged":True,"typed":dev})
e=rd(); job=e["result"]["job_id"]
while True:
    m=rd()
    if m.get("event")=="job_done": print("done",m["status"],json.dumps(m["result"])[:400]); break
PY
)
echo "$FLOW" | sed 's/^/    /'
check "format via IPC completed" 'echo "$FLOW" | grep -q "^done completed"'
sudo partprobe "$LOOP" 2>/dev/null; sleep 1
check "GPT with an ext4 partition labelled HELPER exists" 'sudo blkid "${LOOP}p1" 2>/dev/null | grep -q "LABEL=\"HELPER\".*ext4\|ext4.*LABEL=\"HELPER\"" || sudo blkid -s LABEL -o value "${LOOP}p1" 2>/dev/null | grep -q HELPER'

echo "--- recovery through the helper"
cp "$TMP/rnd" "$TMP/rec-src.img"; sudo chown "$UIDN" "$TMP/rec-src.img"
python3 - "$TMP/rec-src.img" <<'PY'
import sys
d=bytearray(4<<20); pdf=b"%PDF-1.4\n"+b"x"*6000+b"\n%%EOF\n"
d[512*300:512*300+len(pdf)]=pdf; open(sys.argv[1],"wb").write(d)
PY
SRC='{"kind":"image","path":"'$TMP'/rec-src.img"}'
before=$(sha256sum "$TMP/rec-src.img" | cut -d' ' -f1)
R=$(call '{"op":"recover_scan","source":'"$SRC"',"session":"'$OUT'/s.json"}')
check "scan job completed" 'echo "$R" | grep -q "\"status\":\"completed\""'
R=$(call '{"op":"recover_extract","source":'"$SRC"',"session":"'$OUT'/s.json","dest":"'$OUT'/rec","verify_source":true}')
check "extract reported source unchanged" 'echo "$R" | grep -q "\"source_unchanged\":true"'
check "recovered file exists, owned by the user" '[ -n "$(ls $OUT/rec 2>/dev/null)" ] && [ "$(stat -c %u $OUT/rec)" = "$UIDN" ]'
check "source image byte-identical" '[ "$(sha256sum "$TMP/rec-src.img" | cut -d" " -f1)" = "$before" ]'
R=$(call '{"op":"recover_extract","source":'"$SRC"',"session":"'$OUT'/s.json","dest":"/etc/voidforge-evil"}')
check "destination outside the output root refused" 'echo "$R" | grep -q forbidden && [ ! -e /etc/voidforge-evil ]'
mkdir -p "$TMP/outside"; ln -s "$TMP/outside" "$OUT/lnk"
R=$(call '{"op":"recover_scan","source":'"$SRC"',"session":"'$OUT'/lnk/s.json"}')
check "symlink escape refused" 'echo "$R" | grep -q forbidden && [ ! -e "$TMP/outside/s.json" ]'

echo "--- flooding / oversize"
python3 - "$SOCK" "$TMP/token" "$UIDN" "$GIDN" <<'PY' && ok "helper survives garbage, floods and 1 MiB line" || bad "helper misbehaved under abuse"
import socket,sys,json,os
sock,tf,uid,gid=sys.argv[1:5]; os.setgid(int(gid)); os.setuid(int(uid))
s=socket.socket(socket.AF_UNIX); s.connect(sock); f=s.makefile('rw')
f.write(json.dumps({"id":1,"op":"hello","token":open(tf).read().strip(),"client":"x","version":1})+"\n"); f.flush(); f.readline()
try:
    for i in range(400): f.write('{"id":%d,"op":"ping"}\n'%(i+2)); f.write("\x00garbage\n")
    f.flush()
    f.write('{"id":9,"pad":"'+"a"*1048576+'"}\n'); f.flush()
except (BrokenPipeError, ConnectionResetError):
    pass  # the helper hung up on the abusive client: that is the expected outcome
PY
R=$(call '{"op":"ping"}'); check "helper still answers new connections" 'echo "$R" | grep -q pong'

echo
echo "phase6 linux: $PASS passed, $FAILN failed"
[ "$FAILN" = 0 ]
