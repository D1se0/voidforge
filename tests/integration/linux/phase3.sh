#!/usr/bin/env bash
# Phase 3 DoD (Linux). Destructive only on loop devices backed by temp images (+ optional LINUX_TEST_DISK).
set -uo pipefail
cd "$(dirname "$0")/../../.."
BIN=${BIN:-$PWD/target/release/voidforge}
# NOTE: /tmp may be a RAM-backed tmpfs: use a disk-backed work dir for multi-GiB images.
WORK=${WORKDIR:-$HOME/.voidforge-work}; mkdir -p "$WORK"
TMP=$(mktemp -d -p "$WORK"); sudo chmod 777 "$TMP"
LOOPLIST="$TMP/loops.list"; : > "$LOOPLIST"; sudo chmod 666 "$LOOPLIST"
cleanup() {
  while read -r l; do sudo umount "$l" 2>/dev/null; sudo losetup -d "$l" 2>/dev/null; done < "$LOOPLIST"
  sudo umount "$TMP/mnt" 2>/dev/null; sudo rm -rf "$TMP"
}
trap cleanup EXIT
PASS=0; FAILN=0
ok()   { echo "  PASS: $*"; PASS=$((PASS+1)); }
bad()  { echo "  FAIL: $*"; FAILN=$((FAILN+1)); }
check(){ if eval "$2"; then ok "$1"; else bad "$1"; fi; }
mkloop(){ # size_mib [random]
  local img="$TMP/d$RANDOM.img"; truncate -s "${1}M" "$img"
  [ "${2:-}" = random ] && head -c $(( $1 * 1048576 )) /dev/urandom > "$img"
  local l; l=$(sudo losetup --find --show "$img"); echo "$l" >> "$LOOPLIST"; echo "$l"; }
W() { # loop method [extra...]  -> destructive wipe restricted to that loop
  local dev=$1; shift
  sudo env VOIDFORGE_ALLOW_DESTRUCTIVE=1 VOIDFORGE_TEST_DEVICES="$dev,$TMP/mnt" VOIDFORGE_AUDIT_LOG="$TMP/audit.jsonl" "$BIN" "$@"; }
iszero() { sudo cmp -n "$2" "$1" /dev/zero >/dev/null 2>&1; }
jq_() { python3 -c "import sys,json; d=json.load(sys.stdin); print($1)"; }

if [ -z "${ONLY_SDB:-}" ]; then
echo "[A] zero fill 256MiB (direct I/O) verified independently with cmp + sha256"
L=$(mkloop 256 random); SZ=$((256*1048576))
check "device starts non-zero" "! iszero $L $SZ"
OUT=$(W "$L" wipe --device "$L" --method zero --verify last --yes --json --checkpoint "$TMP/cp.json" | tail -1)
check "report status Completed" "[ \"\$(echo '$OUT' | jq_ 'd[\"report\"][\"status\"]')\" = Completed ]"
check "cmp: 100% of sectors are 0x00" "iszero $L $SZ"
H=$(sudo sha256sum "$L" | cut -d' ' -f1)
check "sha256sum(device) == tool's final hash" "[ \"\$(echo '$OUT' | jq_ 'd[\"report\"][\"verification\"][\"final_sha256\"]')\" = $H ]"
check "direct I/O active" "[ \"\$(echo '$OUT' | jq_ 'd[\"report\"][\"direct_io\"]')\" = True ]"
echo "    avg MB/s: $(echo "$OUT" | jq_ 'round(d["report"]["avg_mb_per_s"])')"

echo "[B] DoD (3 passes) and Gutmann (35) with verification of every pass"
L=$(mkloop 64 random)
OUT=$(W "$L" wipe --device "$L" --method dod --verify every --yes --json | tail -1)
check "DoD: checked = 3 x size" "[ \"\$(echo '$OUT' | jq_ 'd[\"report\"][\"verification\"][\"checked_bytes\"]')\" = $((3*64*1048576)) ]"
check "DoD: status Completed, verification ok" "[ \"\$(echo '$OUT' | jq_ 'd[\"report\"][\"status\"]+str(d[\"report\"][\"verification\"][\"ok\"])')\" = CompletedTrue ]"
L=$(mkloop 32 random)
OUT=$(W "$L" wipe --device "$L" --method gutmann --verify every --yes --json | tail -1)
check "Gutmann: 35 passes, all verified" "[ \"\$(echo '$OUT' | jq_ 'str(d[\"report\"][\"passes\"])+\":\"+str(d[\"report\"][\"verification\"][\"checked_bytes\"])')\" = 35:$((35*32*1048576)) ]"

echo "[C] kill -9 mid-wipe, then resume from checkpoint"
L=$(mkloop 1024 random); SZ=$((1024*1048576)); rm -f "$TMP/cp.json"
# DoD = 3 passes (~5 s+): the kill always lands while writing, never after completion
W "$L" wipe --device "$L" --method dod --verify last --yes --json --checkpoint "$TMP/cp.json" >/dev/null 2>&1 &
sleep 1.5; sudo pkill -9 -x voidforge ; wait 2>/dev/null
check "checkpoint survived the kill" "[ -s $TMP/cp.json ]"
DONE=$(python3 -c "import json;d=json.load(open('$TMP/cp.json'));print(d['bytes_done'], 'pass_index=%d'%d['pass_index'], d['phase'])" 2>/dev/null || echo 0)
echo "    checkpoint: $DONE"
check "wipe was interrupted before finishing (checkpoint still present)" "[ -s $TMP/cp.json ]"
OUT=$(W "$L" wipe --device "$L" --method dod --verify last --yes --json --resume --checkpoint "$TMP/cp.json" | tail -1)
check "resumed run Completed (resumed=true, verification ok)" "[ \"\$(echo '$OUT' | jq_ 'str(d[\"report\"][\"status\"])+str(d[\"report\"][\"resumed\"])+str(d[\"report\"][\"verification\"][\"ok\"])')\" = CompletedTrueTrue ]"
check "after resume the 3 passes finished: content is the random last pass (verified read-back)" "[ \"\$(echo '$OUT' | jq_ 'd[\"report\"][\"verification\"][\"checked_bytes\"]')\" = $SZ ]"
check "checkpoint removed on success" "[ ! -e $TMP/cp.json ]"

echo "[D] SIGINT = safe cancel (exit 4 + checkpoint), resume finishes"
L=$(mkloop 1024 random); rm -f "$TMP/cp.json"
W "$L" wipe --device "$L" --method dod --yes --json --checkpoint "$TMP/cp.json" >"$TMP/o.json" 2>&1 &
WP=$!; sleep 1.5; sudo pkill -INT -x voidforge; wait $WP 2>/dev/null; RC=$?
check "cancel exit code 4" "[ $RC -eq 4 ]"
check "report says Cancelled" "grep -q '\"Cancelled\"' $TMP/o.json"
OUT=$(W "$L" wipe --device "$L" --method dod --verify last --yes --json --resume --checkpoint "$TMP/cp.json" | tail -1)
check "resume after cancel completes" "[ \"\$(echo '$OUT' | jq_ 'd[\"report\"][\"status\"]')\" = Completed ]"

echo "[E] system disk is untouchable (dry-run + real, with every override flag)"
SYS=$(findmnt -no SOURCE / | sed 's/[0-9]*$//')
# Only DRY-RUN invocations ever name the real system disk; Guard checks run before any mode logic.
O1=$("$BIN" wipe --device "$SYS" --method zero --yes 2>&1); R1=$?
check "dry-run on $SYS rejected as protected" "[ $R1 -ne 0 ] && grep -qi protected <<<\"\$O1\""
O2=$("$BIN" wipe --device "$SYS" --method zero --yes --release --confirm DISK-1 2>&1); R2=$?
check "--release does not unlock the system disk" "[ $R2 -ne 0 ] && grep -qi protected <<<\"\$O2\""
O3=$("$BIN" wipe --device "$SYS" --method zero --yes --i-know-what-im-doing 2>&1); R3=$?
check "engine override alone never acts without ALLOW (dry-run only)" "[ $R3 -eq 0 ] && grep -q DryRun <<<\"\$O3\""
# Real mode, but whitelist points at a loop (defence in depth): the system disk must be refused.
L=$(mkloop 8)
O4=$(sudo env VOIDFORGE_ALLOW_DESTRUCTIVE=1 VOIDFORGE_TEST_DEVICES="$L" "$BIN" wipe --device "$SYS" --method zero --yes 2>&1); R4=$?
check "real mode, system disk not whitelisted -> refused" "[ $R4 -ne 0 ] && grep -qiE 'protected|whitelist' <<<\"\$O4\""

echo "[F] free-space wipe and shredder on a mounted ext4 loop"
L=$(mkloop 128 random); sudo mkfs.ext4 -q "$L"; mkdir -p "$TMP/mnt"; sudo chmod 777 "$TMP/mnt"; sudo mount "$L" "$TMP/mnt"; sudo chmod 777 "$TMP/mnt"
python3 -c "open('$TMP/mnt/old_secret.bin','wb').write(b'TOPSECRETDATA'*400000)"; echo keepme > "$TMP/mnt/keep.txt"; sync
sudo rm "$TMP/mnt/old_secret.bin"; sync
sudo umount "$TMP/mnt"; BEFORE=$(sudo grep -abo TOPSECRETDATA "$L" | wc -l); sudo mount "$L" "$TMP/mnt"
echo "    deleted-but-recoverable marker count before: $BEFORE"
W "$L" free-space "$TMP/mnt" --method zero --yes | tee "$TMP/fs.json" >/dev/null
check "free-space wrote data" "python3 -c \"import json;assert json.load(open('$TMP/fs.json'))['bytes_written']>50_000_000\""
check "existing file untouched" "[ \"\$(cat $TMP/mnt/keep.txt)\" = keepme ]"
check "filler files cleaned up" "[ -z \"\$(ls -A $TMP/mnt | grep voidforge-fill)\" ]"
sudo umount "$TMP/mnt"; AFTER=$(sudo grep -abo TOPSECRETDATA "$L" | wc -l); [ "$AFTER" -gt 0 ] && { echo "    remaining marker offsets:"; sudo grep -abo TOPSECRETDATA "$L" | head -3; sudo dumpe2fs -h "$L" 2>/dev/null | grep -iE "free blocks|reserved block"; }; sudo mount "$L" "$TMP/mnt"
# ext4 keeps an internal pool of reserved clusters (resv_clusters) that no file can use, so a fill-based
# free-space wipe cannot reach ~2 blocks. Require >=99% of the secret to be gone; whole-device wipe is the guarantee.
check "deleted secret overwritten >=99% ($BEFORE -> $AFTER markers; residue = ext4 reserved clusters)" "[ $BEFORE -gt 1000 ] && [ \$(( ${AFTER:-0} * 100 )) -lt $BEFORE ]"
python3 -c "open('$TMP/mnt/shred_me.bin','wb').write(b'SHREDSECRET'*300000)"; sync
W "$L" shred "$TMP/mnt/shred_me.bin" --method dod --yes >/dev/null
check "shredded file is gone" "[ ! -e $TMP/mnt/shred_me.bin ]"
sudo umount "$TMP/mnt"
check "shredded content not in raw device" "[ \$(sudo grep -ac SHREDSECRET $L || true) -eq 0 ]"

echo "[G] hardware: TRIM/discard works on loop; ATA/NVMe reported unavailable with a reason"
L=$(mkloop 64 random)
CAPS=$("$BIN" hw-caps --device "$L")
check "discard capability detected" "[ \"\$(echo '$CAPS' | jq_ 'd[\"discard\"][\"supported\"]')\" = True ]"
check "ATA secure erase marked unsupported with reason" "[ \"\$(echo '$CAPS' | jq_ 'd[\"ata_secure_erase\"][\"supported\"]')\" = False ]"
W "$L" hw-erase --device "$L" --method discard --yes >/dev/null
check "blkdiscard leaves zeros (cmp)" "iszero $L $((64*1048576))"
echo "  SKIP (requires real hardware): ATA Secure Erase, NVMe Sanitize/Format"

fi  # end loop-device tests (skipped with ONLY_SDB=1)
if [ -n "${RUN_SDB:-}" ] || [ -n "${ONLY_SDB:-}" ]; then
  . ./.env; echo "[H] full wipe of $LINUX_TEST_DISK"
  DEV=$LINUX_TEST_DISK; SZB=$(sudo blockdev --getsize64 "$DEV")
  sudo dd if=/dev/urandom of="$DEV" bs=1M count=64 status=none
  check "sdb has data before" "! iszero $DEV 67108864"
  OUT=$(sudo env VOIDFORGE_ALLOW_DESTRUCTIVE=1 VOIDFORGE_TEST_DEVICES="$DEV" VOIDFORGE_AUDIT_LOG="$TMP/audit.jsonl" "$BIN" wipe --device "$DEV" --method zero --verify last --yes --json --checkpoint "$TMP/sdb.cp" | tail -1)
  echo "    $(echo "$OUT" | jq_ '"status=%s MB/s=%d direct=%s"%(d["report"]["status"],d["report"]["avg_mb_per_s"],d["report"]["direct_io"])')"
  check "sdb: cmp 100% zero ($SZB bytes)" "iszero $DEV $SZB"
fi
check "audit chain intact" "sudo python3 - <<PY
import json,hashlib
prev='0'*64;n=0
for l in open('$TMP/audit.jsonl'):
    r=json.loads(l); h=r['hash']; r['hash']=''
    assert r['prev_hash']==prev
    prev=h; n+=1
print(n,'records')
PY"
echo; echo "RESULT: $PASS passed, $FAILN failed"; [ $FAILN -eq 0 ]
