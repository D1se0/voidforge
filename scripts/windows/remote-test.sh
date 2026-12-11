#!/usr/bin/env bash
# Copies the Windows build to the VM, runs a command remotely and prints the output.
# Credentials come from .env (WIN_VM_HOST/USER/PASS); never printed.
# Usage: remote-test.sh [voidforge args...]   (default: list --json)
set -euo pipefail
cd "$(dirname "$0")/../.."
set -a; . ./.env; set +a; export SSHPASS=$WIN_VM_PASS
EXE=target/x86_64-pc-windows-gnu/release/voidforge.exe
OPTS=(-o PreferredAuthentications=password -o PubkeyAuthentication=no -o StrictHostKeyChecking=accept-new)
sshpass -e ssh "${OPTS[@]}" "$WIN_VM_USER@$WIN_VM_HOST" 'powershell -NoProfile -Command "New-Item -ItemType Directory -Force C:\voidforge | Out-Null"'
sshpass -e scp "${OPTS[@]}" "$EXE" "$WIN_VM_USER@$WIN_VM_HOST:C:/voidforge/voidforge.exe"
ARGS=${*:-list --json}
sshpass -e ssh "${OPTS[@]}" "$WIN_VM_USER@$WIN_VM_HOST" "C:\\voidforge\\voidforge.exe $ARGS"
