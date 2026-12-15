import { useState } from "react";
import { motion } from "framer-motion";
import type { Device } from "../lib/types";
import { fmtBytes, reasonText } from "../lib/format";
import { useI18n } from "../lib/i18n";
import { useApp } from "../lib/state";
import { Badge } from "./ui";
import { Dialog } from "./Dialog";
import { TagChips } from "./Advice";
import { DiskHealth } from "./DiskHealth";

export function DeviceCard({ d, selected, onSelect, selectable = true, actions = false }: { d: Device; selected?: boolean; onSelect?: (d: Device) => void; selectable?: boolean; actions?: boolean }) {
  const { t } = useI18n();
  const { unlocked, unlock, go } = useApp();
  const [ask, setAsk] = useState(false);
  const isUnlocked = unlocked.has(d.id);
  const blocked = d.protected && !isUnlocked && selectable;
  const mounts = d.partitions.flatMap((p) => p.mountpoints);
  const total = d.partitions.reduce((a, p) => a + p.size_bytes, 0) || 1;
  const hardLocked = d.protected && !d.releasable;
  return (
    <div>
      <motion.button type="button" layout whileHover={blocked ? undefined : { y: -2 }} disabled={blocked || !onSelect} aria-pressed={selected} aria-disabled={blocked}
        onClick={() => onSelect?.(d)}
        className={`panel w-full text-left transition disabled:cursor-not-allowed ${selected ? "shadow-forge" : ""} ${blocked ? "opacity-60" : "hover:border-ember-500/60"}`}>
        <div className="flex items-start justify-between gap-3">
          <div>
            <div className="font-mono text-base text-steel-200">{d.id} <span className="text-steel-400">· {d.path}</span></div>
            <div className="text-sm text-steel-300">{d.model} · {fmtBytes(d.size_bytes)} · {d.bus.toUpperCase()}{d.serial ? ` · …${d.serial.slice(-4)}` : ""}</div>
          </div>
          {isUnlocked ? <Badge tone="ember">🔓 {t("unlocked")}</Badge> : d.protected ? <Badge tone="danger">{hardLocked ? "🔒 " : ""}{t("protected")}</Badge> : <Badge tone="ok">{t("free")}</Badge>}
        </div>
        <div className="mt-3 flex h-3 w-full gap-[2px]" aria-hidden>
          {d.partitions.map((p) => (
            <span key={p.index} title={`${p.fs ?? "?"} ${fmtBytes(p.size_bytes)}`} style={{ width: `${Math.max(3, (p.size_bytes / total) * 100)}%` }}
              className={`${p.mountpoints.length ? "bg-ember-500/70" : "bg-carbon-500"} rounded-[1px]`} />
          ))}
          {!d.partitions.length && <span className="w-full bg-carbon-700" />}
        </div>
        <TagChips p={d.profile} />
        {d.protected && <p className="mt-2 font-mono text-[11px] text-danger-400">{d.protection_reasons.map(reasonText).join(" · ")}</p>}
        {!d.protected && mounts.length > 0 && <p className="mt-2 font-mono text-[11px] text-ember-300">{t("mounted")}: {mounts.join(", ")}</p>}
      </motion.button>

      {(d.protected && d.releasable && !isUnlocked && selectable) && (
        <div className="mt-1 flex items-center gap-3 border-l-2 border-ember-500/60 bg-ember-500/5 px-3 py-2">
          <button className="btn-primary !py-1" onClick={() => setAsk(true)}>🔓 {t("unlock")}</button>
          <span className="text-xs text-steel-300">{t("unlock_hint")}</span>
        </div>
      )}
      {(hardLocked && selectable) && <p className="mt-1 border-l-2 border-danger-500/60 bg-danger-500/5 px-3 py-2 text-xs text-steel-300">🔒 {t("sys_locked")}</p>}
      {actions && (
        <div className="mt-1 flex flex-wrap items-center gap-2 px-1">
          <button className="btn-ghost !py-1" onClick={() => go("verify", d.id)}>◎ {t("go_verify")}</button>
          <button className="btn-ghost !py-1" onClick={() => go("recover", d.id)}>⟲ {t("go_recover")}</button>
          {!hardLocked && <button className="btn-ghost !py-1" onClick={() => go("prepare", d.id)}>⌗ {t("nav_prepare")}</button>}
          {hardLocked && <span className="text-xs text-steel-400">{t("ro_ok")}</span>}
        </div>
      )}
      {actions && <DiskHealth d={d} />}
      {ask && (
        <Dialog title={`${t("unlock_title")} ${d.id}`} onClose={() => setAsk(false)}>
          <p className="text-steel-300">{t("unlock_body")}</p>
          {mounts.length > 0 && <p className="font-mono text-sm text-ember-300">{t("mounted")}: {mounts.join(", ")}</p>}
          <p className="text-sm text-steel-400">{t("unlock_win")}</p>
          <div className="flex justify-end gap-3"><button className="btn-ghost" onClick={() => setAsk(false)}>{t("cancel")}</button>
            <button className="btn-primary" onClick={() => { unlock(d.id); setAsk(false); }}>🔓 {t("unlock_confirm")}</button></div>
        </Dialog>
      )}
    </div>
  );
}
