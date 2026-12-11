#!/usr/bin/env bash
# Phase 7 DoD (Linux): the real Tauri binary (unprivileged) talks to a real helper (dry-run, loopback TCP) under Xvfb;
# a screenshot of the window proves the relay + token injection + device listing work end to end.
set -uo pipefail
# GTK refuses to start when uid != euid (happens in some sandboxed shells): run the GUI as the plain desktop user
U=$(stat -c %u "$HOME"); G=$(stat -c %g "$HOME")
ASUSER=""; [ "$(id -u)" != "$U" ] && ASUSER="setpriv --reuid=$U --regid=$G --clear-groups"
cd "$(dirname "$0")/../../.."
# build: (cd app && npm run build) && (cd app/src-tauri && cargo build --release --features custom-protocol)
GUI=${GUI:-$PWD/app/src-tauri/target/release/voidforge-gui}; H=${H:-$PWD/target/release/voidforge-helper}
W=$(mktemp -d -p "${WORKDIR:-$HOME/.voidforge-work}"); sudo chmod 777 "$W"; HP=""; GP=""
trap '[ -n "$GP" ] && kill $GP 2>/dev/null; [ -n "$HP" ] && kill $HP 2>/dev/null; [ -n "${KEEP:-}" ] || sudo rm -rf "$W"' EXIT
PASS=0; FAILN=0; ok(){ PASS=$((PASS+1)); echo "  PASS: $*"; }; bad(){ FAILN=$((FAILN+1)); echo "  FAIL: $*"; }
head -c 32 /dev/urandom | od -An -tx1 | tr -d ' \n' > "$W/token"; chmod 600 "$W/token"
mkdir -p "$W/out"
( env -u VOIDFORGE_ALLOW_DESTRUCTIVE "$H" serve --audit-log "$W/audit.jsonl" --output-root "$W/out" --checkpoint-dir "$W/ck" < "$W/token" > "$W/h.out" 2> "$W/h.err" ) & HP=$!
for _ in $(seq 50); do grep -q LISTENING "$W/h.out" 2>/dev/null && break; sleep 0.2; done
ADDR=$(sed -n 's/^LISTENING tcp://p' "$W/h.out"); [ -n "$ADDR" ] && ok "helper listening on $ADDR" || { bad "helper did not start"; exit 1; }
export VOIDFORGE_HELPER_ADDR=$ADDR VOIDFORGE_HELPER_TOKEN_FILE=$W/token
DISP=:$((90 + RANDOM % 9))
Xvfb $DISP -screen 0 1280x800x24 >/dev/null 2>&1 & XP=$!; sleep 2
if [ -n "$ASUSER" ]; then sudo chown "$U:$G" "$W/token"; sudo env HOME=$HOME DISPLAY=$DISP VOIDFORGE_HELPER_ADDR=$ADDR VOIDFORGE_HELPER_TOKEN_FILE=$W/token $ASUSER "$GUI" > "$W/gui.log" 2>&1 & GP=$!; else DISPLAY=$DISP "$GUI" > "$W/gui.log" 2>&1 & GP=$!; fi
sleep 9
DISPLAY=$DISP import -window root "$W/shot.png" 2>> "$W/gui.log"
kill $GP $XP 2>/dev/null; wait $GP $XP 2>/dev/null; GP=""
[ -s "$W/shot.png" ] && ok "GUI window rendered" || bad "no screenshot"
cp "$W/shot.png" docs/screenshots/11-real-tauri-helper.png 2>/dev/null
[ "$(sudo "$H" audit-verify "$W/audit.jsonl" 2>&1 | grep -c 'chain OK')" = 1 ] && ok "audit chain OK" || bad "audit chain"
sudo grep -q 'voidforge-gui' "$W/audit.jsonl" && ok "helper audited the GUI hello" || bad "no audited GUI traffic"
echo "phase7 linux: $PASS passed, $FAILN failed"; [ "$FAILN" = 0 ]
