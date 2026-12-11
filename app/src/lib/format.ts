export function fmtBytes(n: number): string {
  const u = ["B", "KiB", "MiB", "GiB", "TiB"];
  let i = 0, v = n;
  while (v >= 1024 && i < u.length - 1) { v /= 1024; i++; }
  return `${v >= 100 || i === 0 ? v.toFixed(0) : v.toFixed(1)} ${u[i]}`;
}
export function fmtEta(s?: number | null): string {
  if (s == null || !isFinite(s)) return "—";
  const h = Math.floor(s / 3600), m = Math.floor((s % 3600) / 60), x = Math.floor(s % 60);
  return h ? `${h}h ${m}m` : m ? `${m}m ${x}s` : `${x}s`;
}
/** Confirmation phrases accepted by the helper: disk id or last 4 chars of the serial (case-insensitive). */
export function confirmationTokens(id: string, serial?: string | null): string[] {
  const t = [id.toUpperCase()];
  if (serial && serial.length >= 4) t.push(serial.slice(-4).toUpperCase());
  return t;
}
export function phraseMatches(typed: string, id: string, serial?: string | null): boolean {
  return confirmationTokens(id, serial).includes(typed.trim().toUpperCase());
}

/** The helper serialises protection reasons as {"kind":"efi_partition","detail":1} (detail optional); older shapes are tolerated. */
export function reasonText(r: unknown): string {
  if (typeof r === "string") return r;
  if (r && typeof r === "object" && "kind" in r) {
    const o = r as { kind: string; detail?: unknown };
    return o.detail === undefined || o.detail === null ? o.kind : `${o.kind}(${typeof o.detail === "object" ? JSON.stringify(o.detail) : String(o.detail)})`;
  }
  if (r && typeof r === "object") {
    const [k, v] = Object.entries(r as Record<string, unknown>)[0] ?? ["?", ""];
    return v === null || v === "" || v === undefined ? k : `${k}(${typeof v === "object" ? JSON.stringify(v) : String(v)})`;
  }
  return String(r);
}
