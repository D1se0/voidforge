#!/usr/bin/env bash
# Stages the Linux package payload into the directory given as $1 (shared by the .deb and .rpm builders).
set -euo pipefail
cd "$(dirname "$0")/../.."
R=${1:?usage: stage.sh <dir>}
GUI=app/src-tauri/target/release/voidforge-gui
for f in $GUI target/release/voidforge target/release/voidforge-helper; do [ -x "$f" ] || { echo "missing $f" >&2; exit 1; }; done
install -Dm755 $GUI "$R/usr/bin/voidforge-gui"
install -Dm755 target/release/voidforge "$R/usr/bin/voidforge"
install -Dm755 target/release/voidforge-helper "$R/usr/lib/voidforge/voidforge-helper"
install -Dm644 packaging/linux/dev.voidforge.helper.policy "$R/usr/share/polkit-1/actions/dev.voidforge.helper.policy"
install -Dm644 packaging/linux/voidforge.desktop "$R/usr/share/applications/voidforge.desktop"
install -Dm644 app/src-tauri/icons/icon.png "$R/usr/share/icons/hicolor/256x256/apps/voidforge.png"
for d in README.md USER_GUIDE.md SECURITY.md RECOVERY.md TEST_REPORT.md; do
  [ -f "$d" ] && install -Dm644 "$d" "$R/usr/share/doc/voidforge/$d" || install -Dm644 "docs/$d" "$R/usr/share/doc/voidforge/$d"
done
install -Dm644 packaging/signing/voidforge-archive-keyring.gpg "$R/usr/share/keyrings/voidforge-archive-keyring.gpg" 2>/dev/null || true
