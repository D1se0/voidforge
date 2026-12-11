#!/usr/bin/env bash
# Phase 2 DoD (Linux): a loop device is listed correctly; system disk is marked protected.
# Only touches a temporary image file + its own loop device.
set -euo pipefail
cd "$(dirname "$0")/../../.."
BIN=${BIN:-target/release/voidforge}
TMP=$(mktemp -d -p "${WORKDIR:-${TMPDIR:-/tmp}}"); LOOP=""; sudo chmod 777 "$TMP"
cleanup() { [ -n "$LOOP" ] && sudo losetup -d "$LOOP" || true; sudo rm -rf "$TMP"; }
trap cleanup EXIT
scripts/linux/make-test-disks.sh "$TMP" >/dev/null
LOOP=$(sudo losetup --find --show -P "$TMP/gpt-ext4.img")
sudo udevadm settle 2>/dev/null || sleep 1
sudo mkfs.ext4 -q "${LOOP}p1"
OUT=$("$BIN" list --json)
python3 - "$LOOP" "$OUT" <<'PY'
import json,sys
loop,devs=sys.argv[1],json.loads(sys.argv[2])
by={d["path"]:d for d in devs}
assert loop in by, f"{loop} not listed"
d=by[loop]
assert d["bus"]=="loop" and d["size_bytes"]==128*1024*1024, d
assert not d["protected"], d
assert len(d["partitions"])==1 and d["partitions"][0]["fs"]=="ext4", d["partitions"]
sysd=[x for x in devs if any(m=="/" for p in x["partitions"] for m in p["mountpoints"])]
assert sysd and all(x["protected"] for x in sysd), "system disk not protected"
print(f"OK: {loop} listed (128MiB, ext4 p1, unprotected); system disk {sysd[0]['path']} protected")
PY
# hot-plug: watch must report added + removed
"$BIN" watch > "$TMP/watch.log" & W=$!
sleep 2; L2=$(sudo losetup --find --show "$TMP/empty.img"); sleep 3; sudo losetup -d "$L2"; sleep 3
kill $W 2>/dev/null || true
grep -q '"event":"added"' "$TMP/watch.log" || { echo "FAIL: no add event"; exit 1; }
grep -q '"event":"removed"' "$TMP/watch.log" || { echo "FAIL: no remove event"; exit 1; }
echo "OK: hot-plug add/remove detected"
