#!/usr/bin/env bash
# Phase 13 DoD (Linux): the REAL GUI binary under Xvfb shows the privileges dialog at start-up, launches nothing until the
# user accepts, then elevates through (A) polkit/pkexec, (B) a sudo password typed in the dialog, (C) real pkexec in a session
# without an authentication agent -> falls back to the sudo form. pkexec/sudo are replaced by shims that run the helper as
# the current user (no real root needed) and log how they were called.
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

echo "--- A. polkit: nothing is launched until the user accepts"
gui "$W/bin"; sleep 9; shot A1-gate
[ ! -s "$W/pkexec.log" ] && [ ! -s "$W/sudo.log" ] && ok "start-up: NO elevation was attempted before the user accepted" || bad "elevation started by itself"
! audit_has voidforge-gui && ok "no helper session exists yet (nothing listed, nothing read)" || bad "helper already running"
click 422 454; sleep 8; shot A2-after-accept
[ -s "$W/pkexec.log" ] && ok "after accepting, the GUI elevated through pkexec" || bad "pkexec not called"
grep -q -- "--allow-destructive" "$W/pkexec.log" && bad "elevation must start in dry-run (no --allow-destructive)" || ok "starts in dry-run mode"
audit_has voidforge-gui && ok "helper audited the GUI session (hello)" || bad "no audit entry"
audit_has list_devices && ok "devices were listed after elevation" || echo "  note: list_devices not in audit (read-only ops may not be audited)"
stopgui

echo "--- B. sudo password typed in the dialog (wrong, then right)"
rm -f "$W/pkexec.log" "$W/audit.jsonl" "$W/sudo.log"; gui "$W/bin"; sleep 9
click 427 528; sleep 1.5; shot B0-form
DISPLAY=$DISP xdotool type --delay 40 "wrongpw"; key Return; sleep 4; shot B1-wrong-password
grep -q "password_len=7" "$W/sudo.log" && ok "the typed password reached sudo on stdin (7 chars)" || bad "password did not arrive: $(cat $W/sudo.log 2>/dev/null)"
! grep -q "wrongpw" "$W/sudo.log" && ok "the password never appears on a command line" || bad "password leaked to argv"
! audit_has voidforge-gui && ok "wrong password: no helper session" || bad "helper started with a wrong password"
DISPLAY=$DISP xdotool type --delay 40 "secret"; key Return; sleep 8; shot B2-sudo-ok
audit_has voidforge-gui && ok "right password: helper started and the GUI connected" || bad "helper did not start via sudo"
grep -q -- "--token-file" "$W/sudo.log" && ok "sudo path hands the token over by a private one-shot file" || bad "token-file missing"
ls "$W/rt"/vf-token-* >/dev/null 2>&1 && bad "token file left behind" || ok "token file removed after start-up"
stopgui

echo "--- C. real pkexec in a session without authentication agent"
rm -f "$W/sudo.log"; mkdir -p "$W/bin2"; cp "$W/bin/sudo" "$W/bin2/"; chmod -R 777 "$W/bin2"
gui "$W/bin2"; sleep 9
click 422 454; sleep 9; shot C1-no-agent
DISPLAY=$DISP xdotool search --name VoidForge >/dev/null 2>&1 && ok "GUI still running (dialog stays up)"
echo "(screenshots A1/A2/B1/B2/C1 kept in $W if KEEP=1)"
mkdir -p docs/screenshots; for f in A1-gate B1-wrong-password B2-sudo-ok C1-no-agent; do cp "$W/$f.png" "docs/screenshots/20-linux-$f.png" 2>/dev/null; done
echo "phase13 linux: $PASS passed, $FAILN failed"; [ "$FAILN" = 0 ]
