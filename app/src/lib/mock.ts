import type { Advice, Backend, Device, FoundFile, Health, HelperEvent, Profile, Reply } from "./types";
import { SAMPLE_PNG_B64 } from "./sample-png";

const GiB = 1 << 30;
const A = (level: Advice["level"], code: string): Advice => ({ level, code });
const SOLID = ["gutmann", "dod", "dod-ece", "schneier", "hmg-enhanced"];
export const PROFILES: Record<string, Profile> = {
  nvme: { kind: "nvme", tags: ["NVMe", "flash", "TRIM", "wear-levelling"], recommended_wipe: "zero", recommended_hw: "nvme-sanitize-block", discouraged_wipe: SOLID,
    wipe: [A("warn", "ssd_overwrite_unreliable"), A("good", "nvme_prefer_sanitize"), A("info", "ssd_multipass_wears"), A("info", "ssd_verify_after")], format: [A("info", "ssd_quick_format_trim")], recover: [A("warn", "ssd_trim_kills_recovery")] },
  virtual: { kind: "virtual", tags: ["virtual"], recommended_wipe: "zero", recommended_hw: null, discouraged_wipe: SOLID,
    wipe: [A("info", "virtual_thin_provisioned"), A("info", "virtual_one_pass_enough")], format: [], recover: [A("good", "hdd_recover_good")] },
  usb_flash: { kind: "usb_flash", tags: ["removable", "USB", "flash", "wear-levelling"], recommended_wipe: "zero", recommended_hw: null, discouraged_wipe: ["gutmann", "dod-ece", "schneier"],
    wipe: [A("warn", "flash_overwrite_unreliable"), A("info", "flash_two_passes_verify"), A("info", "flash_destroy_if_sensitive")], format: [A("info", "flash_quick_format_ok")], recover: [A("good", "flash_recover_often_possible")] },
  hdd: { kind: "hdd", tags: ["HDD", "magnetic", "SATA"], recommended_wipe: "zero", recommended_hw: null, discouraged_wipe: [],
    wipe: [A("good", "hdd_overwrite_effective"), A("info", "hdd_single_pass_enough"), A("info", "hdd_slow_large")], format: [A("info", "hdd_full_format_checks_surface")], recover: [A("good", "hdd_recover_good")] },
};
export const MOCK_DEVICES: Device[] = [
  { id: "DISK-0", path: "/dev/nvme0n1", model: "Forge NVMe 512", serial: "SYS0000AAAA", size_bytes: 512 * GiB, bus: "nvme", rotational: false, removable: false,
    partitions: [{ index: 1, size_bytes: 512 << 20, fs: "vfat", mountpoints: ["/boot/efi"], is_efi: true }, { index: 2, size_bytes: 500 * GiB, fs: "ext4", mountpoints: ["/"] }],
    protected: true, protection_reasons: ["OsSystemFlag", "EfiPartition(1)", "SystemMount(\"/\")"], releasable: false, profile: PROFILES.nvme },
  { id: "DISK-1", path: "/dev/sdb", model: "Test Disk 20G", serial: "TST1234WXYZ", size_bytes: 20 * GiB, bus: "virtual", rotational: false, removable: false,
    partitions: [{ index: 1, size_bytes: 20 * GiB - (1 << 20), fs: "ntfs", label: "Data", mountpoints: [] }], protected: false, protection_reasons: [], releasable: true, profile: PROFILES.virtual },
  { id: "DISK-2", path: "/dev/sdc", model: "USB Flash 64G", serial: "USB98765FEDC", size_bytes: 64 * GiB, bus: "usb", rotational: false, removable: true,
    partitions: [{ index: 1, size_bytes: 64 * GiB - (1 << 20), fs: "exfat", label: "STICK", mountpoints: ["/media/stick"] }],
    protected: true, protection_reasons: [{ kind: "in_use", detail: "/media/stick" }], releasable: true, profile: PROFILES.usb_flash },
];
/** A disk that "gets plugged in" while the app is running (hot-plug demo / tests): an ageing SATA HDD with warnings. */
export const HOTPLUG_DEVICE: Device = { id: "DISK-3", path: "/dev/sdd", model: "WDC WD10EZEX 1TB", serial: "WD-WCC3F0HOTPL", size_bytes: 931 * GiB, bus: "sata", rotational: true, removable: false,
  partitions: [{ index: 1, size_bytes: 931 * GiB - (1 << 20), fs: "ntfs", label: "Backup", mountpoints: [] }], protected: false, protection_reasons: [], releasable: true, profile: PROFILES.hdd };
const HEALTHS: Record<string, Health> = {
  "DISK-0": { available: true, source: "smartctl", overall: "ok", findings: [], temperature_c: 38, power_on_hours: 3120, power_cycles: 412, wear_percent: 3, spare_percent: 100, media_errors: 0, unsafe_shutdowns: 11, bytes_written: 18_400_000_000_000, attributes: [] },
  "DISK-1": { available: false, source: "smartctl", reason: "this drive does not expose SMART (virtual disk, some USB bridges or RAID)", overall: "unknown", findings: [], attributes: [] },
  "DISK-2": { available: false, source: "smartctl", reason: "this drive does not expose SMART (virtual disk, some USB bridges or RAID)", overall: "unknown", findings: [], attributes: [] },
  "DISK-3": { available: true, source: "smartctl", overall: "warning", findings: ["pending_sectors", "reallocated_sectors"], temperature_c: 41, power_on_hours: 38210, power_cycles: 2210, reallocated_sectors: 120, pending_sectors: 8, wear_percent: undefined,
    attributes: [{ id: 5, name: "Reallocated_Sector_Ct", value: 88, worst: 88, threshold: 36, raw: "120", failing: false }, { id: 9, name: "Power_On_Hours", value: 56, worst: 56, threshold: 0, raw: "38210", failing: false }, { id: 197, name: "Current_Pending_Sector", value: 100, worst: 100, threshold: 0, raw: "8", failing: false }, { id: 194, name: "Temperature_Celsius", value: 59, worst: 40, threshold: 0, raw: "41", failing: false }] },
};
export type MockBackend = Backend & { plug(): void; unplug(): void; quitCalls: number };

const T = (s: string) => btoa(s);
const MOCK_FILES: FoundFile[] = [
  ...["0001", "0002", "0003", "0004", "0005", "0006"].map((n, i) => ({ id: 10 + i, name: `IMG_${n}.jpg`, path: "/Fotos/Vacaciones/" + `IMG_${n}.jpg`, kind: "jpg", size: 2_400_000 + i * 91_000, quality: 100 - i * 3, deleted: true, origin: "Fs" as const, modified_unix: 1_700_000_000 + i * 86400 })),
  { id: 20, name: "boda.png", path: "/Fotos/Eventos/boda.png", kind: "png", size: 1_204_000, quality: 98, deleted: true, origin: "Fs", modified_unix: 1_690_000_000 },
  { id: 21, name: "contrato.pdf", path: "/Documentos/Trabajo/contrato.pdf", kind: "pdf", size: 812_004, quality: 95, deleted: true, origin: "Fs", modified_unix: 1_695_000_000 },
  { id: 22, name: "presupuesto.xlsx", path: "/Documentos/Trabajo/presupuesto.xlsx", kind: "xlsx", size: 98_330, quality: 90, deleted: true, origin: "Fs", modified_unix: 1_696_000_000 },
  { id: 23, name: "notas.txt", path: "/Documentos/notas.txt", kind: "txt", size: 1_024, quality: 100, deleted: true, origin: "Fs", modified_unix: 1_697_000_000 },
  { id: 24, name: "tesis_final.docx", path: "/Documentos/Universidad/tesis_final.docx", kind: "docx", size: 5_402_113, quality: 72, deleted: true, origin: "Fs", modified_unix: 1_680_000_000 },
  { id: 30, name: "cancion.mp3", path: "/Musica/cancion.mp3", kind: "mp3", size: 5_120_000, quality: 88, deleted: false, origin: "Fs", modified_unix: 1_650_000_000 },
  { id: 31, name: "backup.zip", path: "/Backups/backup.zip", kind: "zip", size: 48_000_000, quality: 60, deleted: true, origin: "Fs", modified_unix: 1_640_000_000, extents: [{ offset: 1, len: 1 }, { offset: 9, len: 1 }] },
  ...["0001", "0002", "0003"].map((n, i) => ({ id: 40 + i, name: `carved_${n}.jpg`, path: "", kind: "jpg", size: 640_000 + i * 12_000, quality: 70 - i * 10, deleted: false, origin: "Carve" as const })),
  { id: 50, name: "carved_0004.mp4", path: "", kind: "mp4", size: 22_000_000, quality: 55, deleted: false, origin: "Carve" },
  { id: 51, name: "carved_0005.sqlite", path: "", kind: "sqlite", size: 262_144, quality: 80, deleted: false, origin: "Carve" },
];

/** Deterministic pseudo-random for stable visuals. */
function rng(seed: number) { let x = seed || 1; return () => { x ^= x << 13; x ^= x >>> 17; x ^= x << 5; return ((x >>> 0) % 10000) / 10000; }; }

/** Surface map of a disk that still holds data: filesystem structures, used extents, sparse regions, free space. */
export function dirtyMap(cells: number, seed = 7): string {
  const r = rng(seed); let s = ""; let mode = "d";
  for (let i = 0; i < cells; i++) {
    if (r() < 0.07) mode = (["d", "d", "s", "0", "0"] as const)[Math.floor(r() * 5)];
    const c = i < 3 ? "d" : mode;
    s += c === "0" && r() < 0.05 ? "s" : c;
  }
  return s;
}

/** In-browser stand-in for the helper (dev server, screenshots, Storybook, tests). Same message shapes as the real protocol. */
/** `elevated: false` simulates a fresh start: the helper is not running until `elevate()` succeeds (sudo password: "secret"). */
export function createMock(opts: { speedMiBs?: number; delaySecs?: number; tickMs?: number; elevated?: boolean; methods?: string[]; polkit?: "ok" | "cancel" | "no_agent"; platform?: string; real?: boolean } = {}): MockBackend {
  let quitCalls = 0;
  let elevated = opts.elevated ?? true;
  let method: string | null = elevated ? "polkit" : null;
  const methods = opts.methods ?? ["polkit", "sudo"];
  let devs: Device[] = [...MOCK_DEVICES];
  const listeners = new Set<(e: HelperEvent) => void>();
  const emit = (e: HelperEvent) => listeners.forEach((l) => l(e));
  let nextJob = 1;
  let mode: "dry-run" | "real" = opts.real ? "real" : "dry-run";
  const pending = new Map<string, { device: Device; at: number; method: string; action: any }>();
  const jobs = new Map<number, { cancelled: boolean }>();
  const wiped = new Map<string, string>(); // device id → method that last cleaned it (zero ⇒ verifies as all zero)
  const ok = (id: number, result: unknown): Reply => ({ id, ok: true, result });
  const err = (id: number, code: string, message: string): Reply => ({ id, ok: false, error: { code, message } });
  const delay = opts.delaySecs ?? 3;
  const tick = opts.tickMs ?? 250;
  let n = 0;
  const finishLater = (job: number, result: unknown, ms: number) => setTimeout(() => emit({ event: "job_done", job, status: "completed", result }), ms);

  return {
    name: "mock",
    plug() { if (!devs.some((d) => d.id === HOTPLUG_DEVICE.id)) devs = [...devs, HOTPLUG_DEVICE]; },
    unplug() { devs = devs.filter((d) => d.id !== HOTPLUG_DEVICE.id); },
    onEvent(cb) { listeners.add(cb); return () => listeners.delete(cb); },
    async setMode(real, password) {
      if (method === "sudo" && password !== "secret") throw "wrong_password";
      await new Promise((r) => setTimeout(r, 400)); mode = real ? "real" : "dry-run";
    },
    async elevation() { return { ready: elevated, platform: "linux", methods, method, real: mode === "real", is_root: false }; },
    async elevate(m, password) {
      await new Promise((r) => setTimeout(r, 350));
      if (!methods.includes(m)) throw "tool_missing: not installed";
      if (m === "polkit") { if (opts.polkit === "cancel") throw "cancelled"; if (opts.polkit === "no_agent") throw "no_agent"; }
      if (m === "sudo" && password !== "secret") throw "wrong_password";
      elevated = true; method = m;
    },
    async quit() { quitCalls++; },
    get quitCalls() { return quitCalls; },
    async info() { return { out_root: opts.platform === "windows" ? "C:\\Users\\user\\VoidForge" : "/home/user/VoidForge", platform: opts.platform ?? "linux" }; },
    async call(req: any) {
      const id = ++n;
      await new Promise((r) => setTimeout(r, 30));
      switch (req.op) {
        case "hello": if (!elevated) throw "not_elevated"; return ok(id, { protocol: 1, mode, test_mode: true, min_confirm_delay_secs: delay });
        case "list_devices": return ok(id, { devices: devs });
        case "health": { const h = HEALTHS[req.device_id]; return h ? ok(id, { health: h }) : err(id, "not_found", `no such device: ${req.device_id}`); }
        case "hw_report": {
          const d = devs.find((x) => x.id === req.device_id); if (!d) return err(id, "not_found", `no such device: ${req.device_id}`);
          const report = { report: "voidforge-hardware-report", device: { model: d.model, size_bytes: d.size_bytes, bus: d.bus }, profile: d.profile, health: HEALTHS[d.id] };
          return ok(id, { report, markdown: `# Hardware report: ${d.model}\n`, saved: req.out_dir ? { json: `${req.out_dir}/hw-${d.id}.json`, markdown: `${req.out_dir}/hw-${d.id}.md` } : null });
        }
        case "prepare": {
          const d = devs.find((x) => x.id === req.action.device_id);
          if (!d) return err(id, "not_found", "no such device");
          if (d.protected && !(req.action.release && d.releasable)) return err(id, "forbidden", `device ${d.id} is protected (${d.protection_reasons.map((r) => JSON.stringify(r)).join(", ")}); refusing`);
          const cid = Array.from({ length: 32 }, () => "0123456789abcdef"[Math.floor(Math.random() * 16)]).join("");
          pending.set(cid, { device: d, at: Date.now(), method: req.action.method ?? "format", action: req.action });
          return ok(id, { confirm_id: cid, mode, device: { id: d.id, path: d.path, model: d.model, size_bytes: d.size_bytes },
            summary: [`ERASE ALL DATA on ${d.id} (${d.model})`, mode === "real" ? "REAL: the disk will be modified" : "DRY-RUN: nothing will be written", ...(req.action.kind === "format" ? [req.action.mount ? "when done: mount the new volume(s) for you" : "when done: leave the new volume(s) unmounted"] : [])], type_to_confirm: d.id, min_delay_secs: delay, expires_in_secs: 120 });
        }
        case "execute": {
          const p = pending.get(req.confirm_id);
          if (!p) return err(id, "not_found", "unknown or already used confirmation");
          if (Date.now() - p.at < delay * 1000) return err(id, "too_early", "the confirmation countdown has not finished");
          pending.delete(req.confirm_id);
          const typed = String(req.typed).toUpperCase();
          if (!req.acknowledged || ![p.device.id, (p.device.serial ?? "").slice(-4).toUpperCase()].includes(typed)) return err(id, "forbidden", "confirmation phrase does not match");
          const job = nextJob++; jobs.set(job, { cancelled: false });
          const total = p.device.size_bytes; const rate = (opts.speedMiBs ?? 4096) * (1 << 20); let done = 0;
          const timer = setInterval(() => {
            const st = jobs.get(job)!;
            done = Math.min(total, done + rate / 4);
            const pct = (done / total) * 100;
            emit({ event: "progress", job, data: { pass: 1, passes: 1, phase: "writing", bytes_done: done, bytes_total: total, overall_percent: pct, mb_per_s: rate / 1e6, eta_secs: (total - done) / rate, failed_blocks: 0 } });
            if (st.cancelled || done >= total) {
              clearInterval(timer);
              let result: unknown = {};
              if (!st.cancelled && mode === "real") {
                wiped.set(p.device.id, p.method);
                const a = p.action;
                if (a.kind === "format") {
                  const part = String(a.parts?.[0] ?? "ext4:rest"); const [fs, , label] = part.split(":");
                  const mp = a.mount ? `/run/media/user/${label || "partition1"}` : null;
                  devs = devs.map((x) => (x.id === p.device.id ? { ...x, partitions: [{ index: 1, size_bytes: x.size_bytes - (2 << 20), fs, label: label || null, mountpoints: mp ? [mp] : [] }] } : x));
                  result = { report: { dry_run: false, commands: [], mismatches: [], verified: true, mounted: mp ? [{ partition: 1, device: `${p.device.path}1`, mountpoint: mp, fs }] : [] } };
                } else devs = devs.map((x) => (x.id === p.device.id ? { ...x, partitions: [] } : x)); // a wiped disk has nothing left to mount
              }
              emit({ event: "job_done", job, status: st.cancelled ? "cancelled" : "completed", result });
            }
          }, tick);
          return ok(id, { job_id: job, mode });
        }
        case "cancel": { const j = jobs.get(req.job_id); if (j) j.cancelled = true; return ok(id, { cancelling: true }); }
        case "jobs": return ok(id, { jobs: [] });
        case "inspect": {
          const devId = req.source?.device_id as string | undefined;
          const d = devs.find((x) => x.id === devId) ?? devs[1];
          const cells: number = req.cells ?? 1024;
          const clean = wiped.get(d.id) === "zero";
          const map = clean ? "0".repeat(cells) : wiped.has(d.id) ? "d".repeat(cells) : dirtyMap(cells, d.id.length * 31 + (d.id.codePointAt(5) ?? 1));
          const job = nextJob++; jobs.set(job, { cancelled: false });
          const total = d.size_bytes; const per = Math.max(1, Math.round(cells / 40)); let i = 0;
          const timer = setInterval(() => {
            const st = jobs.get(job)!;
            const next = Math.min(cells, i + per);
            emit({ event: "progress", job, data: { phase: "inspect", done: (next / cells) * total, total, overall_percent: (next / cells) * 100, cells_from: i, cells: map.slice(i, next) } });
            i = next;
            if (st.cancelled || i >= cells) {
              clearInterval(timer);
              const count = (c: string) => [...map].filter((x) => x === c).length;
              const zero = count("0") / cells, ones = count("1") / cells;
              const first = map.indexOf("0") === 0 && clean ? null : Math.floor((map.search(/[^0]/) / cells) * total);
              const hex = (b: number[]) => b.map((x) => x.toString(16).padStart(2, "0")).join(" ");
              const zeros = Array(64).fill(0), mbr = [0xeb, 0x52, 0x90, 0x4e, 0x54, 0x46, 0x53, 0x20, 0x20, 0x20, 0x20, 0, 0x10, 0x01, 0, 0, ...Array(46).fill(0).map((_, k) => (k * 37) & 255)];
              emit({ event: "job_done", job, status: st.cancelled ? "cancelled" : "completed", result: { report: {
                total_bytes: total, cell_bytes: Math.ceil(total / cells), cells: map, zero_bytes: Math.round(zero * total), ones_bytes: Math.round(ones * total), other_bytes: Math.round((1 - zero - ones) * total), unreadable_bytes: 0,
                zero_percent: zero * 100, all_zero: clean, entropy_bits: clean ? 0 : 6.1, sha256: clean ? "9f6e6800cfae7749eb6c486619254b9c27a0f7ea5ca5cd3b1a39bd2e1b3d5a5f" : "c0ffee" + "0123456789abcdef".repeat(3).slice(0, 58),
                first_nonzero: first, cancelled: st.cancelled,
                samples: [
                  { label: "Sector 0 (inicio)", offset: 0, hex: hex(clean ? zeros : mbr), ascii: clean ? ".".repeat(64) : ".R.NTFS    ....." },
                  { label: "Centro del disco", offset: Math.floor(total / 2) & ~511, hex: hex(zeros), ascii: ".".repeat(64) },
                  { label: "Último sector", offset: total - 512, hex: hex(zeros), ascii: ".".repeat(64) },
                  ...(clean ? [] : [{ label: "Primer byte distinto de cero", offset: 0, hex: hex(mbr), ascii: ".R.NTFS    ....." }]),
                ] } } });
            }
          }, opts.tickMs ?? 60);
          return ok(id, { job_id: job });
        }
        case "recover_scan": {
          const job = nextJob++; jobs.set(job, { cancelled: false }); let p = 0;
          const timer = setInterval(() => {
            p += 10; const st = jobs.get(job)!;
            emit({ event: "progress", job, data: { phase: p < 50 ? "quick" : "carving", done: p, total: 100, overall_percent: p } });
            if (p >= 100 || st.cancelled) { clearInterval(timer); emit({ event: "job_done", job, status: st.cancelled ? "cancelled" : "completed", result: { files: MOCK_FILES.length, deleted: MOCK_FILES.filter((f) => f.deleted).length, carved: 5 } }); }
          }, opts.tickMs ?? 120);
          return ok(id, { job_id: job });
        }
        case "recover_list": return ok(id, { total: MOCK_FILES.length, partitions: [], warnings: [], files: MOCK_FILES });
        case "recover_preview": {
          const f = MOCK_FILES.find((x) => x.id === req.file_id);
          if (!f) return err(id, "not_found", "no such file in the session");
          const img = ["jpg", "png", "gif", "bmp", "webp"].includes(f.kind);
          const b64 = img ? SAMPLE_PNG_B64 : f.kind === "txt" ? T("Lista de la compra\n- pan\n- leche\n- café\n\nRecordatorio: llamar a Marta el viernes.\n") : T("%PDF-1.4\n1 0 obj<</Type/Catalog>>endobj\n" + "x".repeat(300));
          return ok(id, { id: f.id, name: f.name, kind: f.kind, size: f.size, bytes: atob(b64).length, truncated: !img && f.kind !== "txt", base64: b64 });
        }
        case "recover_extract": {
          const job = nextJob++; jobs.set(job, { cancelled: false });
          const sel = MOCK_FILES.filter((f) => !req.ids || req.ids.includes(f.id)); let i = 0;
          const timer = setInterval(() => {
            const st = jobs.get(job)!; i++;
            const f = sel[Math.min(i, sel.length) - 1];
            emit({ event: "progress", job, data: { phase: "extract", overall_percent: (i / Math.max(1, sel.length)) * 100, files_done: i, files_total: sel.length, current: f?.name ?? "", ok: true } });
            if (i >= sel.length || st.cancelled) { clearInterval(timer); emit({ event: "job_done", job, status: st.cancelled ? "cancelled" : "completed", result: { extracted: i, failed: 0, source_unchanged: req.verify_source ? true : null, source_sha256: "ab12" + "cd34".repeat(15), destination: req.dest } }); }
          }, opts.tickMs ?? 180);
          return ok(id, { job_id: job });
        }
        case "image": { const job = nextJob++; finishLater(job, { image: req.dest }, 600); return ok(id, { job_id: job }); }
        default: return ok(id, {});
      }
    },
  };
}
