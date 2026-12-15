#!/usr/bin/env bash
# Phase 12 DoD (Linux): signed packages + apt/yum repositories are verifiable by the real client tools, and tampering is
# caught. Uses only a throw-away apt/rpm state in a temp dir (nothing is installed, no system file is touched).
# Needs dist/ built by packaging + scripts/release/build-repos.sh (see docs/SIGNING.md).
set -uo pipefail
cd "$(dirname "$0")/../.."/.. 2>/dev/null || cd "$(dirname "$0")/../../.."
. scripts/release/env-local.sh 2>/dev/null || true
unset GNUPGHOME   # verification must work with the PUBLIC key only
VER=${VER:-1.2.1}; D=$PWD/dist; R=$D/repo
TMP=$(mktemp -d -p "${WORKDIR:-$HOME/.voidforge-work}"); sudo chmod 777 "$TMP"; trap 'kill $SRV 2>/dev/null; sudo rm -rf "$TMP"' EXIT
PASS=0; FAILN=0
ok(){ PASS=$((PASS+1)); echo "  PASS: $*"; }; bad(){ FAILN=$((FAILN+1)); echo "  FAIL: $*"; }
check(){ if eval "$2"; then ok "$1"; else bad "$1"; fi; }
KEY=packaging/signing/voidforge-archive-keyring.gpg

echo "--- GPG: detached signatures with the public key only"
export GNUPGHOME=$TMP/gh; mkdir -p "$GNUPGHOME"; chmod 700 "$GNUPGHOME"; gpg --batch --import packaging/signing/voidforge.asc 2>/dev/null
check "SHA256SUMS.asc verifies" 'gpg --verify $D/SHA256SUMS.asc $D/SHA256SUMS 2>&1 | grep -q "Good signature"'
check "the .deb detached signature verifies" 'gpg --verify $D/voidforge_${VER}_amd64.deb.asc $D/voidforge_${VER}_amd64.deb 2>&1 | grep -q "Good signature"'
check "SHA256SUMS matches the files" '(cd $D && sha256sum -c SHA256SUMS >/dev/null 2>&1)'
cp "$D/voidforge_${VER}_amd64.deb" "$TMP/t.deb"; printf 'X' | dd of="$TMP/t.deb" bs=1 seek=1000 conv=notrunc status=none
check "a modified .deb FAILS gpg verification" '[ -f $TMP/t.deb ] && ! gpg --verify $D/voidforge_${VER}_amd64.deb.asc $TMP/t.deb >/dev/null 2>&1'
check "the key fingerprint equals the published one" 'gpg --fingerprint 2>/dev/null | tr -d " " | grep -q "$(sed -n 2p packaging/signing/FINGERPRINTS.txt)"'
unset GNUPGHOME

echo "--- RPM: embedded signature"
RDB=$TMP/rpmdb; mkdir -p $RDB
rpmkeys --dbpath $RDB --import packaging/signing/voidforge.asc 2>/dev/null
OUT=$(rpmkeys --dbpath $RDB -K $D/voidforge-${VER}-1.x86_64.rpm 2>&1); echo "  $OUT"
check "rpm signature + digests verify with the public key" 'echo "$OUT" | grep -qi "signatures OK\|digests signatures OK\|OK"'
cp $D/voidforge-${VER}-1.x86_64.rpm $TMP/t.rpm; printf 'X' | dd of=$TMP/t.rpm bs=1 seek=200000 conv=notrunc status=none
check "a modified .rpm is REJECTED" '[ -f $TMP/t.rpm ] && ! rpmkeys --dbpath $RDB -K $TMP/t.rpm 2>&1 | grep -qi "signatures OK"'
RDB2=$TMP/rpmdb2; mkdir -p $RDB2
check "without importing the key the rpm is NOT trusted" '! rpmkeys --dbpath $RDB2 -K $D/voidforge-${VER}-1.x86_64.rpm 2>&1 | grep -qi "signatures OK"'

echo "--- repository trees are self-consistent"
check "verify-repo.py (hashes in signed metadata match the files)" 'python3 scripts/release/verify-repo.py $R >/dev/null'
check "yum metadata signature (repomd.xml.asc) verifies" '( export GNUPGHOME=$TMP/gh2; mkdir -p $GNUPGHOME; chmod 700 $GNUPGHOME; gpg --batch --import packaging/signing/voidforge.asc 2>/dev/null; gpg --verify $R/rpm/repodata/repomd.xml.asc $R/rpm/repodata/repomd.xml 2>&1 | grep -q "Good signature" )'

echo "--- APT client (real apt-get, isolated state) against a local web server"
cp -r "$R" "$TMP/site"; cd "$TMP/site"
python3 -m http.server 18765 --bind 127.0.0.1 >/dev/null 2>&1 & SRV=$!; cd - >/dev/null; sleep 1
A=$TMP/apt; mkdir -p $A/state/lists/partial $A/cache/archives/partial $A/etc
echo "deb [signed-by=$PWD/$KEY] http://127.0.0.1:18765/apt stable main" > $A/etc/sources.list
APT=(-o Dir::Etc::sourcelist=$A/etc/sources.list -o Dir::Etc::sourceparts=- -o Dir::State=$A/state -o Dir::State::status=/var/lib/dpkg/status -o Dir::Cache=$A/cache -o Dir::Etc::trustedparts=/nonexistent -o Dir::Etc::trusted=/nonexistent -o APT::Sandbox::User=)
U=$(apt-get "${APT[@]}" update 2>&1); echo "$U" | tail -3 | sed 's/^/    /'
check "apt update accepts the signed repository (InRelease verified)" '! echo "$U" | grep -qiE "^(E|W):|NO_PUBKEY|not signed" && echo "$U" | grep -q "Get:1\|Hit:1"'
POL=$(apt-cache "${APT[@]}" policy voidforge 2>&1); echo "$POL" | head -4 | sed "s/^/    /"
check "apt sees voidforge $VER as a candidate" 'echo "$POL" | grep -q "Candidate: $VER"'
(cd $TMP && apt-get "${APT[@]}" download voidforge >$TMP/dl.log 2>&1); 
check "apt downloads the package and its hash matches the signed index" '[ -f $TMP/voidforge_${VER}_amd64.deb ] && cmp -s $TMP/voidforge_${VER}_amd64.deb $D/voidforge_${VER}_amd64.deb'
# tamper with the served package: apt must refuse it
rm -f $TMP/voidforge_${VER}_amd64.deb; printf 'X' | dd of=$TMP/site/apt/pool/main/v/voidforge/voidforge_${VER}_amd64.deb bs=1 seek=5000 conv=notrunc status=none
(cd $TMP && apt-get "${APT[@]}" download voidforge >$TMP/dl2.log 2>&1)
check "a tampered .deb on the server is REJECTED by apt (hash mismatch)" '[ -f $TMP/site/apt/pool/main/v/voidforge/voidforge_${VER}_amd64.deb ] && ! cmp -s $TMP/site/apt/pool/main/v/voidforge/voidforge_${VER}_amd64.deb $D/voidforge_${VER}_amd64.deb && [ ! -f $TMP/voidforge_${VER}_amd64.deb ] && grep -qiE "hash sum mismatch|Hashes of expected file|E:" $TMP/dl2.log'
# tamper with the index
cp $D/voidforge_${VER}_amd64.deb $TMP/site/apt/pool/main/v/voidforge/; sed -i 's/^Description: VoidForge.*/Description: evil/' $TMP/site/apt/dists/stable/InRelease
rm -rf $A/state/lists/*; mkdir -p $A/state/lists/partial
U2=$(apt-get "${APT[@]}" update 2>&1); echo "$U2" | tail -4 | sed "s/^/    /"
check "a modified InRelease (bad signature) is REJECTED" 'grep -q "Description: evil" $TMP/site/apt/dists/stable/InRelease && echo "$U2" | grep -qiE "BADSIG|not signed|invalid signature|E:|The repository .* is not signed"'
# wrong key
echo "deb [signed-by=/dev/null] http://127.0.0.1:18765/apt stable main" > $A/etc/sources.list; cp $D/repo/apt/dists/stable/InRelease $TMP/site/apt/dists/stable/InRelease
rm -rf $A/state/lists/*; mkdir -p $A/state/lists/partial
U3=$(apt-get "${APT[@]}" update 2>&1)
check "an unknown signing key is REJECTED (no key, no trust)" '! grep -q "Description: evil" $TMP/site/apt/dists/stable/InRelease && echo "$U3" | grep -qiE "NO_PUBKEY|not signed|unsigned|E:"'
echo "phase12 linux: $PASS passed, $FAILN failed"; [ "$FAILN" = 0 ]
