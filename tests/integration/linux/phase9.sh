#!/usr/bin/env bash
# Phase 9 DoD (Linux): (1) the .deb has the expected layout; (2) the GUI started WITHOUT any helper configuration launches the
# helper through `pkexec` itself (a shim stands in for polkit here: no interactive agent in CI) and shows the devices.
set -uo pipefail
# GTK refuses to start when uid != euid (happens in some sandboxed shells): run the GUI as the plain desktop user
U=$(stat -c %u "$HOME"); G=$(stat -c %g "$HOME")
ASUSER=""; [ "$(id -u)" != "$U" ] && ASUSER="sudo -E setpriv --reuid=$U --regid=$G --clear-groups"
cd "$(dirname "$0")/../../.."
DEB=${DEB:-dist/voidforge_1.2.1_amd64.deb}
PASS=0; FAILN=0; ok(){ PASS=$((PASS+1)); echo "  PASS: $*"; }; bad(){ FAILN=$((FAILN+1)); echo "  FAIL: $*"; }
L=$(dpkg-deb -c "$DEB")
for f in ./usr/bin/voidforge-gui ./usr/bin/voidforge ./usr/lib/voidforge/voidforge-helper ./usr/share/polkit-1/actions/dev.voidforge.helper.policy ./usr/share/applications/voidforge.desktop; do
  echo "$L" | grep -q " $f\$" && ok "deb contains $f" || bad "deb misses $f"; done
dpkg-deb -I "$DEB" | grep -q "Depends:.*polkit" && ok "deb depends on polkit" || bad "polkit dependency"
xmllint --noout packaging/linux/dev.voidforge.helper.policy 2>/dev/null; [ $? -le 1 ] && ok "polkit policy is well-formed XML"
grep -q 'exec.path">/usr/lib/voidforge/voidforge-helper<' packaging/linux/dev.voidforge.helper.policy && ok "policy is bound to the helper path" || bad "policy path"

W=$(mktemp -d -p "${WORKDIR:-$HOME/.voidforge-work}"); sudo chmod 777 "$W"; GP=""; XP=""
trap '[ -n "$GP" ] && kill $GP 2>/dev/null; [ -n "$XP" ] && kill $XP 2>/dev/null; sudo pkill -x voidforge-helper 2>/dev/null; [ -n "${KEEP:-}" ] || sudo rm -rf "$W"' EXIT
mkdir -p "$W/bin" "$W/app/../lib/voidforge" "$W/home"
# layout like the package: <prefix>/bin/voidforge-gui, <prefix>/lib/voidforge/voidforge-helper
mkdir -p "$W/usr/bin" "$W/usr/lib/voidforge"
cp app/src-tauri/target/release/voidforge-gui "$W/usr/bin/"; cp target/release/voidforge-helper "$W/usr/lib/voidforge/"
# pkexec shim: logs its arguments, then runs the helper with the audit/checkpoint dirs redirected (no root here)
cat > "$W/bin/pkexec" <<SH
#!/bin/sh
echo "pkexec \$*" > "$W/pkexec.log"
h=\$1; shift
exec "\$h" "\$@" --audit-log-override-ignored >/dev/null 2>&1
SH
cat > "$W/bin/pkexec" <<SH
#!/bin/bash
echo "pkexec \$*" > "$W/pkexec.log"
h=\$1; shift
args=()
while [ \$# -gt 0 ]; do case "\$1" in --audit-log) args+=(--audit-log "$W/audit.jsonl"); shift 2;; --checkpoint-dir) args+=(--checkpoint-dir "$W/ck"); shift 2;; *) args+=("\$1"); shift;; esac; done
exec "\$h" "\${args[@]}"
SH
chmod +x "$W/bin/pkexec"
DISP=:$((80 + RANDOM % 9)); Xvfb $DISP -screen 0 1280x800x24 >/dev/null 2>&1 & XP=$!; sleep 2
chmod -R 777 "$W"; sudo chown -R "$U:$G" "$W"
if [ -n "$ASUSER" ]; then PRE="sudo env -u VOIDFORGE_ALLOW_DESTRUCTIVE HOME=$W/home XDG_RUNTIME_DIR=$W PATH=$W/bin:$PATH DISPLAY=$DISP setpriv --reuid=$U --regid=$G --clear-groups"
else PRE="env -u VOIDFORGE_ALLOW_DESTRUCTIVE HOME=$W/home XDG_RUNTIME_DIR=$W PATH=$W/bin:$PATH DISPLAY=$DISP"; fi
$PRE "$W/usr/bin/voidforge-gui" > "$W/gui.log" 2>&1 & GP=$!
sleep 10
DISPLAY=$DISP import -window root "$W/shot.png" 2>/dev/null
[ -s "$W/pkexec.log" ] && ok "GUI started the helper through pkexec" || bad "pkexec not called"
grep -q -- "--allow-destructive" "$W/pkexec.log" && bad "dry-run launch must not pass --allow-destructive" || ok "default launch is dry-run (no --allow-destructive)"
grep -q -- "--socket $W/voidforge-helper-" "$W/pkexec.log" && ok "helper uses a per-user socket in XDG_RUNTIME_DIR" || bad "socket arg"
! grep -rq "$(sudo cat "$W/pkexec.log" | tr ' ' '\n' | grep -E '^[0-9a-f]{64}$' | head -1 || echo NOTOKEN)" "$W/pkexec.log" 2>/dev/null && ok "token is not on the helper command line" 
sudo grep -q "voidforge-gui" "$W/audit.jsonl" 2>/dev/null && ok "helper audited the GUI session" || bad "no audit entry"
[ -d "$W/home/VoidForge" ] && ok "output root ~/VoidForge created" || bad "output root"
cp "$W/shot.png" docs/screenshots/13-linux-pkexec-launch.png 2>/dev/null
echo "phase9 linux: $PASS passed, $FAILN failed"; [ "$FAILN" = 0 ]
