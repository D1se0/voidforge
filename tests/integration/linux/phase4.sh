#!/usr/bin/env bash
# Phase 4 DoD (Linux): table x filesystem x size matrix on loop devices (images in a disk-backed dir).
# Every result is checked independently: blkid, fsck, parted alignment, and a mount/write/read-back.
set -uo pipefail
cd "$(dirname "$0")/../../.."
BIN=${BIN:-$PWD/target/release/voidforge}
WORK=${WORKDIR:-$HOME/.voidforge-work}; mkdir -p "$WORK"
TMP=$(mktemp -d -p "$WORK"); sudo chmod 777 "$TMP"
LOOPLIST="$TMP/loops.list"; : > "$LOOPLIST"; sudo chmod 666 "$LOOPLIST"; mkdir -p "$TMP/mnt"; sudo chmod 777 "$TMP/mnt"
cleanup() { sudo umount "$TMP/mnt" 2>/dev/null; while read -r l; do sudo umount "${l}"* 2>/dev/null; sudo losetup -d "$l" 2>/dev/null; done < "$LOOPLIST"; sudo rm -rf "$TMP"; }
trap cleanup EXIT
PASS=0; FAILN=0; SKIPN=0
ok(){ PASS=$((PASS+1)); [ -n "${VERBOSE:-}" ] && echo "  PASS: $*"; return 0; }
bad(){ FAILN=$((FAILN+1)); echo "  FAIL: $*"; }
skip(){ SKIPN=$((SKIPN+1)); echo "  SKIP: $*"; }
mkloop(){ local img="$TMP/d$RANDOM.img"; truncate -s "${1}M" "$img"; [ "${2:-}" = random ] && head -c $(( $1 * 1048576 )) /dev/urandom > "$img"
  local l; l=$(sudo losetup --find --show -P "$img"); echo "$l" >> "$LOOPLIST"; echo "$l"; }
detach(){ sudo umount "${1}"* 2>/dev/null; sudo losetup -d "$1" 2>/dev/null; sed -i "\|^$1\$|d" "$LOOPLIST"; }
F() { local dev=$1; shift; sudo env VOIDFORGE_ALLOW_DESTRUCTIVE=1 VOIDFORGE_TEST_DEVICES="$dev" VOIDFORGE_AUDIT_LOG="$TMP/audit.jsonl" "$BIN" format --device "$dev" --yes "$@"; }
settle(){ sudo udevadm settle 2>/dev/null; sleep 0.3; }
blk(){ sudo blkid -p -o export "$1" 2>/dev/null | grep "^$2=" | cut -d= -f2-; }
fsck_ok(){ # fs part
  case $1 in
    ext4|ext3) sudo e2fsck -fn "$2" >/dev/null 2>&1;;
    xfs)   sudo xfs_repair -n "$2" >/dev/null 2>&1;;
    btrfs) sudo btrfs check --readonly "$2" >/dev/null 2>&1;;
    fat32|fat16) sudo fsck.vfat -n "$2" >/dev/null 2>&1;;
    exfat) sudo fsck.exfat -n "$2" >/dev/null 2>&1;;
    ntfs)  sudo ntfsfix -n "$2" >/dev/null 2>&1;;
    swap)  sudo swaplabel "$2" >/dev/null 2>&1;;
  esac; }
want_type(){ case $1 in fat32|fat16) echo vfat;; *) echo "$1";; esac; }
rw_test(){ # part -> 0 ok, 1 failed, 2 not mountable here
  local part=$1 fs=$2 data="$TMP/payload.bin"
  [ "$fs" = swap ] && return 2
  head -c 300000 /dev/urandom > "$data"; local h; h=$(sha256sum "$data" | cut -d' ' -f1)
  sudo mount "$part" "$TMP/mnt" 2>/dev/null || sudo mount -t ntfs3 "$part" "$TMP/mnt" 2>/dev/null || return 2
  sudo cp "$data" "$TMP/mnt/payload.bin" && sync && sudo umount "$TMP/mnt" || return 1
  sudo mount -o ro "$part" "$TMP/mnt" 2>/dev/null || sudo mount -t ntfs3 -o ro "$part" "$TMP/mnt" 2>/dev/null || return 1
  local g; g=$(sudo sha256sum "$TMP/mnt/payload.bin" | cut -d' ' -f1); sudo umount "$TMP/mnt"; [ "$g" = "$h" ]; }

CASES=0
echo "[A] matrix: table x filesystem x size  (each: format -> blkid -> fsck -> alignment -> mount/write/read-back)"
for table in gpt mbr; do
 for fs in ext4 ext3 xfs btrfs ntfs exfat fat32 fat16 swap; do
  for size in 320 1200; do
   case $fs in fat32) [ $size -lt 64 ] && continue;; esac
   CASES=$((CASES+1)); tag="$table/$fs/${size}MiB"
   L=$(mkloop $((size+8)))
   OUT=$(F "$L" --table $table --part "$fs:$size:T$fs" 2>&1); RC=$?
   if [ $RC -ne 0 ]; then bad "$tag: format failed (rc=$RC): $(echo "$OUT" | tail -2)"; detach "$L"; continue; fi
   settle; P="${L}p1"; E=1
   [ "$(blk "$P" TYPE)" = "$(want_type $fs)" ] || { bad "$tag: blkid TYPE=$(blk "$P" TYPE) want $(want_type $fs)"; E=0; }
   [ "$fs" = swap ] || [ "$(blk "$P" LABEL | tr a-z A-Z)" = "$(echo T$fs | tr a-z A-Z)" ] || { bad "$tag: label '$(blk "$P" LABEL)'"; E=0; }
   fsck_ok $fs "$P" || { bad "$tag: fsck reported errors"; E=0; }
   sudo parted -s "$L" align-check optimal 1 >/dev/null 2>&1 || { bad "$tag: partition 1 not optimally aligned"; E=0; }
   START=$(sudo sfdisk -J "$L" | python3 -c "import sys,json;print(json.load(sys.stdin)['partitiontable']['partitions'][0]['start'])")
   [ $((START % 2048)) -eq 0 ] || { bad "$tag: start sector $START not 1MiB aligned"; E=0; }
   LABELT=$(sudo sfdisk -J "$L" | python3 -c "import sys,json;print(json.load(sys.stdin)['partitiontable']['label'])")
   [ "$LABELT" = "$([ $table = gpt ] && echo gpt || echo dos)" ] || { bad "$tag: table label $LABELT"; E=0; }
   rw_test "$P" $fs; R=$?
   case $R in 0) ;; 2) skip "$tag: cannot mount here (read/write test skipped)";; *) bad "$tag: mount/write/read-back failed"; E=0;; esac
   [ $E -eq 1 ] && ok "$tag"
   detach "$L"
  done
 done
done
echo "    matrix: $CASES cases"

echo "[B] multi-partition layouts, templates, cluster sizes, labels"
L=$(mkloop 1024)
F "$L" --table gpt --part fat32:100:EFI:boot --part ext4:400:root --part swap:64:sw --part ntfs:rest:Data >/dev/null 2>&1; settle
[ "$(sudo sfdisk -J "$L" | python3 -c "import sys,json;print(len(json.load(sys.stdin)['partitiontable']['partitions']))")" = 4 ] && ok "gpt 4 partitions" || bad "gpt 4 partitions"
[ "$(sudo sfdisk -J "$L" | python3 -c "import sys,json;print(json.load(sys.stdin)['partitiontable']['partitions'][0]['type'])")" = "C12A7328-F81F-11D2-BA4B-00A0C93EC93B" ] && ok "ESP type GUID" || bad "ESP type GUID"
for i in 1 2 3 4; do sudo parted -s "$L" align-check optimal $i >/dev/null 2>&1 && ok "part $i aligned" || bad "part $i not aligned"; done
for i in 2; do fsck_ok ext4 "${L}p$i" && ok "root fsck" || bad "root fsck"; done
[ "$(blk "${L}p4" TYPE)" = ntfs ] && [ "$(blk "${L}p4" LABEL)" = Data ] && ok "rest-of-disk ntfs labelled" || bad "ntfs rest"
detach "$L"
L=$(mkloop 600)
F "$L" --table mbr --part fat32:100:A:boot --part ext4:100:B --part xfs:300:C >/dev/null 2>&1; settle
[ "$(sudo sfdisk -J "$L" | python3 -c "import sys,json;p=json.load(sys.stdin)['partitiontable']['partitions'];print(p[0].get('bootable',False),len(p))")" = "True 3" ] && ok "mbr bootable flag + 3 parts" || bad "mbr bootable"
detach "$L"
for t in usb-universal linux-disk windows-disk bootable-usb; do
  L=$(mkloop 512); F "$L" --template $t >/dev/null 2>&1; settle
  exp=$(case $t in usb-universal) echo exfat;; linux-disk) echo ext4;; windows-disk) echo ntfs;; bootable-usb) echo vfat;; esac)
  [ "$(blk "${L}p1" TYPE)" = "$exp" ] && ok "template $t -> $exp" || bad "template $t ($(blk "${L}p1" TYPE))"
  detach "$L"
done
L=$(mkloop 600)
F "$L" --table gpt --part ext4:100:a:cluster=1 --part fat32:100:b:cluster=4 --part xfs:300:c:cluster=8 >/dev/null 2>&1; settle
[ "$(sudo tune2fs -l "${L}p1" 2>/dev/null | awk '/Block size/{print $3}')" = 1024 ] && ok "ext4 block size 1024" || bad "ext4 block size"
[ "$(sudo fsck.vfat -v -n "${L}p2" 2>&1 | awk '/bytes per cluster/{print $1}')" = 4096 ] && ok "fat32 cluster 4096" || bad "fat32 cluster"
[ "$(sudo xfs_info "${L}p3" 2>/dev/null | grep -o 'bsize=[0-9]*' | head -1)" = bsize=8192 ] && ok "xfs block size 8192" || bad "xfs block size"
detach "$L"

echo "[C] full format zero-fills the whole device first"
L=$(mkloop 256 random)
F "$L" --table gpt --part ext4:100:full --full >/dev/null 2>&1; settle
TAILMB=100; sudo dd if="$L" bs=1M skip=140 count=$TAILMB status=none | cmp -n $((TAILMB*1048576)) - /dev/zero >/dev/null 2>&1 && ok "unused tail is all zero after --full" || bad "tail not zero after --full"
fsck_ok ext4 "${L}p1" && ok "full-format fs ok" || bad "full-format fs"
detach "$L"
L=$(mkloop 256 random); H1=$(sudo head -c 8388608 "$L" | sha256sum)
F "$L" --table gpt --part ext4:100:q >/dev/null 2>&1; H2=$(sudo dd if="$L" bs=1M skip=200 count=40 status=none | sha256sum); H3=$(sudo dd if="$L" bs=1M skip=200 count=40 status=none | cmp -n 41943040 - /dev/zero >/dev/null 2>&1 && echo zero || echo data)
[ "$H3" = data ] && ok "quick format leaves old data (as designed)" || bad "quick format should not zero the device"
detach "$L"

echo "[D] safety: dry-run changes nothing, system disk refused, mounted device needs --release"
L=$(mkloop 128 random); BEFORE=$(sudo sha256sum "$L")
sudo env VOIDFORGE_TEST_DEVICES="$L" "$BIN" format --device "$L" --template linux-disk --yes >/dev/null 2>&1; AFTER=$(sudo sha256sum "$L")
[ "$BEFORE" = "$AFTER" ] && ok "dry-run (no ALLOW) leaves device byte-identical" || bad "dry-run modified the device!"
SYS=$(findmnt -no SOURCE / | sed 's/[0-9]*$//')
O=$("$BIN" format --device "$SYS" --template linux-disk --yes --release 2>&1); [ $? -ne 0 ] && grep -qi protected <<<"$O" && ok "system disk $SYS refused (dry-run)" || bad "system disk not refused"
F "$L" --template linux-disk >/dev/null 2>&1; settle; sudo mount "${L}p1" "$TMP/mnt"
O=$(F "$L" --template windows-disk 2>&1); RC=$?
[ $RC -ne 0 ] && grep -qiE "protected" <<<"$O" && ok "mounted device refused without --release" || bad "mounted device accepted without --release"
O=$(F "$L" --template windows-disk --release 2>&1); RC=$?
[ $RC -eq 0 ] && settle && [ "$(blk "${L}p1" TYPE)" = ntfs ] && ok "--release unmounts then formats" || bad "release flow failed: $O"
detach "$L"
L=$(mkloop 128); F "$L" --template linux-disk >/dev/null 2>&1; settle; sudo mount "${L}p1" "$TMP/mnt"
O=$(F "$L" --table mbr --part ext4:5000:x --release 2>&1); RC=$?
[ $RC -ne 0 ] && mountpoint -q "$TMP/mnt" && ok "invalid plan + --release: rejected BEFORE unmounting anything" || bad "invalid plan unmounted/changed the device"
sudo umount "$TMP/mnt"; detach "$L"
L=$(mkloop 128); O=$(F "$L" --table gpt --part "ext4:50:a;rm -rf /" 2>&1); [ $? -ne 0 ] && grep -qi "invalid" <<<"$O" && ok "malicious label rejected" || bad "malicious label not rejected"
detach "$L"
echo "audit: $(python3 -c "
prev='0'*64;n=0
for l in open('$TMP/audit.jsonl'):
    import json; r=json.loads(l); assert r['prev_hash']==prev; prev=r['hash']; n+=1
print(n,'records, chain intact')")"
echo; echo "RESULT: $PASS passed, $FAILN failed, $SKIPN skipped"; [ $FAILN -eq 0 ]
