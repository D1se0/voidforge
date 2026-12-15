import { useEffect, useState, type ReactNode } from "react";
import { motion, AnimatePresence } from "framer-motion";
import { useApp, type Tab } from "../lib/state";
import { useI18n } from "../lib/i18n";
import type { Action, Device, Prepared } from "../lib/types";
import { DeviceCard } from "../components/DeviceCard";
import { MountedSummary } from "../components/MountedSummary";
import { ConfirmGate } from "../components/ConfirmGate";
import { DiskHeatMap } from "../components/DiskHeatMap";
import { Meter, Stat, Stepper, Badge } from "../components/ui";
import { fmtBytes, fmtEta } from "../lib/format";

/** Shared flow for wipe and format: device → options → review (server-side prepare) → confirm → run. */
export function Wizard({ title, options, buildAction, label, blocked }: { title: string; options: (d: Device) => ReactNode; buildAction: (d: Device) => Action; label: string; blocked?: boolean }) {
  const { devices, backend, refresh, jobs, trackJob, unlocked, go, nav } = useApp();
  const { t } = useI18n();
  const [step, setStep] = useState(0);
  const [dev, setDev] = useState<Device>();
  const [prep, setPrep] = useState<Prepared>();
  const [err, setErr] = useState<string>();
  const [job, setJob] = useState<number>();
  const steps = [t("step_device"), t("step_method"), t("step_review"), t("step_confirm"), t("step_run")];
  const jv = jobs.find((j) => j.job === job);

  useEffect(() => { void refresh(); }, [refresh]);
  // arriving from a disk's card ("Prepare"): that disk is already picked
  useEffect(() => { if (nav.device && !dev) { const d = devices.find((x) => x.id === nav.device); if (d) setDev(d); } }, [devices, nav.device]); // eslint-disable-line react-hooks/exhaustive-deps
  const reset = () => { setStep(0); setDev(undefined); setPrep(undefined); setErr(undefined); setJob(undefined); void refresh(); };

  const doPrepare = async () => {
    setErr(undefined);
    const action = buildAction(dev!);
    if (unlocked.has(dev!.id) && "release" in action) action.release = true; // the elevated helper releases the volumes when the operation runs
    const r = await backend.call({ op: "prepare", action });
    if (!r.ok) return setErr(r.error.message);
    setPrep(r.result); setStep(2);
  };
  const doExecute = async (typed: string) => {
    const r = await backend.call({ op: "execute", confirm_id: prep!.confirm_id, acknowledged: true, typed });
    if (!r.ok) { setErr(r.error.message); setStep(2); setPrep(undefined); return; }
    setJob(r.result.job_id); trackJob(r.result.job_id, `${label} ${dev!.id}`, label as Tab); setStep(4);
  };

  return (
    <section aria-labelledby="wiz-title">
      <h2 id="wiz-title" className="mb-4 font-mono text-xl uppercase tracking-widest text-ember-300">{title}</h2>
      <Stepper steps={steps} current={step} />
      {err && <p role="alert" className="mb-4 border-l-4 border-danger-500 bg-danger-500/10 p-3 text-danger-400">{t("error")}: {err}</p>}
      <AnimatePresence mode="wait">
        <motion.div key={step} initial={{ opacity: 0, x: 16 }} animate={{ opacity: 1, x: 0 }} exit={{ opacity: 0, x: -16 }} transition={{ duration: 0.15 }}>
          {step === 0 && (
            <div className="space-y-3">
              <p className="text-steel-400">{t("pick_hint")}</p>
              <div className="grid items-start gap-3 md:grid-cols-2">{devices.map((d) => <DeviceCard key={d.id} d={d} selected={dev?.id === d.id} onSelect={setDev} />)}</div>
              <div className="flex justify-end"><button className="btn-primary" disabled={!dev} onClick={() => setStep(1)}>{t("next")}</button></div>
            </div>
          )}
          {step === 1 && dev && (
            <div className="panel space-y-4">
              <DeviceCard d={dev} selectable={false} />
              {options(dev)}
              <div className="flex justify-between"><button className="btn-ghost" onClick={() => setStep(0)}>{t("back")}</button><button className="btn-primary" disabled={blocked} onClick={doPrepare}>{t("next")}</button></div>
            </div>
          )}
          {step === 2 && prep && dev && (
            <div className="panel space-y-4">
              <h3 className="font-mono uppercase tracking-wider text-steel-200">{t("review_title")}</h3>
              <ul className="space-y-1 font-mono text-sm text-steel-300">{prep.summary.map((s) => <li key={s}>{s}</li>)}</ul>
              <div className="flex items-center gap-2"><Badge tone={prep.mode === "real" ? "danger" : "signal"}>{prep.mode === "real" ? t("mode_real") : t("mode_dry")}</Badge><span className="text-steel-400">{prep.device.path} · {fmtBytes(prep.device.size_bytes)}</span></div>
              <div className="flex justify-between"><button className="btn-ghost" onClick={() => setStep(1)}>{t("back")}</button><button className="btn-primary" onClick={() => setStep(3)}>{t("next")}</button></div>
            </div>
          )}
          {step === 3 && prep && dev && (
            <div className="panel"><ConfirmGate device={dev} delaySecs={prep.min_delay_secs} mode={prep.mode} onConfirm={doExecute} onCancel={reset} /></div>
          )}
          {step === 4 && dev && (
            <div className="panel space-y-5" aria-live="polite">
              <Meter value={jv?.progress?.overall_percent ?? 0} label={t("progress")} />
              <div className="grid grid-cols-2 gap-4 md:grid-cols-4">
                <Stat label={t("progress")} value={`${(jv?.progress?.overall_percent ?? 0).toFixed(1)}%`} />
                <Stat label={t("speed")} value={`${(jv?.progress?.mb_per_s ?? 0).toFixed(0)} MB/s`} />
                <Stat label={t("eta")} value={fmtEta(jv?.progress?.eta_secs)} />
                <Stat label={t("pass")} value={`${jv?.progress?.pass ?? 1}/${jv?.progress?.passes ?? 1}`} />
              </div>
              <DiskHeatMap percent={jv?.progress?.overall_percent ?? 0} pass={jv?.progress?.pass} passes={jv?.progress?.passes} />
              {jv?.status === "completed" && label !== "wipe" && <MountedSummary result={jv.result} />}
              {jv?.status ? (
                <div className="flex items-center gap-3">
                  <Badge tone={jv.status === "completed" ? "ok" : jv.status === "cancelled" ? "muted" : "danger"}>{jv.status === "completed" ? t("done_ok") : jv.status === "cancelled" ? t("done_cancel") : t("done_fail")}</Badge>
                  {jv.status === "completed" && label === "wipe" && <button className="btn-primary" onClick={() => go("verify", dev.id, true)}>◎ {t("verify_now")}</button>}
                  <button className="btn-ghost" onClick={reset}>{t("next")}</button>
                </div>
              ) : <button className="btn-ghost" onClick={() => backend.call({ op: "cancel", job_id: job })}>{t("stop")}</button>}
            </div>
          )}
        </motion.div>
      </AnimatePresence>
    </section>
  );
}
