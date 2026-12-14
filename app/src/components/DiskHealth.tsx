import { useState } from "react";
import { motion } from "framer-motion";
import type { Device, Health } from "../lib/types";
import { useApp } from "../lib/state";
import { useI18n, type Key } from "../lib/i18n";
import { fmtBytes } from "../lib/format";
import { findingKey } from "../lib/profile";
import { Badge } from "./ui";

const tones = { ok: "ok", warning: "ember", failing: "danger", unknown: "muted" } as const;

function Bar({ label, value, max = 100, good = "high", unit = "%" }: { label: string; value: number; max?: number; good?: "high" | "low"; unit?: string }) {
  const pct = Math.max(0, Math.min(100, (value / max) * 100));
  const bad = good === "high" ? pct < 15 : pct > 85;
  return (
    <div>
      <div className="flex justify-between font-mono text-xs"><span className="label">{label}</span><span className={bad ? "text-danger-400" : "text-steel-200"}>{value}{unit}</span></div>
      <div role="meter" aria-label={label} aria-valuemin={0} aria-valuemax={max} aria-valuenow={value} className="mt-1 h-2 overflow-hidden rounded-sm bg-carbon-700">
        <motion.div initial={{ width: 0 }} animate={{ width: `${pct}%` }} transition={{ duration: 0.8, ease: "easeOut" }} className={`h-full ${bad ? "bg-danger-500" : "bg-gradient-to-r from-ember-600 to-ember-300"}`} />
      </div>
    </div>
  );
}

function Fig({ label, value }: { label: string; value: string | number }) {
  return <div className="border border-carbon-600 bg-carbon-800/60 px-3 py-2"><div className="label">{label}</div><div className="font-mono text-base text-steel-200">{value}</div></div>;
}

/** SMART / NVMe health of one disk, loaded on demand (spinning a drive up just to list it would be rude). */
export function DiskHealth({ d }: { d: Device }) {
  const { backend, outRoot } = useApp();
  const { t } = useI18n();
  const [h, setH] = useState<Health | null>(null);
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState<string>();
  const [saved, setSaved] = useState<string>();
  const [showAttrs, setShowAttrs] = useState(false);
  const load = async () => { setBusy(true); setErr(undefined); const r = await backend.call({ op: "health", device_id: d.id }); setBusy(false); if (r.ok) setH(r.result.health); else setErr(r.error.message); };
  const report = async () => {
    setBusy(true); setSaved(undefined);
    const r = await backend.call({ op: "hw_report", device_id: d.id, out_dir: `${outRoot}/reports` });
    setBusy(false);
    if (r.ok) setSaved(r.result.saved?.markdown ?? ""); else setErr(r.error.message);
  };
  return (
    <div className="mt-1 space-y-3 border-l-2 border-carbon-500 bg-carbon-800/40 p-3">
      <div className="flex flex-wrap items-center gap-2">
        <button className="btn-ghost !py-1" disabled={busy} onClick={load}>♥ {busy && !h ? t("health_reading") : t("health_load")}</button>
        <button className="btn-ghost !py-1" disabled={busy} onClick={report}>▤ {t("hw_report")}</button>
        {h && <span className="flex items-center gap-2"><span className="label">{t("health_verdict")}</span><Badge tone={tones[h.overall]}>{t(`hv_${h.overall}` as Key)}</Badge></span>}
      </div>
      {err && <p role="alert" className="text-danger-400">{err}</p>}
      {saved !== undefined && <p role="status" className="font-mono text-xs text-ok-400">{t("hw_saved")} {saved}</p>}
      {h && !h.available && <p className="text-sm text-steel-300">{t("health_unavail")}: {h.reason}</p>}
      {h?.available && (
        <motion.div initial={{ opacity: 0 }} animate={{ opacity: 1 }} className="space-y-3">
          {h.findings.length > 0 && <ul className="space-y-1">{h.findings.map((f) => <li key={f} className="flex gap-2 text-sm text-ember-300"><span aria-hidden>⚠</span>{t(findingKey(f))}</li>)}</ul>}
          <div className="grid gap-3 sm:grid-cols-2">
            {h.wear_percent != null && <Bar label={t("h_wear")} value={h.wear_percent} good="low" />}
            {h.spare_percent != null && <Bar label={t("h_spare")} value={h.spare_percent} good="high" />}
          </div>
          <div className="grid grid-cols-2 gap-2 sm:grid-cols-4">
            {h.temperature_c != null && <Fig label={t("h_temp")} value={`${h.temperature_c} °C`} />}
            {h.power_on_hours != null && <Fig label={t("h_hours")} value={h.power_on_hours.toLocaleString()} />}
            {h.power_cycles != null && <Fig label={t("h_cycles")} value={h.power_cycles.toLocaleString()} />}
            {h.reallocated_sectors != null && <Fig label={t("h_realloc")} value={h.reallocated_sectors} />}
            {h.pending_sectors != null && <Fig label={t("h_pending")} value={h.pending_sectors} />}
            {h.media_errors != null && <Fig label={t("h_media")} value={h.media_errors} />}
            {h.unsafe_shutdowns != null && <Fig label={t("h_unsafe")} value={h.unsafe_shutdowns} />}
            {h.bytes_written != null && <Fig label={t("h_written")} value={fmtBytes(h.bytes_written)} />}
          </div>
          {h.attributes.length > 0 && (
            <div>
              <button className="btn-ghost !py-0.5 !text-xs" aria-expanded={showAttrs} onClick={() => setShowAttrs((x) => !x)}>{t("h_attrs")} ({h.attributes.length}) {showAttrs ? "▴" : "▾"}</button>
              {showAttrs && (
                <table className="mt-2 w-full font-mono text-xs"><thead><tr className="text-left text-steel-400"><th>ID</th><th>Attribute</th><th>Value</th><th>Worst</th><th>Thr</th><th>Raw</th></tr></thead>
                  <tbody>{h.attributes.map((a) => <tr key={a.id} className={a.failing ? "text-danger-400" : "text-steel-200"}><td>{a.id}</td><td>{a.name}</td><td>{a.value ?? "–"}</td><td>{a.worst ?? "–"}</td><td>{a.threshold ?? "–"}</td><td>{a.raw}</td></tr>)}</tbody></table>
              )}
            </div>
          )}
          <p className="font-mono text-[11px] text-steel-400">{t("h_source")}: {h.source}</p>
        </motion.div>
      )}
    </div>
  );
}
