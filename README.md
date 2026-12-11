# VoidForge

Secure disk wipe, format/partition and data recovery for Linux and Windows. Safe by default: dry-run unless explicitly enabled,
system disks are always refused, every destructive step needs a multi-step confirmation and is written to a hash-chained audit log.

* `voidforge` — CLI (wipe, format, image, recover …)
* `voidforge-helper` — privileged helper (the only component that touches disks); the GUI talks to it over a local socket
* `voidforge-gui` — Tauri 2 desktop app (unprivileged)

See `USER_GUIDE.md`, `SECURITY.md`, `RECOVERY.md`, `GUI.md`, `TEST_REPORT.md`, `PROGRESS.md`. Licence: MIT.

## Install
* Debian/Ubuntu: `sudo apt install ./VoidForge_1.0.0_amd64.deb` (installs the polkit policy; the GUI asks for your password when it starts the helper)
* Windows: run the installer (per-machine; the GUI asks for UAC elevation when it starts the helper)

Real (destructive) mode is opt-in: start the app with `VOIDFORGE_ALLOW_DESTRUCTIVE=1`. Without it everything is a dry-run.
