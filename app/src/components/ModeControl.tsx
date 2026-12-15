import { useState } from "react";
import { motion } from "framer-motion";
import { useApp } from "../lib/state";
import { useI18n } from "../lib/i18n";
import { Badge } from "./ui";
import { Dialog } from "./Dialog";
import { elevationError } from "./ElevationGate";

/** Top banner: shows the helper mode and lets the user switch it. Real mode restarts the helper, so the operating system
 *  asks for the administrator password (polkit) / UAC again: that prompt, not this dialog, is the actual authorisation. */
export function ModeControl() {
  const { mode, switchMode, switching, connected, elevation, busy } = useApp();
  const { t } = useI18n();
  const [open, setOpen] = useState(false);
  const [typed, setTyped] = useState("");
  const [ack, setAck] = useState(false);
  const [err, setErr] = useState<string>();
  const [pw, setPw] = useState("");
  const [back, setBack] = useState(false);
  const needPw = elevation?.method === "sudo";
  const real = mode === "real";
  const go = async (toReal: boolean) => {
    setErr(undefined);
    const e = await switchMode(toReal, needPw ? pw : undefined);
    setPw("");
    if (e) setErr(elevationError(t, e)); else { setOpen(false); setBack(false); setTyped(""); setAck(false); }
  };
  const pwField = needPw && (
    <label className="block"><span className="label">{t("real_password")}</span>
      <input type="password" autoComplete="off" spellCheck={false} value={pw} onChange={(e) => setPw(e.target.value)} disabled={switching} aria-label={t("real_password")}
        className="mt-1 w-full rounded-sm border border-carbon-500 bg-carbon-900 px-3 py-2 font-mono text-steel-200 focus:border-ember-500" /></label>
  );
  return (
    <>
      <div role="status" className={`mb-6 flex flex-wrap items-center gap-3 border px-4 py-2 text-sm ${real ? "border-danger-500/60 bg-danger-500/10 text-danger-400" : "border-signal-500/50 bg-signal-500/10 text-signal-400"}`}>
        <Badge tone={real ? "danger" : "signal"}>{real ? t("mode_real") : t("mode_dry")}</Badge>
        <span className="flex-1">{real ? t("real_banner") : t("dry_banner")}</span>
        {real
          ? <button className="btn-ghost" disabled={switching || !!busy} title={busy ? t("mode_locked_hint") : undefined} onClick={() => (needPw ? setBack(true) : go(false))}>{switching ? t("real_wait_short") : t("mode_switch_off")}</button>
          : <button className="btn-danger" disabled={switching || !connected || !!busy} title={busy ? t("mode_locked_hint") : undefined} onClick={() => setOpen(true)}>{t("mode_switch_on")}</button>}
      </div>
      {open && (
        <Dialog title={t("real_title")} onClose={() => !switching && setOpen(false)}>
          <p className="text-steel-300">{t("real_body")}</p>
          <ul className="list-disc space-y-1 pl-5 text-sm text-steel-300"><li>{t("real_p1")}</li><li>{t("real_p2")}</li><li>{t("real_p3")}</li></ul>
          <label className="flex items-start gap-3"><input type="checkbox" className="mt-1 accent-orange-500" checked={ack} onChange={(e) => setAck(e.target.checked)} disabled={switching} /><span>{t("real_ack")}</span></label>
          <label className="block"><span className="label">{t("real_type")} <b className="text-danger-400">{t("real_phrase")}</b></span>
            <input value={typed} onChange={(e) => setTyped(e.target.value)} disabled={switching} autoComplete="off" spellCheck={false} aria-label={t("real_type")} className="mt-1 w-full rounded-sm border border-carbon-500 bg-carbon-900 px-3 py-2 font-mono text-steel-200 focus:border-ember-500" /></label>
          {pwField}
          {switching && <motion.p animate={{ opacity: [0.4, 1, 0.4] }} transition={{ repeat: Infinity, duration: 1.4 }} className="font-mono text-sm text-signal-400" role="status">{t("real_wait")}</motion.p>}
          {err && <p role="alert" className="text-danger-400">{err}</p>}
          <div className="flex justify-end gap-3"><button className="btn-ghost" disabled={switching} onClick={() => setOpen(false)}>{t("cancel")}</button>
            <button className="btn-danger" disabled={switching || !ack || typed.trim().toUpperCase() !== t("real_phrase") || (needPw && !pw)} onClick={() => go(true)}>{t("real_go")}</button></div>
        </Dialog>
      )}
      {back && (
        <Dialog title={t("mode_switch_off")} onClose={() => !switching && setBack(false)}>
          {pwField}
          {switching && <p role="status" className="font-mono text-sm text-signal-400">{t("real_wait")}</p>}
          {err && <p role="alert" className="text-danger-400">{err}</p>}
          <div className="flex justify-end gap-3"><button className="btn-ghost" disabled={switching} onClick={() => setBack(false)}>{t("cancel")}</button>
            <button className="btn-primary" disabled={switching || !pw} onClick={() => go(false)}>{t("mode_switch_off")}</button></div>
        </Dialog>
      )}
    </>
  );
}