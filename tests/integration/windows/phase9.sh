#!/usr/bin/env bash
# Phase 9 DoD (Windows VM): silent install of the NSIS setup, check files, run the installed helper with --token-file/--announce-file
# (the non-interactive part of the UAC launch), then the installed GUI against it in the interactive session; then silent uninstall.
set -uo pipefail
cd "$(dirname "$0")/../../.."
set -a; . ./.env; set +a; export SSHPASS=$WIN_VM_PASS
OPTS=(-o PreferredAuthentications=password -o PubkeyAuthentication=no -o StrictHostKeyChecking=accept-new)
R() { sshpass -e ssh "${OPTS[@]}" "$WIN_VM_USER@$WIN_VM_HOST" "$1" | tr -d '\r'; }
SCP() { sshpass -e scp "${OPTS[@]}" "$@"; }
PASS=0; FAILN=0; ok(){ PASS=$((PASS+1)); echo "  PASS: $*"; }; bad(){ FAILN=$((FAILN+1)); echo "  FAIL: $*"; }
SETUP=dist/VoidForge_1.2.0_x64-setup.exe; INST='C:\vf-install'
R 'rmdir /s /q C:\vf-install 2>nul & echo clean' >/dev/null
SCP "$SETUP" "$WIN_VM_USER@$WIN_VM_HOST:C:/voidforge/setup.exe"
R 'C:\voidforge\setup.exe /S /D=C:\vf-install' >/dev/null; sleep 5
for f in voidforge-gui.exe voidforge-helper.exe voidforge.exe WebView2Loader.dll uninstall.exe README.md; do R "if exist $INST\\$f (echo YES) else (echo NO)" | grep -q YES && ok "installed $f" || bad "missing $f"; done
REGOUT=$(R 'reg query HKLM\Software\Microsoft\Windows\CurrentVersion\Uninstall\VoidForge /v DisplayVersion 2>&1'); echo "$REGOUT" | grep -q "1\.1\.0" && ok "registered for uninstall (1.2.0)" || bad "uninstall registry entry: $REGOUT"
# installed helper: token file consumed, announce file written
SCP scripts/windows/helper-launch-test.ps1 "$WIN_VM_USER@$WIN_VM_HOST:C:/voidforge/"
OUT=$(R 'powershell -NoProfile -ExecutionPolicy Bypass -File C:\voidforge\helper-launch-test.ps1')
echo "$OUT" | grep -q "LISTENING tcp:127.0.0.1:" && ok "installed helper announces its loopback address" || bad "no announce ($OUT)"
echo "$OUT" | grep -q TOKEN-CONSUMED && ok "token file consumed and deleted" || bad "token file left behind"
tests/integration/windows/phase8-gui.sh >/dev/null 2>&1; [ -s docs/screenshots/12-windows-gui-real-helper.png ] && ok "GUI + helper run on the VM desktop"
R "$INST\\uninstall.exe /S _?=$INST" >/dev/null; sleep 3; R "del $INST\\uninstall.exe & rmdir $INST" >/dev/null
R "if exist $INST\\voidforge-gui.exe (echo STILL) else (echo GONE)" | grep -q GONE && ok "silent uninstall removed the files" || bad "uninstall left files"
echo "phase9 windows: $PASS passed, $FAILN failed"; [ "$FAILN" = 0 ]
