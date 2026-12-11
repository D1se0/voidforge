import { useEffect, useState } from "react";
import { useApp } from "../lib/state";
import { useI18n } from "../lib/i18n";
import { DeviceCard } from "../components/DeviceCard";
import { Badge, Meter } from "../components/ui";
import { Wizard } from "./Wizard";
import { fmtBytes } from "../lib/format";

const field = "mt-1 w-full rounded-sm border border-carbon-500 bg-carbon-900 px-3 py-2 font-mono text-steel-200 focus:border-ember-500";

export function Devices() {
  const { devices, refresh, error } = useApp();
  const { t } = useI18n();
  return (
    <section>
      <div className="mb-4 flex items-center justify-between"><h2 className="font-mono text-xl uppercase tracking-widest text-ember-300">{t("nav_devices")}</h2><button className="btn-ghost" onClick={refresh}>{t("refresh")}</button></div>
      {error && <p role="alert" className="mb-3 text-danger-400">{error}</p>}
      <div className="grid items-start gap-3 lg:grid-cols-2">{devices.map((d) => <DeviceCard key={d.id} d={d} selectable={false} />)}</div>
    </section>
  );
}

export function WipeScreen() {
  const { t } = useI18n();
  const [method, setMethod] = useState("zero");
  const [verify, setVerify] = useState("last");
  const [release, setRelease] = useState(true);
  return (
    <Wizard title={t("nav_wipe")} label="wipe"
      buildAction={(d) => ({ kind: "wipe", device_id: d.id, method, verify, release })}
      options={() => (
        <div className="grid gap-4 md:grid-cols-2">
          <label className="block"><span className="label">{t("method")}</span>
            <select className={field} value={method} onChange={(e) => setMethod(e.target.value)}>
              {["zero", "one", "random", "nist-clear", "dod", "dod-ece", "schneier", "gutmann", "hmg-baseline", "hmg-enhanced", "headers"].map((m) => <option key={m}>{m}</option>)}
            </select></label>
          <label className="block"><span className="label">{t("verify")}</span>
            <select className={field} value={verify} onChange={(e) => setVerify(e.target.value)}>
              <option value="none">{t("verify_none")}</option><option value="last">{t("verify_last")}</option><option value="every">{t("verify_every")}</option><option value="sample:100">sample:100</option>
            </select></label>
          <label className="flex items-center gap-2 md:col-span-2"><input type="checkbox" className="accent-orange-500" checked={release} onChange={(e) => setRelease(e.target.checked)} />{t("release")}</label>
        </div>
      )} />
  );
}

export function FormatScreen() {
  const { t } = useI18n();
  const [template, setTemplate] = useState("usb-universal");
  const [full, setFull] = useState(false);
  return (
    <Wizard title={t("nav_format")} label="format"
      buildAction={(d) => ({ kind: "format", device_id: d.id, template, full, release: true })}
      options={() => (
        <div className="grid gap-4 md:grid-cols-2">
          <label className="block"><span className="label">{t("template")}</span>
            <select className={field} value={template} onChange={(e) => setTemplate(e.target.value)}>
              {["usb-universal", "linux-disk", "windows-disk", "bootable-usb"].map((m) => <option key={m}>{m}</option>)}
            </select></label>
          <label className="flex items-center gap-2 self-end"><input type="checkbox" className="accent-orange-500" checked={full} onChange={(e) => setFull(e.target.checked)} />{t("full_format")}</label>
        </div>
      )} />
  );
}

export function RecoverScreen() {
  const { backend, devices, jobs, trackJob } = useApp();
  const { t } = useI18n();
  const [src, setSrc] = useState("");
  const [files, setFiles] = useState<any[]>([]);
  const [sel, setSel] = useState<Set<number>>(new Set());
  const [dest, setDest] = useState("");
  const [msg, setMsg] = useState<string>();
  const last = jobs[0];
  useEffect(() => { if (!src && devices[0]) setSrc(devices[0].id); }, [devices, src]);
  const session = "/var/tmp/voidforge/session.json";

  const scan = async () => {
    const r = await backend.call({ op: "recover_scan", source: { kind: "device", device_id: src }, session });
    if (!r.ok) return setMsg(r.error.message);
    trackJob(r.result.job_id, "scan " + src);
    setTimeout(async () => { const l = await backend.call({ op: "recover_list", session }); if (l.ok) setFiles(l.result.files); }, 900);
  };
  const extract = async () => {
    const r = await backend.call({ op: "recover_extract", source: { kind: "device", device_id: src }, session, dest, ids: [...sel], verify_source: true });
    setMsg(r.ok ? undefined : r.error.message);
    if (r.ok) trackJob(r.result.job_id, "extract");
  };
  return (
    <section>
      <h2 className="mb-1 font-mono text-xl uppercase tracking-widest text-ember-300">{t("recover_title")}</h2>
      <p className="mb-4 text-signal-400">{t("recover_ro")}</p>
      {msg && <p role="alert" className="mb-3 text-danger-400">{msg}</p>}
      <div className="panel grid gap-4 md:grid-cols-[1fr_auto]">
        <label className="block"><span className="label">{t("step_device")}</span>
          <select className={field} value={src} onChange={(e) => setSrc(e.target.value)}>{devices.map((d) => <option key={d.id} value={d.id}>{d.id} · {d.model} · {fmtBytes(d.size_bytes)}</option>)}</select></label>
        <button className="btn-primary self-end" onClick={scan}>{t("scan")}</button>
      </div>
      {last && <div className="mt-3 flex items-center gap-3"><Meter value={last.progress ? last.progress.bytes_done / Math.max(1, last.progress.bytes_total) * 100 : last.status ? 100 : 0} label={t("progress")} />{last.status && <Badge tone="ok">{last.status}</Badge>}</div>}
      {files.length > 0 && (
        <div className="panel mt-4">
          <div className="label mb-2">{files.length} {t("found")}</div>
          <table className="w-full text-left font-mono text-sm">
            <thead className="text-steel-400"><tr><th className="w-8" /><th>Name</th><th>Type</th><th>Size</th><th>{t("quality")}</th><th /></tr></thead>
            <tbody>{files.map((f) => (
              <tr key={f.id} className="border-t border-carbon-600">
                <td><input type="checkbox" aria-label={f.name} className="accent-orange-500" checked={sel.has(f.id)} onChange={() => setSel((s) => { const n = new Set(s); n.has(f.id) ? n.delete(f.id) : n.add(f.id); return n; })} /></td>
                <td>{f.name}</td><td>{f.kind}</td><td>{fmtBytes(f.size)}</td><td>{f.quality}%</td><td><Badge tone={f.deleted ? "ember" : "muted"}>{f.deleted ? t("deleted") : t("carved")}</Badge></td>
              </tr>))}</tbody>
          </table>
          <div className="mt-4 flex gap-3">
            <input className={field} placeholder={t("dest")} aria-label={t("dest")} value={dest} onChange={(e) => setDest(e.target.value)} />
            <button className="btn-primary" disabled={!dest || !sel.size} onClick={extract}>{t("extract")}</button>
          </div>
        </div>
      )}
    </section>
  );
}

export function Activity() {
  const { jobs } = useApp();
  const { t } = useI18n();
  return (
    <section>
      <h2 className="mb-4 font-mono text-xl uppercase tracking-widest text-ember-300">{t("nav_activity")}</h2>
      {!jobs.length && <p className="text-steel-400">{t("activity_empty")}</p>}
      <ul className="space-y-2">{jobs.map((j) => (
        <li key={j.job} className="panel flex items-center justify-between font-mono text-sm"><span>#{j.job} · {j.label}</span>
          <span className="flex items-center gap-3">{j.progress && !j.status && `${j.progress.overall_percent.toFixed(0)}%`}<Badge tone={j.status === "completed" ? "ok" : j.status ? "danger" : "signal"}>{j.status ?? "running"}</Badge></span></li>))}</ul>
    </section>
  );
}
