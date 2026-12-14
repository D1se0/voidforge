import { AnimatePresence, motion } from "framer-motion";
import { useEffect } from "react";
import { useApp, type Notice } from "../lib/state";
import { useI18n } from "../lib/i18n";
import { fmtBytes } from "../lib/format";
import { kindKey } from "../lib/profile";

function Toast({ n }: { n: Notice }) {
  const { dismissNotice, go } = useApp();
  const { t } = useI18n();
  useEffect(() => { const x = setTimeout(() => dismissNotice(n.id), 12000); return () => clearTimeout(x); }, [n.id, dismissNotice]);
  const add = n.kind === "added";
  return (
    <motion.div layout initial={{ x: 60, opacity: 0 }} animate={{ x: 0, opacity: 1 }} exit={{ x: 60, opacity: 0 }}
      className={`w-80 border bg-carbon-900/95 p-3 shadow-forge ${add ? "border-ok-400/70" : "border-ember-500/70"}`}>
      <div className="flex items-start gap-3">
        <span aria-hidden className={`mt-0.5 text-lg ${add ? "text-ok-400" : "text-ember-300"}`}>{add ? "⏏" : "⏻"}</span>
        <div className="min-w-0 flex-1">
          <div className="font-mono text-xs uppercase tracking-widest text-steel-300">{add ? t("hp_added") : t("hp_removed")}</div>
          <div className="truncate font-mono text-sm text-steel-200">{n.device.id} · {n.device.model}</div>
          <div className="text-xs text-steel-400">{fmtBytes(n.device.size_bytes)} · {t(kindKey(n.device.profile))}</div>
          {add && <button className="btn-ghost mt-2 !py-0.5 !text-xs" onClick={() => { go("devices"); dismissNotice(n.id); }}>{t("nav_devices")}</button>}
        </div>
        <button aria-label={t("hp_dismiss")} className="text-steel-400 hover:text-steel-200" onClick={() => dismissNotice(n.id)}>×</button>
      </div>
    </motion.div>
  );
}

/** Live region in the corner: announces disks that appear or vanish while the app is open. */
export function Notices() {
  const { notices } = useApp();
  return (
    <div role="status" aria-live="polite" className="pointer-events-none fixed bottom-4 right-4 z-40 flex flex-col gap-2">
      <AnimatePresence>{notices.map((n) => <div key={n.id} className="pointer-events-auto"><Toast n={n} /></div>)}</AnimatePresence>
    </div>
  );
}
