export interface Partition { index: number; size_bytes: number; fs?: string | null; label?: string | null; mountpoints: string[]; is_efi?: boolean }
export interface Device {
  id: string; path: string; model: string; serial?: string | null; size_bytes: number; bus: string;
  rotational?: boolean | null; removable: boolean; partitions: Partition[];
  protected: boolean; protection_reasons: unknown[]; releasable: boolean;
  profile?: Profile;
}
export type DiskKind = "hdd" | "ssd" | "nvme" | "usb_flash" | "usb_hdd" | "sd_card" | "virtual" | "file_backed" | "unknown";
export interface Advice { level: "good" | "info" | "warn"; code: string }
export interface Profile {
  kind: DiskKind; tags: string[]; recommended_wipe: string; recommended_hw?: string | null; discouraged_wipe: string[];
  wipe: Advice[]; format: Advice[]; recover: Advice[];
}
export interface HealthAttr { id: number; name: string; value?: number | null; worst?: number | null; threshold?: number | null; raw: string; failing: boolean }
export interface Health {
  available: boolean; source: string; reason?: string | null; overall: "ok" | "warning" | "failing" | "unknown"; findings: string[];
  temperature_c?: number | null; power_on_hours?: number | null; power_cycles?: number | null; wear_percent?: number | null; spare_percent?: number | null;
  media_errors?: number | null; reallocated_sectors?: number | null; pending_sectors?: number | null; unsafe_shutdowns?: number | null; bytes_written?: number | null;
  attributes: HealthAttr[];
}
export interface Progress {
  pass: number; passes: number; phase: string; pass_label?: string; bytes_done: number; bytes_total: number;
  overall_percent: number; mb_per_s: number; eta_secs?: number | null; failed_blocks?: number; paused?: boolean;
}
export type Reply = { id: number; ok: true; result: any } | { id: number; ok: false; error: { code: string; message: string } };
export type HelperEvent =
  | { event: "progress"; job: number; data: any }
  | { event: "job_done"; job: number; status: string; result: any };
export interface Prepared {
  confirm_id: string; mode: "real" | "dry-run"; device: { id: string; path: string; model: string; size_bytes: number };
  summary: string[]; type_to_confirm: string; min_delay_secs: number; expires_in_secs: number;
}
export type Action =
  | { kind: "wipe"; device_id: string; method: string; verify: string; release: boolean; cert_dir?: string }
  | { kind: "format"; device_id: string; template?: string; table?: string; parts?: string[]; full: boolean; release: boolean; mount?: boolean };

/** Everything the UI needs from the privileged helper. Implemented by the Tauri relay and by an in-browser mock. */
export interface Backend {
  name: "tauri" | "mock";
  call(req: Record<string, unknown>): Promise<Reply>;
  onEvent(cb: (e: HelperEvent) => void): () => void;
  /** Restarts the privileged helper in real or dry-run mode (the OS asks for the administrator password / UAC). */
  setMode(real: boolean, password?: string): Promise<void>;
  /** Is a privileged helper running, and which ways of starting one this machine offers (polkit / sudo / uac). */
  elevation(): Promise<Elevation>;
  /** Starts the privileged helper. Rejects with a stable code (`wrong_password`, `cancelled`, `no_agent`...). */
  elevate(method: string, password?: string): Promise<void>;
  /** Closes the application. */
  quit(): Promise<void>;
  /** Where the app may write certificates, sessions and recovered files. */
  info(): Promise<{ out_root: string; platform: string }>;
}

/** Cell classes of a surface inspection: 0 = all zero, 1 = all 0xFF, s = sparse/low entropy, d = high-entropy data, ? = unreadable. */
export type CellClass = "0" | "1" | "s" | "d" | "?";
export interface Sample { label: string; offset: number; hex: string; ascii: string }
export interface InspectReport {
  total_bytes: number; cell_bytes: number; cells: string; zero_bytes: number; ones_bytes: number; other_bytes: number; unreadable_bytes: number;
  zero_percent: number; all_zero: boolean; entropy_bits: number; sha256: string | null; first_nonzero: number | null; samples: Sample[]; cancelled: boolean;
}
export interface FoundFile {
  id: number; name: string; path: string; kind: string; size: number; quality: number; deleted: boolean; origin: "fs" | "carve" | "Fs" | "Carve";
  modified_unix?: number | null; extents?: { offset: number; len: number }[]; note?: string;
}

/** Volumes the helper mounted (Linux) or gave a drive letter (Windows) after a format. */
export interface MountedVolume { partition: number; device: string; mountpoint: string; fs: string }
export interface Elevation { ready: boolean; externally_managed?: boolean; platform: string; methods: string[]; method?: string | null; real?: boolean; is_root?: boolean }
