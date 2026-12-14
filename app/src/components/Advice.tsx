import { motion } from "framer-motion";
import type { Advice, Profile } from "../lib/types";
import { useI18n } from "../lib/i18n";
import { adviceKey, kindKey, tagLabel } from "../lib/profile";
import { Badge } from "./ui";

export function TagChips({ p }: { p?: Profile }) {
  const { t } = useI18n();
  if (!p) return null;
  return (
    <div className="mt-2 flex flex-wrap gap-1.5" aria-label={t(kindKey(p))}>
      <Badge tone="signal">{t(kindKey(p))}</Badge>
      {p.tags.map((x) => <Badge key={x} tone="muted">{tagLabel(t, x)}</Badge>)}
    </div>
  );
}

const tone = { good: "border-ok-400/60 text-ok-400", info: "border-signal-500/50 text-signal-400", warn: "border-ember-500/70 text-ember-300" } as const;
const icon = { good: "✓", info: "i", warn: "!" } as const;

export function AdvicePanel({ advice, hw, onUseRecommended, discouraged }: { advice: Advice[]; hw?: string | null; onUseRecommended?: () => void; discouraged?: string }) {
  const { t } = useI18n();
  if (!advice.length && !discouraged) return null;
  return (
    <motion.section initial={{ opacity: 0, y: 8 }} animate={{ opacity: 1, y: 0 }} aria-label={t("adv_title")} className="panel space-y-2">
      <h3 className="label">{t("adv_title")}</h3>
      {discouraged && (
        <div role="alert" className="flex flex-wrap items-center gap-3 border border-ember-500/70 bg-ember-500/10 px-3 py-2 text-sm text-ember-300">
          <span>⚠ <b className="font-mono">{discouraged}</b>: {t("adv_discouraged")}</span>
          {onUseRecommended && <button className="btn-ghost !py-0.5" onClick={onUseRecommended}>{t("adv_use")}</button>}
        </div>
      )}
      <ul className="space-y-1.5">
        {advice.map((a) => (
          <li key={a.code} className="flex items-start gap-2 text-sm text-steel-200">
            <span aria-hidden className={`mt-0.5 grid h-5 w-5 shrink-0 place-items-center rounded-full border font-mono text-[11px] ${tone[a.level]}`}>{icon[a.level]}</span>
            <span>{t(adviceKey(a.code))}</span>
          </li>
        ))}
      </ul>
      {hw && <p className="font-mono text-xs text-steel-400">{t("adv_hw_hint")} <code className="text-ember-300">voidforge hw-erase --method {hw}</code></p>}
    </motion.section>
  );
}
