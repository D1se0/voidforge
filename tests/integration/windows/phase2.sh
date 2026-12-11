#!/usr/bin/env bash
# Phase 2 DoD (Windows VM): test disk listed, system disk flagged protected.
set -euo pipefail
cd "$(dirname "$0")/../../.."
set -a; . ./.env; set +a
OUT=$(scripts/windows/remote-test.sh list --json)
python3 - "$WIN_TEST_DISK" "$OUT" <<'PY'
import json,sys
n,devs=sys.argv[1],json.loads(sys.argv[2])
by={d["id"]:d for d in devs}
sysd=[d for d in devs if d["os_system_flag"]]
assert len(sysd)==1 and sysd[0]["protected"], "system disk missing or unprotected"
t=by.get(f"DISK-{n}")
assert t and t["path"].endswith(f"PHYSICALDRIVE{n}"), "test disk not listed"
assert not t["os_system_flag"] and t["id"]!=sysd[0]["id"]
print(f"OK: system {sysd[0]['id']} protected; test {t['id']} ({t['size_bytes']>>30} GiB, {t['bus']}) listed; reasons={[r['kind'] for r in t['protection_reasons']]}")
PY
