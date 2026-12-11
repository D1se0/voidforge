#!/usr/bin/env bash
# Phase 8: the Tauri GUI (cross-compiled) + helper on the Windows VM, in the interactive desktop session; screenshot proves it renders.
set -uo pipefail
cd "$(dirname "$0")/../../.."
set -a; . ./.env; set +a; export SSHPASS=$WIN_VM_PASS
OPTS=(-o PreferredAuthentications=password -o PubkeyAuthentication=no -o StrictHostKeyChecking=accept-new)
R() { sshpass -e ssh "${OPTS[@]}" "$WIN_VM_USER@$WIN_VM_HOST" "$1"; }
SCP() { sshpass -e scp "${OPTS[@]}" "$@"; }
SCP target/x86_64-pc-windows-gnu/release/voidforge-helper.exe "$WIN_VM_USER@$WIN_VM_HOST:C:/voidforge/voidforge-helper.exe"
SCP app/src-tauri/target/x86_64-pc-windows-gnu/release/voidforge-gui.exe scripts/windows/gui-session.ps1 app/src-tauri/target/x86_64-pc-windows-gnu/release/WebView2Loader.dll "$WIN_VM_USER@$WIN_VM_HOST:C:/voidforge/"
R 'del C:\voidforge\gui.done C:\voidforge\gui.png 2>nul & schtasks /Create /TN vfgui /SC ONCE /ST 00:00 /IT /F /RL LIMITED /TR "powershell -NoProfile -ExecutionPolicy Bypass -File C:\voidforge\gui-session.ps1" && schtasks /Run /TN vfgui' | tr -d '\r' | tail -2
for i in $(seq 1 40); do R 'if exist C:\voidforge\gui.done (echo DONE)' | grep -q DONE && break; sleep 2; done
SCP "$WIN_VM_USER@$WIN_VM_HOST:C:/voidforge/gui.png" docs/screenshots/12-windows-gui-real-helper.png 2>/dev/null
R 'schtasks /Delete /TN vfgui /F' >/dev/null 2>&1
[ -s docs/screenshots/12-windows-gui-real-helper.png ] && echo "PASS: screenshot captured from the VM desktop" || { echo "FAIL: no screenshot"; exit 1; }
