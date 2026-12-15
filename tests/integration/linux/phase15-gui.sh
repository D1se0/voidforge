#!/usr/bin/env bash
# Phase 15 (part B) DoD (Linux): the REAL GUI binary under Xvfb. QUIT closes the window AND the privileged helper, also when the window is closed by other means. sudo is a shim (password "secret") that runs the helper as the current user.

set -uo pipefail
U=$(stat -c %u "$HOME"); G=$(stat -c %g "$HOME")
ASUSER=""; [ "$(id -u)" != "$U" ] && ASUSER="sudo -E setpriv --reuid=$U --regid=$G --clear-groups"
cd "$(dirname "$0")/../../.."
PASS=0; FAILN=0; ok(){ PASS=$((PASS+1)); echo "  PASS: $*"; }; bad(){ FAILN=$((FAILN+1)); echo "  FAIL: $*"; }
W=$(mktemp -d -p "${WORKDIR:-$HOME/.voidforge-work}"); sudo chmod 777 "$W"; GP=""; XP=""
cleanup(){ [ -n "$GP" ] && sudo kill $GP 2>/dev/null; [ -n "$XP" ] && kill $XP 2>/dev/null; sudo pkill -f "$W/usr/lib/voidforge/voidforge-helper" 2>/dev/null; sudo pkill -f "$W/usr/bin/voidforge-gui" 2>/dev/null; [ -n "${KEEP:-}" ] || sudo rm -rf "$W"; }
trap cleanup EXIT
mkdir -p "$W/bin" "$W/usr/bin" "$W/usr/lib/voidforge" "$W/home" "$W/rt"
cp app/src-tauri/target/release/voidforge-gui "$W/usr/bin/"; cp target/release/voidforge-helper "$W/usr/lib/voidforge/"
rewrite='args=(); while [ $# -gt 0 ]; do case "$1" in --audit-log) args+=(--audit-log "'$W'/audit.jsonl"); shift 2;; --checkpoint-dir) args+=(--checkpoint-dir "'$W'/ck"); shift 2;; *) args+=("$1"); shift;; esac; done'
cat > "$W/bin/pkexec" <<SH
#!/bin/bash
echo "pkexec \$*" >> "$W/pkexec.log"
h=\$1; shift
$rewrite
exec "\$h" "\${args[@]}"
SH
cat > "$W/bin/sudo" <<SH
#!/bin/bash
# like \`sudo -S -p "" -k -- cmd\`: the password comes from stdin
IFS= read -r pw
echo "sudo \$*" >> "$W/sudo.log"; echo "password_len=\${#pw}" >> "$W/sudo.log"
if [ "\$pw" != "secret" ]; then echo "Sorry, try again." >&2; echo "sudo: 1 incorrect password attempt" >&2; exit 1; fi
while [ "\$1" != "--" ]; do shift; done; shift
h=\$1; shift
$rewrite
exec "\$h" "\${args[@]}" < /dev/null
SH
chmod +x "$W/bin/"*
chmod -R 777 "$W"; sudo chown -R "$U:$G" "$W"
DISP=:$((90 + RANDOM % 9)); Xvfb $DISP -screen 0 1280x800x24 >/dev/null 2>&1 & XP=$!; sleep 2
gui(){ # $1 = PATH prefix
  : > "$W/gui.log"
  if [ -n "$ASUSER" ]; then sudo env -u VOIDFORGE_ALLOW_DESTRUCTIVE HOME=$W/home XDG_RUNTIME_DIR=$W/rt PATH="$1:$PATH" DISPLAY=$DISP setpriv --reuid=$U --regid=$G --clear-groups "$W/usr/bin/voidforge-gui" > "$W/gui.log" 2>&1 &
  else env -u VOIDFORGE_ALLOW_DESTRUCTIVE HOME=$W/home XDG_RUNTIME_DIR=$W/rt PATH="$1:$PATH" DISPLAY=$DISP "$W/usr/bin/voidforge-gui" > "$W/gui.log" 2>&1 & fi
  GP=$!; }
stopgui(){ sudo pkill -f "$W/usr/bin/voidforge-gui" 2>/dev/null; sudo pkill -f "$W/usr/lib/voidforge/voidforge-helper" 2>/dev/null; sleep 1.5; rm -f "$W"/rt/*.sock; }
shot(){ DISPLAY=$DISP import -window root "$W/$1.png" 2>/dev/null; }
key(){ DISPLAY=$DISP xdotool key "$@"; }
click(){ DISPLAY=$DISP xdotool mousemove "$1" "$2" click 1; }
audit_has(){ sudo grep -q "$1" "$W/audit.jsonl" 2>/dev/null; }
DISP=:$((90 + RANDOM % 9)); Xvfb $DISP -screen 0 1280x800x24 >/dev/null 2>&1 & XP=$!; sleep 2
HP="$W/usr/lib/voidforge/voidforge-helper"; GB="$W/usr/bin/voidforge-gui"
gui(){ : > "$W/gui.log"
  if [ -n "$ASUSER" ]; then sudo env -u VOIDFORGE_ALLOW_DESTRUCTIVE HOME=$W/home XDG_RUNTIME_DIR=$W/rt PATH="$1:$PATH" DISPLAY=$DISP setpriv --reuid=$U --regid=$G --clear-groups "$GB" > "$W/gui.log" 2>&1 &
  else env -u VOIDFORGE_ALLOW_DESTRUCTIVE HOME=$W/home XDG_RUNTIME_DIR=$W/rt PATH="$1:$PATH" DISPLAY=$DISP "$GB" > "$W/gui.log" 2>&1 & fi
  GP=$!; }
shot(){ DISPLAY=$DISP import -window root "$W/$1.png" 2>/dev/null; }
key(){ DISPLAY=$DISP xdotool key "$@"; }
click(){ DISPLAY=$DISP xdotool mousemove "$1" "$2" click 1; }
gui_pids(){ pgrep -f "^$GB" | tr '\n' ' '; }
helper_pids(){ pgrep -f "^$HP serve" | tr '\n' ' '; }
wait_gone(){ for _ in $(seq 60); do [ -z "$(gui_pids)" ] && [ -z "$(helper_pids)" ] && return 0; sleep 0.25; done; return 1; }
audit_has(){ sudo grep -q "$1" "$W/audit.jsonl" 2>/dev/null; }
start_and_elevate(){ rm -f "$W/audit.jsonl" "$W/sudo.log"; gui "$W/bin"; sleep 9; click 427 528; sleep 1.5; DISPLAY=$DISP xdotool type --delay 40 "secret"; key Return; sleep 8; }

echo "--- 1. QUIT with nothing running"
start_and_elevate; shot Q1-connected
[ -n "$(gui_pids)" ] && ok "the GUI is up" || bad "GUI did not start: $(tail -3 $W/gui.log)"
[ -n "$(helper_pids)" ] && ok "the privileged helper is running ($(helper_pids))" || bad "helper not started"
click ${QUIT_X:-110} ${QUIT_Y:-745}; sleep 1.2; shot Q2-dialog
key Tab; key Return; shot Q3-after-confirm
if wait_gone; then ok "QUIT closed the window AND the helper: no voidforge process is left"; else bad "still running after QUIT: gui=[$(gui_pids)] helper=[$(helper_pids)]"; fi
audit_has '"method":"shutdown"' && ok "the helper audited an orderly shutdown (not killed)" || bad "no shutdown in the audit log"
ls "$W"/rt/voidforge-helper-*.sock >/dev/null 2>&1 && bad "the helper socket was left behind" || ok "the helper socket was removed"
sudo rm -f "$W/audit.jsonl"

echo "--- 2. the window's own close button (WM_DELETE_WINDOW, what a window manager sends on clicking the X)"
cat > "$W/close-window.py" <<'PY'
import sys
from Xlib import X, display, protocol
d = display.Display(sys.argv[1]); best = None
def walk(w):
    yield w
    for c in w.query_tree().children: yield from walk(c)
for w in walk(d.screen().root):
    try: name = w.get_wm_name()
    except Exception: continue
    if name and "VoidForge" in str(name):
        g = w.get_geometry()
        if best is None or g.width * g.height > best[0]: best = (g.width * g.height, w)
if best is None: sys.exit("no VoidForge window")
w = best[1]
ev = protocol.event.ClientMessage(window=w, client_type=d.intern_atom("WM_PROTOCOLS"), data=(32, [d.intern_atom("WM_DELETE_WINDOW"), X.CurrentTime, 0, 0, 0]))
w.send_event(ev, event_mask=0); d.flush(); d.sync()
PY
start_and_elevate
[ -n "$(helper_pids)" ] && ok "helper running before the window is closed" || bad "helper not started"
python3 "$W/close-window.py" "$DISP" && ok "close request sent to the window" || bad "could not find the window"
if wait_gone; then ok "closing the window also stopped the helper: nothing left running"; else bad "still running after closing the window: gui=[$(gui_pids)] helper=[$(helper_pids)]"; fi
audit_has '"method":"shutdown"' && ok "orderly shutdown audited" || bad "no shutdown in the audit log"
sudo rm -f "$W/audit.jsonl"

echo "(screenshots in $W if KEEP=1)"
mkdir -p docs/screenshots; cp "$W/Q2-dialog.png" docs/screenshots/29-linux-quit-dialog.png 2>/dev/null
echo "phase15 linux (GUI): $PASS passed, $FAILN failed"; [ "$FAILN" = 0 ]
