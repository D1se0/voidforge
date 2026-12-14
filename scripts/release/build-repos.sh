#!/usr/bin/env bash
# Signs the Linux packages and builds the apt + yum/dnf repositories from dist/*.deb and dist/*.rpm.
# env: GNUPGHOME (key with no passphrase). Output: dist/repo/{apt,rpm}, key files, dist/voidforge-repo-meta.tar.gz
# (the tarball has the signed metadata only; the large .deb/.rpm files are re-attached from the release by the Pages job).
set -euo pipefail
cd "$(dirname "$0")/../.."
VER=${VER:?}
export GNUPGHOME=${GNUPGHOME:-$HOME/.gnupg}
FPR=$(gpg --list-keys --with-colons | awk -F: '/^fpr/{print $10; exit}')
GPG="gpg --batch --yes --pinentry-mode loopback --passphrase ''"
D=dist; R=$D/repo; rm -rf "$R"; mkdir -p "$R/apt/pool/main/v/voidforge" "$R/rpm/x86_64"
DEB=$D/voidforge_${VER}_amd64.deb; RPM=$D/voidforge-${VER}-1.x86_64.rpm
# --- .rpm: embed the signature (header+payload digest signed)
rpmsign --define "_gpg_name $FPR" --define "_gpg_path $GNUPGHOME" --define "__gpg $(command -v gpg)" --addsign "$RPM" >/dev/null
# --- .deb: detached signature next to the file
$GPG --armor --detach-sign -o "$DEB.asc" "$DEB"
cp "$DEB" "$R/apt/pool/main/v/voidforge/"; cp "$DEB.asc" "$R/apt/pool/main/v/voidforge/"
cp "$RPM" "$R/rpm/x86_64/"
# --- apt repository (suite "stable", component "main")
A=$R/apt; B=$A/dists/stable/main/binary-amd64; mkdir -p "$B"
(cd "$A" && dpkg-scanpackages --arch amd64 pool/ /dev/null > "dists/stable/main/binary-amd64/Packages" 2>/dev/null)
gzip -9n -k -f "$B/Packages"
python3 - "$A/dists/stable" <<'PY'
import hashlib, os, sys, time, email.utils
root = sys.argv[1]
files = ["main/binary-amd64/Packages", "main/binary-amd64/Packages.gz"]
out = ["Origin: VoidForge", "Label: VoidForge", "Suite: stable", "Codename: stable", "Architectures: amd64", "Components: main",
       "Description: VoidForge secure wipe / format / recovery", "Date: " + email.utils.formatdate(usegmt=True)]
for algo, name in (("md5", "MD5Sum"), ("sha256", "SHA256")):
    out.append(name + ":")
    for f in files:
        b = open(os.path.join(root, f), "rb").read()
        out.append(" %s %16d %s" % (hashlib.new(algo, b).hexdigest(), len(b), f))
open(os.path.join(root, "Release"), "w").write("\n".join(out) + "\n")
PY
$GPG --clearsign -o "$A/dists/stable/InRelease" "$A/dists/stable/Release"
$GPG --armor --detach-sign -o "$A/dists/stable/Release.gpg" "$A/dists/stable/Release"
# --- yum/dnf repository
createrepo_c --quiet --general-compress-type gz "$R/rpm"
$GPG --armor --detach-sign -o "$R/rpm/repodata/repomd.xml.asc" "$R/rpm/repodata/repomd.xml"
# --- keys + client configuration
cp packaging/signing/voidforge.asc packaging/signing/voidforge-archive-keyring.gpg packaging/signing/voidforge-codesign.cer "$R/"
cat > "$R/voidforge.repo" <<'T'
[voidforge]
name=VoidForge
baseurl=https://d1se0.github.io/voidforge/rpm/
enabled=1
gpgcheck=1
repo_gpgcheck=1
gpgkey=https://d1se0.github.io/voidforge/voidforge.asc
T
cat > "$R/voidforge.sources" <<'T'
Types: deb
URIs: https://d1se0.github.io/voidforge/apt
Suites: stable
Components: main
Architectures: amd64
Signed-By: /usr/share/keyrings/voidforge-archive-keyring.gpg
T
# --- checksums of every release asset, signed
(cd "$D" && sha256sum $(ls *.deb *.rpm *.exe 2>/dev/null) > SHA256SUMS && cat SHA256SUMS)
$GPG --armor --detach-sign -o "$D/SHA256SUMS.asc" "$D/SHA256SUMS"
tar -C "$R" --exclude='*.deb' --exclude='*.rpm' -czf "$D/voidforge-repo-meta.tar.gz" .
echo "repo built in $R"
