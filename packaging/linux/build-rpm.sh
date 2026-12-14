#!/usr/bin/env bash
# Builds dist/voidforge-<ver>-1.x86_64.rpm from the same staged payload as the .deb (needs rpmbuild).
set -euo pipefail
cd "$(dirname "$0")/../.."
VER=${VER:-1.2.0}
S=$PWD/dist/stage-rpm; T=$PWD/dist/rpmtop; rm -rf "$S" "$T"; mkdir -p "$S" "$T"/{BUILD,RPMS,SOURCES,SPECS,SRPMS,br}; chmod 777 "$T/br" 2>/dev/null || true; trap 'rm -rf "$S" "$T"' EXIT
packaging/linux/stage.sh "$S"
rpmbuild -bb packaging/linux/voidforge.spec --buildroot "$T/br" --define "ver $VER" --define "stage $S" --define "_topdir $T" \
  --define "_binary_payload w19.xzdio" --define "_buildhost voidforge" --define "source_date_epoch_from_changelog 1" >/dev/null
mkdir -p dist; cp "$T"/RPMS/x86_64/*.rpm dist/
ls dist/voidforge-${VER}-1.x86_64.rpm
