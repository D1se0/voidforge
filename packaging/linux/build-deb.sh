#!/usr/bin/env bash
# Builds dist/voidforge_<ver>_amd64.deb from the release binaries (run after building them; see PACKAGING.md).
set -euo pipefail
cd "$(dirname "$0")/../.."
VER=${VER:-1.2.1}
R=$PWD/dist/stage-deb; rm -rf "$R"; mkdir -p "$R"; trap 'rm -rf "$R"' EXIT
packaging/linux/stage.sh "$R"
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
Recommends: smartmontools, nvme-cli
Suggests: hdparm
Homepage: https://github.com/D1se0/voidforge
Maintainer: D1se0 <164921056+D1se0@users.noreply.github.com>
Description: Secure disk wipe, format and data recovery
 Safe by default (dry-run), system disks always refused, multi-step confirmation,
 hash-chained audit log. GUI is unprivileged; a polkit/sudo-elevated helper touches disks.
 Includes disk-type detection (HDD/SSD/NVMe), SMART health and a visual recovery explorer.
C
mkdir -p dist
dpkg-deb --root-owner-group -Zxz --build "$R" "dist/voidforge_${VER}_amd64.deb" >/dev/null
echo "dist/voidforge_${VER}_amd64.deb"
