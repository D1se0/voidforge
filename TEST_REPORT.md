# VOIDFORGE — Test report (phase 8)

Run: 2026-12-11, `tests/run-all.sh` (summary in `docs/test-logs/run-all-summary.txt`), plus the re-runs listed below.
Environment: Linux host (Ubuntu-like, kernel 6.17, rustc 1.100.1), Windows 11 Pro VM (Spanish locale, VMware, NVMe disks).
Destructive tests only on: loop devices / images, Linux `sdb` (20 GB test disk) and Windows `Disk 1` (20 GB test disk).
The system disks (`/dev/sda`, Windows `Disk 0`) were never written; every protection test confirmed they are refused.

## Results

| Area | Result |
|---|---|
| `cargo fmt --check`, `clippy -D warnings` (workspace, all targets) | clean |
| Rust unit/integration/property tests (core, cli, helper) | **113 passed, 0 failed** |
| GUI (vitest) | 7 passed |
| GUI accessibility (axe-core WCAG A/AA, 5 screens) | 0 violations |
| Fuzzing (cargo-fuzz, 45 s per target, phase 6) | ipc_parse 2.3 M runs, format_plan 7.2 M runs, no crashes |
| Linux phase 2 (device discovery, loop + hot-plug) | pass (re-run after script fix) |
| Linux phase 3 (wipe: methods, sizes, resume, injected failures, real `sdb`) | **32/32** (re-run; sdb 20 GiB zeroed, 100 % verified with `cmp`, ~1 GB/s) |
| Linux phase 4 (format / partition, 6+ FS, templates) | 61 passed, 0 failed, 4 skipped (tools/features absent) |
| Linux phase 5 (recovery, incl. real `sdb`) | **40/40** |
| Linux phase 6 (helper + IPC) | **32/32** |
| Linux phase 7 (real Tauri binary + helper, Xvfb) | 4/4 |
| Windows phase 2 (discovery) | pass |
| Windows phase 3 (wipe of Disk 1, independent SHA-256 vs zeros, certificate) | **9/9** (3-pass method verified, 21 474 836 480 bytes) |
| Windows phase 4 (partition/format, verified layout) | **14/14** |
| Windows phase 5 (NTFS recovery from `\\.\PHYSICALDRIVE1`) | 13/14 in the full run; the failing check was a test-script timing flake (volume letter not yet back online). The product behaviour was re-verified with `phase8-dest.sh`: **PASS**, destination refused, nothing created. Script wait loop fixed. |
| Windows phase 6 (helper over loopback TCP + token, real wipe of Disk 1 via IPC) | **10/10** |
| Windows GUI (cross-compiled Tauri + real helper, interactive desktop) | renders, connects, lists devices with protection reasons (`docs/screenshots/12-…png`) |

## Recovery quality (seeded corpus, 20 files, seed 42)

| Scenario | Recall | Precision |
|---|---|---|
| Linux ext4 delete (quick+deep) | 0.75 | 0.63 |
| Linux ext4 quick-format | 1.00 | 0.87 |
| Windows NTFS delete (Disk 1) | 1.00 | 0.91 |
| Windows NTFS quick-format | 0.90 | 0.90 |
| Others (NTFS/FAT32/exFAT on Linux) | see `RECOVERY.md` | |
| ext4 with `discard`, zeroed disk | 0 (by design, nothing left) | – |

Source integrity: SHA-256 of the source identical before and after recovery in every scenario.

## Bugs found by the integration phase (all fixed)

1. Audit log was world-readable → created 0600 (phase 6).
2. `execute` path lost request validation during an edit → caught by the protocol tests.
3. Protection reasons rendered as `[object Object]` in the GUI → found by the real Tauri+helper run (phase 7).
4. Windows GNU build of the GUI needs `WebView2Loader.dll` next to the exe (documented; must ship in the installer, phase 9).
5. Old test scripts used the debug binary / read the audit log as the user → updated.
6. Disk-full on the dev machine broke linking (environmental; regenerable artifacts removed).

## Requires real hardware (NOT tested)

- ATA Secure Erase / Enhanced Secure Erase on real SATA SSDs/HDDs; NVMe Sanitize/Format with secure erase; TRIM/discard behaviour on physical flash.
- SMART/health on physical disks; real USB removable-media behaviour; SED/OPAL.
- Performance on real hardware (virtual disk numbers are noisy: `docs/BENCHMARK.md` was not regenerated).

## Known limits / honesty notes

- CI workflows exist but have never been executed (no remote).
- Windows helper channel is loopback TCP + token (weaker than Linux SO_PEERCRED).
- Privilege elevation of the helper from the GUI (pkexec / UAC) is not implemented yet (phase 9).
- Windows deep scan of a whole 20 GB raw disk takes > 50 min on the VM; tests use `--size`.
- Overwrite-based erasure cannot guarantee destruction on SSDs with wear levelling / over-provisioning; the tool says so in certificates and docs.

## Phase 9 additions (packaging)

| Check | Result |
|---|---|
| Linux `phase9.sh`: .deb layout/deps, polkit policy bound to helper, GUI without config launches helper via pkexec (shim), dry-run default, per-user socket, token not on cmdline, audit entry | **13/13** |
| Windows `phase9.sh`: silent install of NSIS setup on the VM, files + WebView2Loader, uninstall registry entry, installed helper token-file/announce-file launch, GUI on desktop, silent uninstall | **11/11** |
| Re-run after 1.0.0 bump: unit tests 113/113, clippy clean, Linux phase6 32/32, phase7 4/4 | pass |

Bugs found: helper panicked on invalid stdout when started hidden/elevated (fixed: announce file first, no panics on stdout); `id -u` returned the
effective uid (relay now reads the real uid and refuses to run as root); NSIS wrote the uninstall key to the 32-bit registry view (fixed).
