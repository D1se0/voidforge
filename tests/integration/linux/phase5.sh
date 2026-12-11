#!/usr/bin/env bash
# Phase 5 DoD (Linux): seeded corpus -> delete / quick-format -> recover; measures recall + precision per type,
# proves the source image is byte-identical before/after (SHA-256) and that destinations on the source are refused.
# RUN_SDB=1 repeats the delete scenario on the real test disk $LINUX_TEST_DISK (destructive, whitelisted).
set -uo pipefail
cd "$(dirname "$0")/../../.."
[ -f .env ] && { set -a; . ./.env; set +a; }
BIN=${BIN:-$PWD/target/release/voidforge}
WORK=${WORKDIR:-$HOME/.voidforge-work}; mkdir -p "$WORK"
TMP=$(mktemp -d -p "$WORK"); sudo chmod 777 "$TMP"
LOOPLIST="$TMP/loops.list"; : > "$LOOPLIST"; sudo chmod 666 "$LOOPLIST"; mkdir -p "$TMP/mnt"; sudo chmod 777 "$TMP/mnt"
cleanup() { sudo umount "$TMP/mnt" 2>/dev/null; while read -r l; do sudo umount "${l}"* 2>/dev/null; sudo losetup -d "$l" 2>/dev/null; done < "$LOOPLIST"; sudo rm -rf "$TMP"; }
trap cleanup EXIT
PASS=0; FAILN=0
ok(){ PASS=$((PASS+1)); [ -n "${VERBOSE:-}" ] && echo "  PASS: $*"; return 0; }
bad(){ FAILN=$((FAILN+1)); echo "  FAIL: $*"; }
CORPUS="$WORK/corpus"; [ -f "$CORPUS/manifest.json" ] || python3 scripts/linux/corpus.py gen "$CORPUS" --seed 42 >/dev/null
CP="python3 scripts/linux/corpus.py"
REPORT="$WORK/phase5-results.txt"; : > "$REPORT"
attach(){ local l; l=$(sudo losetup --find --show -P "$1"); echo "$l" >> "$LOOPLIST"; echo "$l"; }
detach(){ sudo umount "${1}"* 2>/dev/null; sudo losetup -d "$1" 2>/dev/null; sed -i "\|^$1\$|d" "$LOOPLIST"; }
settle(){ sudo udevadm settle 2>/dev/null; sleep 0.3; }
mkfs_on(){ # fs dev
  case $1 in
    ext4) sudo mkfs.ext4 -q -F -E nodiscard "$2";; ext4d) sudo mkfs.ext4 -q -F "$2";; fat32) sudo mkfs.vfat -F 32 "$2" >/dev/null;;
    exfat) sudo mkfs.exfat "$2" >/dev/null;; ntfs) sudo mkfs.ntfs -Q -F -q "$2" >/dev/null;; esac; }
U="uid=$(stat -c %u "$HOME"),gid=$(stat -c %g "$HOME")"
mnt(){ case $1 in ntfs) sudo mount -t ntfs-3g -o $U "$2" "$TMP/mnt";; fat32|exfat) sudo mount -o $U "$2" "$TMP/mnt";; *) sudo mount "$2" "$TMP/mnt" && sudo chmod 777 "$TMP/mnt";; esac; }
js(){ python3 -c "import json,sys;d=json.load(sys.stdin);print($1)"; }

# build <fs> -> $IMG with corpus placed and unmounted
build(){ local fs=$1; IMG="$TMP/$fs.img"; rm -f "$IMG"; truncate -s 96M "$IMG"
  local l; l=$(attach "$IMG"); mkfs_on "$fs" "$l"; settle
  mnt "$fs" "$l" || { bad "$fs mount"; detach "$l"; return 1; }
  $CP place "$CORPUS" "$TMP/mnt"; sync; LOOP=$l; return 0; }
finish(){ sudo umount "$TMP/mnt"; detach "$LOOP"; sync; }

evalrun(){ # label dir -> prints recall/precision, sets RECALL
  local out; out=$($CP eval "$CORPUS/manifest.json" "$2"); RECALL=$(echo "$out" | js "d['recall']"); PREC=$(echo "$out" | js "d['precision']")
  { echo "== $1: recall=$RECALL precision=$PREC"; echo "$out" | python3 -c "
import json,sys; d=json.load(sys.stdin)
for t,v in d['by_type'].items(): print(f\"   {t:7} {v['exact']}/{v['expected']}  frag {v['frag_exact']}/{v['frag_expected']}\")"; } | tee -a "$REPORT"; }

scenario(){ # fs mode(delete|qformat) min_recall
  local fs=$1 mode=$2 min=$3 tag="$1/$2"
  echo "--- $tag"
  build "$fs" || return
  if [ "$mode" = delete ]; then mnt_rm=1; sudo find "$TMP/mnt" -mindepth 1 -delete; sync; finish
  else finish; local l; l=$(attach "$IMG"); mkfs_on "$fs" "$l"; settle; detach "$l"; fi
  local before after S="$TMP/s-$fs-$mode.json" R="$TMP/r-$fs-$mode"
  before=$(sha256sum "$IMG" | cut -d' ' -f1)
  local scan; scan=$("$BIN" recover scan --source "$IMG" --session "$S" --fresh 2>"$TMP/err") || { bad "$tag scan failed: $(cat "$TMP/err")"; return; }
  echo "$scan" | js "'  scan: files=%d deleted=%d carved=%d warnings=%s' % (d['files'],d['deleted'],d['carved'],d['warnings'])"
  local ex; ex=$("$BIN" recover extract --source "$IMG" --session "$S" --dest "$R" --keep-paths --verify-source --report "$TMP/rep-$fs-$mode.json" 2>"$TMP/err") || { bad "$tag extract failed: $(cat "$TMP/err")"; return; }
  [ "$(echo "$ex" | js "d['source_unchanged']")" = True ] && ok "$tag report says source unchanged" || bad "$tag source changed per report"
  after=$(sha256sum "$IMG" | cut -d' ' -f1)
  [ "$before" = "$after" ] && ok "$tag image SHA-256 identical before/after" || bad "$tag IMAGE MODIFIED"
  evalrun "$tag (quick+deep)" "$R"
  python3 -c "import sys;sys.exit(0 if $RECALL >= $min else 1)" && ok "$tag recall $RECALL >= $min" || bad "$tag recall $RECALL < $min"
  # quick-only and deep-only views
  for view in quick deep; do
    local flagx; [ $view = quick ] && flagx="--no-deep" || flagx="--no-quick"
    "$BIN" recover scan --source "$IMG" --session "$S.$view" --fresh $flagx >/dev/null 2>&1
    "$BIN" recover extract --source "$IMG" --session "$S.$view" --dest "$R.$view" >/dev/null 2>&1
    evalrun "$tag ($view only)" "$R.$view"
  done
  rm -rf "$R" "$R".quick "$R".deep; rm -f "$IMG"
}

echo "== unit-level: signatures"
n=$("$BIN" recover types | wc -l); [ "$n" -ge 40 ] && ok "$n file types supported (>=40)" || bad "only $n types"

want(){ [ -z "${ONLY:-}" ] || [[ " $ONLY " == *" $1:$2 "* ]]; }
for fs in ext4 fat32 exfat ntfs; do for mode in delete qformat; do
  m=0.75; [ $mode = qformat ] && m=0.60; [ $fs = fat32 ] && [ $mode = delete ] && m=0.70
  want $fs $mode && scenario $fs $mode $m
done; done

want ext4 discard && {
echo "--- ext4 formatted WITH discard (TRIM-like): data is physically gone"
IMG="$TMP/disc.img"; truncate -s 96M "$IMG"; l=$(attach "$IMG"); mkfs_on ext4 "$l"; settle; mnt ext4 "$l"; $CP place "$CORPUS" "$TMP/mnt"; sync; sudo umount "$TMP/mnt"
mkfs_on ext4d "$l"; settle; detach "$l"
"$BIN" recover scan --source "$IMG" --session "$TMP/dc.json" --fresh >/dev/null && "$BIN" recover extract --source "$IMG" --session "$TMP/dc.json" --dest "$TMP/dc-out" >/dev/null
evalrun "ext4 + discard" "$TMP/dc-out"; [ "$RECALL" = 0.0 ] && ok "discarded blocks: nothing recoverable (honest result)" || bad "recovered data from a discarded fs?? recall=$RECALL"; rm -f "$IMG"; }

echo "--- zero-filled disk (honesty): nothing may be 'recovered'"
Z="$TMP/zero.img"; truncate -s 32M "$Z"
r=$("$BIN" recover scan --source "$Z" --session "$TMP/z.json" --fresh) && [ "$(echo "$r" | js "d['files']")" = 0 ] && ok "zeroed disk -> 0 files, notes shown" || bad "zeroed disk produced files"
echo "$r" | grep -q "cannot be recovered" && ok "honesty note present" || bad "no honesty note"

echo "--- destination on the source is refused"
IMG="$TMP/dst.img"; truncate -s 32M "$IMG"; l=$(attach "$IMG"); mkfs_on ext4 "$l"; settle; mnt ext4 "$l"
"$BIN" recover scan --source "$IMG" --session "$TMP/d.json" --fresh >/dev/null
"$BIN" recover extract --source "$IMG" --session "$TMP/d.json" --dest "$TMP/mnt/out" 2>"$TMP/err" >/dev/null
# the image is a plain file; its content is mounted at $TMP/mnt, but the refusal must also work for the loop device
sudo "$BIN" recover scan --source "$l" --session "$TMP/d2.json" --fresh >/dev/null 2>&1
sudo "$BIN" recover extract --source "$l" --session "$TMP/d2.json" --dest "$TMP/mnt/out" 2>"$TMP/err2" >/dev/null && bad "extract onto mounted source succeeded" || { grep -q "refused\|source" "$TMP/err2" && ok "mounted-source destination refused"; }
sudo "$BIN" recover extract --source "$IMG" --session "$TMP/d.json" --dest "$(dirname "$IMG")/../$(basename "$(dirname "$IMG")")/dst.img/x" 2>/dev/null >/dev/null && bad "dest inside image path accepted" || ok "dest inside source path refused"
sudo umount "$TMP/mnt"; detach "$l"; rm -f "$IMG"

echo "--- lost partition: GPT wiped after the corpus was written"
LP="$TMP/lost.img"; truncate -s 128M "$LP"; sudo sgdisk -Z -o "$LP" >/dev/null 2>&1; sudo sgdisk -n 1:2048:+40M -n 2:0:+60M -t 1:8300 -t 2:8300 "$LP" >/dev/null 2>&1
l=$(attach "$LP"); settle; mkfs_on ext4 "${l}p1"; mkfs_on fat32 "${l}p2"; settle
mnt ext4 "${l}p1" && cp "$CORPUS"/docs/report.pdf "$CORPUS"/media/photo1.jpg "$TMP/mnt/" && sync && sudo umount "$TMP/mnt"
mnt fat32 "${l}p2" && cp "$CORPUS"/docs/notes.txt "$TMP/mnt/" && sync && sudo umount "$TMP/mnt"
detach "$l"; sudo chmod 666 "$LP"
dd if=/dev/zero of="$LP" bs=1M count=1 conv=notrunc 2>/dev/null; dd if=/dev/zero of="$LP" bs=512 seek=$(( 128*2048 - 34 )) count=34 conv=notrunc 2>/dev/null
p=$("$BIN" recover partitions --source "$LP"); n=$(echo "$p" | js "len(d)")
[ "$n" = 2 ] && ok "2 lost partitions located by signature" || bad "found $n partitions: $p"
echo "$p" | js "[ (x['fs'],x['start']) for x in d ]" | grep -q "ext4" && ok "ext4 partition identified" || bad "no ext4"
s0=$(echo "$p" | js "d[0]['start']"); [ "$s0" = $((2048*512)) ] && ok "partition 1 start offset exact (1 MiB)" || bad "start=$s0"
h0=$(sha256sum "$LP" | cut -d' ' -f1)
"$BIN" recover scan --source "$LP" --session "$TMP/lp.json" --fresh --no-deep >/dev/null && "$BIN" recover extract --source "$LP" --session "$TMP/lp.json" --dest "$TMP/lp-out" --keep-paths >/dev/null
a=$(find "$TMP/lp-out" -name report.pdf -exec sha256sum {} + | cut -d' ' -f1); [ "$a" = "$(sha256sum "$CORPUS/docs/report.pdf" | cut -d' ' -f1)" ] && ok "file from lost ext4 partition recovered intact" || bad "report.pdf not recovered from lost partition"
a=$(find "$TMP/lp-out" -name notes.txt -exec sha256sum {} + | cut -d' ' -f1); [ "$a" = "$(sha256sum "$CORPUS/docs/notes.txt" | cut -d' ' -f1)" ] && ok "file from lost FAT32 partition recovered intact" || bad "notes.txt not recovered from lost partition"
[ "$h0" = "$(sha256sum "$LP" | cut -d' ' -f1)" ] && ok "lost-partition image unmodified" || bad "image modified"

echo "--- resumable session"
IMG="$TMP/res.img"; truncate -s 48M "$IMG"; l=$(attach "$IMG"); mkfs_on ext4 "$l"; settle; mnt ext4 "$l"; cp "$CORPUS"/media/*.jpg "$CORPUS"/docs/report.pdf "$TMP/mnt/"; sync; sudo umount "$TMP/mnt"; detach "$l"
"$BIN" recover scan --source "$IMG" --session "$TMP/full.json" --fresh --no-quick >/dev/null; full=$("$BIN" recover list --session "$TMP/full.json" --json | js "len(d)")
"$BIN" recover scan --source "$IMG" --session "$TMP/part.json" --fresh --no-quick --stop-at 2097152 >/dev/null
mid=$("$BIN" recover list --session "$TMP/part.json" --json | js "len(d)")
"$BIN" recover scan --source "$IMG" --session "$TMP/part.json" --no-quick >/dev/null; res=$("$BIN" recover list --session "$TMP/part.json" --json | js "len(d)")
[ "$mid" -lt "$res" ] && [ "$res" = "$full" ] && ok "resume found the same $full files as a full scan (partial had $mid)" || bad "resume mismatch full=$full partial=$mid resumed=$res"
rm -f "$IMG"

echo "--- disk image tool"
IMG="$TMP/src.img"; head -c 5000000 /dev/urandom > "$IMG"; r=$("$BIN" image --source "$IMG" --dest "$TMP/copy.img")
[ "$(echo "$r" | js "d['sha256']")" = "$(sha256sum "$IMG" | cut -d' ' -f1)" ] && cmp -s "$IMG" "$TMP/copy.img" && ok "image is identical and hash matches" || bad "imaging mismatch"

if [ -n "${RUN_SDB:-}" ]; then
  echo "--- real test disk $LINUX_TEST_DISK: ext4, corpus, delete, recover"
  D=$LINUX_TEST_DISK; sudo umount "${D}"* 2>/dev/null
  sudo env VOIDFORGE_ALLOW_DESTRUCTIVE=1 VOIDFORGE_TEST_DEVICES="$D" "$BIN" format --device "$D" --yes --table gpt --part ext4:rest:CORPUS >/dev/null 2>&1 || sudo env VOIDFORGE_ALLOW_DESTRUCTIVE=1 VOIDFORGE_TEST_DEVICES="$D" "$BIN" format --device "$D" --yes --template linux-disk >/dev/null 2>&1
  settle; P=$(ls ${D}[0-9]* 2>/dev/null | head -1); [ -n "$P" ] || P=$D
  sudo mount "$P" "$TMP/mnt" && sudo chmod 777 "$TMP/mnt" && $CP place "$CORPUS" "$TMP/mnt"; sync; sudo find "$TMP/mnt" -mindepth 1 -delete; sync; sudo umount "$TMP/mnt"
  h1=$(sudo sha256sum "$D" | cut -d' ' -f1)
  sudo "$BIN" recover scan --source "$D" --session "$TMP/sdb.json" --fresh >/dev/null 2>"$TMP/err" || bad "sdb scan: $(cat $TMP/err)"
  sudo "$BIN" recover extract --source "$D" --session "$TMP/sdb.json" --dest "$TMP/sdb-out" --keep-paths --verify-source >/dev/null 2>"$TMP/err" || bad "sdb extract: $(cat $TMP/err)"
  h2=$(sudo sha256sum "$D" | cut -d' ' -f1); [ "$h1" = "$h2" ] && ok "sdb SHA-256 identical before/after recovery" || bad "SDB MODIFIED"
  evalrun "sdb ext4 delete" "$TMP/sdb-out"; python3 -c "import sys;sys.exit(0 if $RECALL >= 0.7 else 1)" && ok "sdb recall $RECALL" || bad "sdb recall $RECALL"
fi
echo; echo "phase5: $PASS passed, $FAILN failed   (details: $REPORT)"
[ "$FAILN" = 0 ]
