# Packaging (phase 9)

| Artifact | How | Notes |
|---|---|---|
| `dist/voidforge_1.0.0_amd64.deb` | `packaging/linux/build-deb.sh` | GUI `/usr/bin/voidforge-gui`, CLI `/usr/bin/voidforge`, helper `/usr/lib/voidforge/voidforge-helper`, polkit policy bound to the helper path, desktop entry, docs. Depends on polkit + webkit2gtk 4.1. |
| `dist/VoidForge_1.0.0_x64-setup.exe` | `makensis packaging/windows/voidforge.nsi` (cross-built on Linux) | Per-machine install; GUI + helper + CLI + `WebView2Loader.dll`; start-menu shortcut; uninstaller keeps the audit logs. Needs the WebView2 runtime (present on Windows 11). |

Build order: `cargo build --release -p voidforge-cli -p voidforge-helper`; `(cd app && npm run build) && (cd app/src-tauri && cargo build --release --features custom-protocol)`;
for Windows add `--target x86_64-pc-windows-gnu` to those cargo commands. Checksums: `dist/SHA256SUMS`.

## Helper elevation
The GUI (always unprivileged; it refuses to run as root) starts the helper itself: `pkexec /usr/lib/voidforge/voidforge-helper serve …`
on Linux (token on stdin, Unix socket in `$XDG_RUNTIME_DIR`), UAC `Start-Process -Verb RunAs` on Windows (token in a file in the user profile,
consumed and deleted by the helper; loopback TCP address announced through a file). Real mode only if the GUI itself was started
with `VOIDFORGE_ALLOW_DESTRUCTIVE=1` (the helper is then started with `--allow-destructive`); otherwise dry-run.

## Not done / honest limits
* **AppImage and MSI were not produced.** The Tauri bundler CLI panics in this environment (cannot resolve its target dir), so `.deb` and NSIS are built
  by our own scripts. An AppImage cannot run the helper through pkexec anyway (polkit needs a fixed installed path), so the `.deb`/installer is the supported route.
* The installers are **unsigned** (SmartScreen / package-signature warnings are expected).
* The real pkexec / UAC *prompt* was not exercised (no interactive agent / secure desktop): Linux uses a pkexec shim in the test, Windows tests the
  helper's token-file/announce-file launch and the GUI separately.
* The `.deb` was inspected and its contents launched from an extracted tree; it was not installed on the dev host.
