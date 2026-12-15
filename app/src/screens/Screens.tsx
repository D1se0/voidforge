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
  const [mount, setMount] = useState(false);
  return (
    <Wizard title={t("nav_format")} label="format"
      buildAction={(d) => ({ kind: "format", device_id: d.id, template, full, release: true, mount })}
      options={(d) => (
        <div className="grid gap-4 md:grid-cols-2">
          <div className="md:col-span-2"><AdvicePanel advice={d.profile?.format ?? []} /></div>
          <label className="block"><span className="label">{t("template")}</span>
            <select className={field} value={template} onChange={(e) => setTemplate(e.target.value)}>
              {["usb-universal", "linux-disk", "windows-disk", "bootable-usb"].map((m) => <option key={m}>{m}</option>)}
            </select></label>
          <label className="flex items-center gap-2 self-end"><input type="checkbox" className="accent-orange-500" checked={full} onChange={(e) => setFull(e.target.checked)} />{t("full_format")}</label>
          <label className="flex items-center gap-2 md:col-span-2"><input type="checkbox" className="accent-orange-500" checked={mount} onChange={(e) => setMount(e.target.checked)} />{t("prep_mount")}</label>
        </div>
      )} />
  );
}

/** Max label length per filesystem (same limits as the helper) and the characters the helper accepts. */
const FS_LABEL_MAX: Record<string, number> = { ext4: 16, xfs: 12, btrfs: 255, ntfs: 128, exfat: 11, fat32: 11 };
export const validLabel = (l: string) => /^[A-Za-z0-9_.][A-Za-z0-9 _.-]*$/.test(l) && !l.endsWith(" ");
export const labelProblem = (l: string, fs: string): "invalid" | "long" | null => (!l ? null : !validLabel(l) ? "invalid" : l.length > (FS_LABEL_MAX[fs] ?? 11) ? "long" : null);

/** For a disk that has nothing on it (typically right after a secure wipe): partition table + filesystem + optionally mount. */
export function PrepareScreen() {
  const { t } = useI18n();
  const { platform } = useApp();
  const win = platform === "windows";
  const fsList = win ? ["ntfs", "exfat", "fat32"] : ["ext4", "exfat", "ntfs", "fat32", "xfs", "btrfs"];
  const [table, setTable] = useState("gpt");
  const [fs, setFs] = useState(win ? "exfat" : "ext4");
  const [label, setLabel] = useState("");
  const [mount, setMount] = useState(false);
  const problem = labelProblem(label, fs);
  return (
    <Wizard title={t("nav_prepare")} label="prepare" blocked={problem !== null}
      buildAction={(d) => ({ kind: "format", device_id: d.id, table, parts: [`${fs}:rest${label ? `:${label}` : ""}`], full: false, release: true, mount })}
      options={(d) => (
        <div className="grid gap-4 md:grid-cols-2">
          <p className="md:col-span-2 text-sm text-steel-300">{t("prep_intro")}</p>
          <p className={`md:col-span-2 border-l-4 p-3 text-sm ${d.partitions.length ? "border-danger-500 bg-danger-500/10 text-danger-400" : "border-ok-500 bg-ok-500/10 text-ok-400"}`}>{d.partitions.length ? t("prep_has_data") : t("prep_blank")}</p>
          <label className="block"><span className="label">{t("table")}</span>
            <select className={field} value={table} onChange={(e) => setTable(e.target.value)}>
              <option value="gpt">GPT</option><option value="mbr">MBR</option></select>
            <span className="mt-1 block text-xs text-steel-400">{table === "gpt" ? t("prep_gpt_hint") : t("prep_mbr_hint")}</span></label>
          <label className="block"><span className="label">{t("prep_fs")}</span>
            <select className={field} value={fs} onChange={(e) => setFs(e.target.value)}>{fsList.map((f) => <option key={f} value={f}>{f}</option>)}</select>
            <span className="mt-1 block text-xs text-steel-400">{t(`fs_${fs}` as any)}</span></label>
          <label className="block md:col-span-2"><span className="label">{t("prep_label")}</span>
            <input className={field} value={label} maxLength={64} spellCheck={false} autoComplete="off" onChange={(e) => setLabel(e.target.value)} aria-invalid={problem !== null} aria-describedby="prep-label-help" />
            <span id="prep-label-help" role={problem ? "alert" : undefined} className={`mt-1 block text-xs ${problem ? "text-danger-400" : "text-steel-400"}`}>
              {problem === "invalid" ? t("label_invalid") : problem === "long" ? `${t("label_long")} ${FS_LABEL_MAX[fs]}` : t("label_hint")}</span></label>
          {table === "mbr" && d.size_bytes > 2 * 1024 ** 4 && <p role="alert" className="md:col-span-2 text-sm text-danger-400">{t("prep_mbr_big")}</p>}
          <label className="flex items-center gap-2 md:col-span-2"><input type="checkbox" className="accent-orange-500" checked={mount} onChange={(e) => setMount(e.target.checked)} />{t("prep_mount")}</label>
          <p className="md:col-span-2 text-xs text-steel-400">{win ? t("prep_mount_hint_win") : t("prep_mount_hint")}</p>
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
