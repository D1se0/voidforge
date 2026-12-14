import { useState } from "react";
import { useApp } from "../lib/state";
import { useI18n } from "../lib/i18n";
import { DeviceCard } from "../components/DeviceCard";
import { Badge } from "../components/ui";
import { AdvicePanel } from "../components/Advice";
import { Wizard } from "./Wizard";

const field = "mt-1 w-full rounded-sm border border-carbon-500 bg-carbon-900 px-3 py-2 font-mono text-steel-200 focus:border-ember-500";

export function Devices() {
  const { devices, refresh, error } = useApp();
  const { t } = useI18n();
  return (
    <section>
      <div className="mb-4 flex items-center justify-between"><h2 className="font-mono text-xl uppercase tracking-widest text-ember-300">{t("nav_devices")}</h2><button className="btn-ghost" onClick={refresh}>{t("refresh")}</button></div>
      {error && <p role="alert" className="mb-3 text-danger-400">{error}</p>}
      <div className="grid items-start gap-3 lg:grid-cols-2">{devices.map((d) => <DeviceCard key={d.id} d={d} selectable={false} actions />)}</div>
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
      options={(d) => (
        <div className="grid gap-4 md:grid-cols-2">
          <div className="md:col-span-2"><AdvicePanel advice={d.profile?.wipe ?? []} hw={d.profile?.recommended_hw} discouraged={d.profile?.discouraged_wipe.includes(method) ? method : undefined}
            onUseRecommended={() => setMethod(d.profile?.recommended_wipe ?? "zero")} /></div>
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
      options={(d) => (
        <div className="grid gap-4 md:grid-cols-2">
          <div className="md:col-span-2"><AdvicePanel advice={d.profile?.format ?? []} /></div>
          <label className="block"><span className="label">{t("template")}</span>
            <select className={field} value={template} onChange={(e) => setTemplate(e.target.value)}>
              {["usb-universal", "linux-disk", "windows-disk", "bootable-usb"].map((m) => <option key={m}>{m}</option>)}
            </select></label>
          <label className="flex items-center gap-2 self-end"><input type="checkbox" className="accent-orange-500" checked={full} onChange={(e) => setFull(e.target.checked)} />{t("full_format")}</label>
        </div>
      )} />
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
