import type { Backend, Device, HelperEvent, Reply } from "./types";

const GiB = 1 << 30;
export const MOCK_DEVICES: Device[] = [
  { id: "DISK-0", path: "/dev/nvme0n1", model: "Forge NVMe 512", serial: "SYS0000AAAA", size_bytes: 512 * GiB, bus: "nvme", rotational: false, removable: false,
    partitions: [{ index: 1, size_bytes: 512 << 20, fs: "vfat", mountpoints: ["/boot/efi"], is_efi: true }, { index: 2, size_bytes: 500 * GiB, fs: "ext4", mountpoints: ["/"] }],
    protected: true, protection_reasons: ["OsSystemFlag", "EfiPartition(1)", "SystemMount(\"/\")"], releasable: false },
  { id: "DISK-1", path: "/dev/sdb", model: "Test Disk 20G", serial: "TST1234WXYZ", size_bytes: 20 * GiB, bus: "virtual", rotational: false, removable: false,
    partitions: [{ index: 1, size_bytes: 20 * GiB - (1 << 20), fs: "ntfs", label: "Data", mountpoints: [] }], protected: false, protection_reasons: [], releasable: true },
  { id: "DISK-2", path: "/dev/sdc", model: "USB Flash 64G", serial: "USB98765FEDC", size_bytes: 64 * GiB, bus: "usb", rotational: false, removable: true,
    partitions: [{ index: 1, size_bytes: 64 * GiB - (1 << 20), fs: "exfat", label: "STICK", mountpoints: ["/media/stick"] }], protected: false, protection_reasons: [], releasable: true },
];

/** In-browser stand-in for the helper (dev server, screenshots, Storybook, tests). Same message shapes as the real protocol. */
export function createMock(opts: { speedMiBs?: number; delaySecs?: number } = {}): Backend {
  const listeners = new Set<(e: HelperEvent) => void>();
  const emit = (e: HelperEvent) => listeners.forEach((l) => l(e));
  let nextJob = 1;
  const pending = new Map<string, { device: Device; at: number }>();
  const jobs = new Map<number, { cancelled: boolean }>();
  const ok = (id: number, result: unknown): Reply => ({ id, ok: true, result });
  const err = (id: number, code: string, message: string): Reply => ({ id, ok: false, error: { code, message } });
  const delay = opts.delaySecs ?? 3;
  let n = 0;

  return {
    name: "mock",
    onEvent(cb) { listeners.add(cb); return () => listeners.delete(cb); },
    async call(req: any) {
      const id = ++n;
      await new Promise((r) => setTimeout(r, 30));
      switch (req.op) {
        case "hello": return ok(id, { protocol: 1, mode: "dry-run", test_mode: true, min_confirm_delay_secs: delay });
        case "list_devices": return ok(id, { devices: MOCK_DEVICES });
        case "prepare": {
          const d = MOCK_DEVICES.find((x) => x.id === req.action.device_id);
          if (!d) return err(id, "not_found", "no such device");
          if (d.protected) return err(id, "forbidden", `device ${d.id} is protected (${d.protection_reasons.join(", ")}); refusing`);
          const cid = Array.from({ length: 32 }, () => "0123456789abcdef"[Math.floor(Math.random() * 16)]).join("");
          pending.set(cid, { device: d, at: Date.now() });
          return ok(id, { confirm_id: cid, mode: "dry-run", device: { id: d.id, path: d.path, model: d.model, size_bytes: d.size_bytes },
            summary: [`ERASE ALL DATA on ${d.id} (${d.model})`, "DRY-RUN: nothing will be written"], type_to_confirm: d.id, min_delay_secs: delay, expires_in_secs: 120 });
        }
        case "execute": {
          const p = pending.get(req.confirm_id);
          if (!p) return err(id, "not_found", "unknown or already used confirmation");
          if (Date.now() - p.at < delay * 1000) return err(id, "too_early", "the confirmation countdown has not finished");
          pending.delete(req.confirm_id);
          const typed = String(req.typed).toUpperCase();
          if (!req.acknowledged || ![p.device.id, (p.device.serial ?? "").slice(-4).toUpperCase()].includes(typed)) return err(id, "forbidden", "confirmation phrase does not match");
          const job = nextJob++; jobs.set(job, { cancelled: false });
          const total = p.device.size_bytes; const rate = (opts.speedMiBs ?? 4096) * (1 << 20); let done = 0, tick = 0;
          const timer = setInterval(() => {
            const st = jobs.get(job)!;
            tick++; done = Math.min(total, done + rate / 4);
            const pct = (done / total) * 100;
            emit({ event: "progress", job, data: { pass: 1, passes: 1, phase: "writing", bytes_done: done, bytes_total: total, overall_percent: pct, mb_per_s: rate / 1e6, eta_secs: (total - done) / rate, failed_blocks: 0 } });
            if (st.cancelled || done >= total) { clearInterval(timer); emit({ event: "job_done", job, status: st.cancelled ? "cancelled" : "completed", result: {} }); }
          }, 250);
          return ok(id, { job_id: job, mode: "dry-run" });
        }
        case "cancel": { const j = jobs.get(req.job_id); if (j) j.cancelled = true; return ok(id, { cancelling: true }); }
        case "jobs": return ok(id, { jobs: [] });
        case "recover_scan": case "recover_extract": case "image": {
          const job = nextJob++;
          setTimeout(() => emit({ event: "job_done", job, status: "completed", result: { files: 3 } }), 600);
          return ok(id, { job_id: job });
        }
        case "recover_list": return ok(id, { total: 3, partitions: [], warnings: [], files: [
          { id: 1, name: "holiday.jpg", kind: "jpg", size: 2403311, quality: 100, deleted: true, origin: "Fs" },
          { id: 2, name: "report.pdf", kind: "pdf", size: 812004, quality: 95, deleted: true, origin: "Fs" },
          { id: 3, name: "carved_0001.mp3", kind: "mp3", size: 5120000, quality: 70, deleted: false, origin: "Carve" } ] });
        default: return ok(id, {});
      }
    },
  };
}
