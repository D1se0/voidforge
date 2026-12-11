# VoidForge GUI (phase 7)

Tauri 2 (Rust, **unprivileged**) + React 18 + TypeScript + Vite + Tailwind + Framer Motion. Theme: forge / cyber-industrial dark.

```
React UI ──invoke──> Tauri relay (app/src-tauri) ──JSONL──> voidforge-helper (privileged) ──> disks
```

* The web view only ever calls one command, `helper_call`. The relay validates each request with the helper's own parser,
  injects the token (read from `VOIDFORGE_HELPER_TOKEN_FILE`, never exposed to the web content) and forwards events.
  Tauri capabilities are `core:default` only: no fs, shell or http plugin.
* Connection: `VOIDFORGE_HELPER_SOCKET` (Unix socket) or `VOIDFORGE_HELPER_ADDR` (`127.0.0.1:port`).
* Screens: Devices, Secure wipe wizard, Format wizard, Recovery, Activity. ES/EN. Protected disks are not selectable and the
  UI has no way to ask for an override (the protocol has none).
* Wipe/format flow: device → options → **review** (helper `prepare` re-checks the guard) → **confirm** (checkbox + typing the
  disk id or serial tail + cancellable countdown, also enforced by the helper) → live run with progress and disk heat map.
* In a plain browser (dev server, Storybook, screenshots, tests) a mock helper with the same message shapes is used.

## Commands
```
cd app && npm install
npm run dev                 # browser + mock helper
npm test                    # vitest (7 tests)
npm run a11y                # axe-core WCAG A/AA on every screen (needs `npm run build` first)
npm run screenshots         # -> docs/screenshots
npm run storybook           # component stories
(cd src-tauri && cargo build --release --features custom-protocol)   # desktop binary
tests/integration/linux/phase7.sh   # real binary + real helper under Xvfb
```
