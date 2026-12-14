import { useState } from "react";
import { motion } from "framer-motion";
import { useApp } from "../lib/state";
import { useI18n, type Key } from "../lib/i18n";

const known = ["cancelled", "wrong_password", "not_allowed", "no_agent", "tool_missing", "timeout", "is_root"];
/** "wrong_password" | "other: detail" -> translated, user-facing message. */
export function elevationError(t: (k: Key) => string, raw: string): string {
  const code = raw.split(":")[0].trim();
  if (code === "is_root") return t("eg_root");
  if (known.includes(code)) return t(`ee_${code}` as Key);
  return `${t("ee_other")}: ${raw}`;
}

/** Shown at start-up (and whenever the helper stops) until the user approves elevated privileges. Full-screen: nothing
 *  else can be done without the helper. Passwords live only in this component's state and are cleared after each try. */
export function ElevationGate() {
  const { gate, elevate, elevating, backend } = useApp();
  const { t } = useI18n();
  const [pw, setPw] = useState("");
  const [sudo, setSudo] = useState(false);
  const [err, setErr] = useState<string>();
  if (!gate) return null;
  const polkit = gate.methods.includes("polkit"), canSudo = gate.methods.includes("sudo"), uac = gate.methods.includes("uac");
  const none = !polkit && !canSudo && !uac;
  const showSudo = sudo || (!polkit && canSudo);
  const run = async (method: string, password?: string) => {
    setErr(undefined);
    const e = await elevate(method, password);
    setPw("");
    if (e) { setErr(elevationError(t, e)); if (e.startsWith("no_agent") && canSudo) setSudo(true); }
  };
  return (
    <motion.div initial={{ opacity: 0 }} animate={{ opacity: 1 }} className="fixed inset-0 z-[60] grid place-items-center overflow-auto bg-carbon-950/95 p-4 backdrop-blur">
      <motion.div role="dialog" aria-modal="true" aria-labelledby="eg-title" initial={{ scale: 0.95, y: 20 }} animate={{ scale: 1, y: 0 }} className="panel w-full max-w-xl space-y-4 shadow-forge">
        <div className="flex items-center gap-3">
          <motion.span aria-hidden animate={{ rotate: [0, -8, 8, 0] }} transition={{ repeat: Infinity, duration: 3.2 }} className="grid h-12 w-12 place-items-center rounded-full border-2 border-ember-500 text-2xl text-ember-300">⛨</motion.span>
          <h2 id="eg-title" className="font-mono text-lg uppercase tracking-widest text-ember-300">{t("eg_title")}</h2>
        </div>
        {gate.is_root ? <p role="alert" className="text-danger-400">{t("eg_root")}</p> : (
          <>
            <p className="text-steel-300">{t("eg_body")}</p>
            <ul className="space-y-1 text-sm text-steel-200">{["eg_p1", "eg_p2", "eg_p3"].map((k) => <li key={k} className="flex gap-2"><span aria-hidden className="text-ok-400">✓</span>{t(k as Key)}</li>)}</ul>
            {none && <p role="alert" className="text-danger-400">{t("eg_none")}</p>}
            {(polkit || uac) && (
              <div>
                <button className="btn-primary" disabled={elevating} onClick={() => run(uac ? "uac" : "polkit")}>{t("eg_accept")}</button>
                <p className="mt-1 text-xs text-steel-400">{uac ? t("eg_accept_uac") : t("eg_accept_polkit")}</p>
              </div>
            )}
            {canSudo && !showSudo && <button className="btn-ghost" disabled={elevating} onClick={() => setSudo(true)}>{t("eg_use_sudo")}</button>}
            {canSudo && showSudo && (
              <form className="space-y-2 border-l-2 border-ember-500/60 bg-ember-500/5 p-3" onSubmit={(e) => { e.preventDefault(); if (pw) void run("sudo", pw); }}>
                <label className="block"><span className="label">{t("eg_password")}</span>
                  <input type="password" autoComplete="off" spellCheck={false} autoFocus value={pw} onChange={(e) => setPw(e.target.value)} disabled={elevating} aria-label={t("eg_password")}
                    className="mt-1 w-full rounded-sm border border-carbon-500 bg-carbon-900 px-3 py-2 font-mono text-steel-200 focus:border-ember-500" /></label>
                <p className="text-xs text-steel-400">{t("eg_sudo_hint")}</p>
                <button type="submit" className="btn-primary" disabled={elevating || !pw}>{t("eg_sudo_go")}</button>
              </form>
            )}
            {elevating && <motion.p animate={{ opacity: [0.4, 1, 0.4] }} transition={{ repeat: Infinity, duration: 1.4 }} role="status" className="font-mono text-sm text-signal-400">{t("eg_wait")}</motion.p>}
            {err && <p role="alert" className="text-danger-400">{err}</p>}
          </>
        )}
        <div className="flex justify-end"><button className="btn-ghost" disabled={elevating} onClick={() => void backend.quit()}>{t("eg_quit")}</button></div>
      </motion.div>
    </motion.div>
  );
}
