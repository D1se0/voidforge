export interface Partition { index: number; size_bytes: number; fs?: string | null; label?: string | null; mountpoints: string[]; is_efi?: boolean }
export interface Device {
  id: string; path: string; model: string; serial?: string | null; size_bytes: number; bus: string;
  rotational?: boolean | null; removable: boolean; partitions: Partition[];
  protected: boolean; protection_reasons: unknown[]; releasable: boolean;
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
  | { kind: "format"; device_id: string; template?: string; table?: string; parts?: string[]; full: boolean; release: boolean };

/** Everything the UI needs from the privileged helper. Implemented by the Tauri relay and by an in-browser mock. */
export interface Backend {
  name: "tauri" | "mock";
  call(req: Record<string, unknown>): Promise<Reply>;
  onEvent(cb: (e: HelperEvent) => void): () => void;
}
