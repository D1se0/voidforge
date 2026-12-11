import { motion } from "framer-motion";
import type { Device } from "../lib/types";
import { fmtBytes, reasonText } from "../lib/format";
import { useI18n } from "../lib/i18n";
import { Badge } from "./ui";

export function DeviceCard({ d, selected, onSelect, selectable = true }: { d: Device; selected?: boolean; onSelect?: (d: Device) => void; selectable?: boolean }) {
  const { t } = useI18n();
  const blocked = d.protected && selectable;
  const total = d.partitions.reduce((a, p) => a + p.size_bytes, 0) || 1;
  return (
    <motion.button type="button" layout whileHover={blocked ? undefined : { y: -2 }} disabled={blocked || !onSelect} aria-pressed={selected} aria-disabled={blocked}
      onClick={() => onSelect?.(d)}
      className={`panel w-full text-left transition disabled:cursor-not-allowed ${selected ? "shadow-forge" : ""} ${blocked ? "opacity-60" : "hover:border-ember-500/60"}`}>
      <div className="flex items-start justify-between gap-3">
        <div>
          <div className="font-mono text-base text-steel-200">{d.id} <span className="text-steel-400">· {d.path}</span></div>
          <div className="text-sm text-steel-300">{d.model} · {fmtBytes(d.size_bytes)} · {d.bus.toUpperCase()}{d.serial ? ` · …${d.serial.slice(-4)}` : ""}</div>
        </div>
        {d.protected ? <Badge tone="danger">{t("protected")}</Badge> : <Badge tone="ok">{t("free")}</Badge>}
      </div>
      <div className="mt-3 flex h-3 w-full gap-[2px]" aria-hidden>
        {d.partitions.map((p) => (
          <span key={p.index} title={`${p.fs ?? "?"} ${fmtBytes(p.size_bytes)}`} style={{ width: `${Math.max(3, (p.size_bytes / total) * 100)}%` }}
            className={`${p.mountpoints.length ? "bg-ember-500/70" : "bg-carbon-500"} rounded-[1px]`} />
        ))}
        {!d.partitions.length && <span className="w-full bg-carbon-700" />}
      </div>
      {d.protected && <p className="mt-2 font-mono text-[11px] text-danger-400">{d.protection_reasons.map(reasonText).join(" · ")}</p>}
      {!d.protected && d.partitions.some((p) => p.mountpoints.length) && <p className="mt-2 font-mono text-[11px] text-ember-300">{t("mounted")}: {d.partitions.flatMap((p) => p.mountpoints).join(", ")}</p>}
    </motion.button>
  );
}
