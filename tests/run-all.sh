#!/usr/bin/env bash
# Phase 8: runs the whole suite (static checks, unit, GUI, Linux + Windows-VM integration) and writes a summary.
# Destructive steps only touch loop devices, $LINUX_TEST_DISK (sdb) and $WIN_TEST_DISK (Disk 1), all whitelisted by the scripts.
set -uo pipefail
cd "$(dirname "$0")/.."
. ~/.cargo/env 2>/dev/null || true
OUT=${REPORT_DIR:-$HOME/.voidforge-work/report}; mkdir -p "$OUT"; : > "$OUT/summary.txt"
step() { # name cmd...
  local n=$1; shift; local t0=$SECONDS
  echo ">>> $n" | tee -a "$OUT/progress.txt"
  "$@" > "$OUT/$n.log" 2>&1; local rc=$?
  printf '%-28s rc=%d  %4ds  %s\n' "$n" $rc $((SECONDS-t0)) "$(grep -E 'passed|PASS|test result' "$OUT/$n.log" | tail -1 | cut -c1-90)" | tee -a "$OUT/summary.txt"
}
step build-release cargo build --release -p voidforge-cli -p voidforge-helper
step fmt cargo fmt --all -- --check
step clippy cargo clippy --workspace --all-targets -- -D warnings
step unit-tests cargo test --workspace
step gui-vitest bash -c 'cd app && npx vitest run'
step gui-a11y bash -c 'cd app && npm run build >/dev/null && node scripts/a11y.mjs'
for p in 2 3 4 5 6 7; do
  case $p in 3|5) export RUN_SDB=1;; *) unset RUN_SDB;; esac
  step linux-phase$p bash tests/integration/linux/phase$p.sh
done
unset RUN_SDB
step win-build bash -c 'cargo build --release --target x86_64-pc-windows-gnu -p voidforge-cli -p voidforge-helper'
for p in 2 3 4 5 6; do step win-phase$p bash tests/integration/windows/phase$p.sh; done
echo "DONE" >> "$OUT/progress.txt"
