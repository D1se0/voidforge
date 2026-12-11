#!/usr/bin/env bash
# Builds dist/voidforge_<ver>_amd64.deb from the release binaries (run after building them; see PACKAGING.md).
set -euo pipefail
cd "$(dirname "$0")/../.."
VER=${VER:-1.0.0}
GUI=app/src-tauri/target/release/voidforge-gui
for f in $GUI target/release/voidforge target/release/voidforge-helper; do [ -x "$f" ] || { echo "missing $f"; exit 1; }; done
R=$PWD/dist/stage; sudo rm -rf "$R" 2>/dev/null; rm -rf "$R"; mkdir -p "$R"; trap 'rm -rf "$R"' EXIT
install -Dm755 $GUI "$R/usr/bin/voidforge-gui"
install -Dm755 target/release/voidforge "$R/usr/bin/voidforge"
install -Dm755 target/release/voidforge-helper "$R/usr/lib/voidforge/voidforge-helper"
install -Dm644 packaging/linux/dev.voidforge.helper.policy "$R/usr/share/polkit-1/actions/dev.voidforge.helper.policy"
install -Dm644 packaging/linux/voidforge.desktop "$R/usr/share/applications/voidforge.desktop"
install -Dm644 app/src-tauri/icons/icon.png "$R/usr/share/icons/hicolor/256x256/apps/voidforge.png"
for d in README.md USER_GUIDE.md SECURITY.md RECOVERY.md TEST_REPORT.md; do install -Dm644 $d "$R/usr/share/doc/voidforge/$d"; done
SIZE=$(du -sk "$R" | cut -f1)
mkdir -p "$R/DEBIAN"
cat > "$R/DEBIAN/control" <<C
Package: voidforge
Version: $VER
Section: utils
Priority: optional
Architecture: amd64
Installed-Size: $SIZE
Depends: libwebkit2gtk-4.1-0, libgtk-3-0, policykit-1 | polkitd, pkexec | policykit-1
Maintainer: VoidForge <noreply@localhost>
Description: Secure disk wipe, format and data recovery
 Safe by default (dry-run), system disks always refused, multi-step confirmation,
 hash-chained audit log. GUI is unprivileged; a polkit-elevated helper touches disks.
C
mkdir -p dist
dpkg-deb --root-owner-group -Zxz --build "$R" "dist/voidforge_${VER}_amd64.deb" >/dev/null
echo "dist/voidforge_${VER}_amd64.deb"
