import { useMemo } from "react";
import { useI18n } from "../lib/i18n";

/** Live disk map: each cell is a slice of the device. Cells fill (pass-coloured) as bytes_done advances; failed blocks glow red. */
export function DiskHeatMap({ percent, pass = 1, passes = 1, bad = [], cells = 480 }: { percent: number; pass?: number; passes?: number; bad?: number[]; cells?: number }) {
  const { t } = useI18n();
  const filled = (Math.min(100, Math.max(0, percent)) / 100) * cells;
  const badSet = useMemo(() => new Set(bad), [bad]);
  const hue = (pass - 1) / Math.max(1, passes);
  return (
    <figure aria-label={t("heatmap")} className="select-none">
      <div role="img" aria-label={`${t("heatmap")}: ${percent.toFixed(0)}%`} className="grid gap-[2px]" style={{ gridTemplateColumns: "repeat(60, minmax(0, 1fr))" }}>
        {Array.from({ length: cells }, (_, i) => {
          const state = badSet.has(i) ? "bad" : i + 1 <= Math.floor(filled) ? "done" : i < filled ? "now" : "todo";
          const style = state === "done" ? { background: `hsl(${24 + hue * 150} 100% ${48 + (i % 7)}%)` } : undefined;
          const cls = { todo: "bg-carbon-700", now: "bg-signal-400 animate-pulse", done: "", bad: "bg-danger-500 shadow-[0_0_6px_#e5283c]" }[state];
          return <span key={i} className={`aspect-square rounded-[1px] ${cls}`} style={style} />;
        })}
      </div>
      <figcaption className="mt-2 flex flex-wrap gap-4 font-mono text-[11px] uppercase tracking-wider text-steel-400">
        <Legend c="bg-carbon-700" l={t("heat_legend_todo")} /><Legend c="bg-signal-400" l={t("heat_legend_now")} /><Legend c="bg-ember-400" l={t("heat_legend_done")} /><Legend c="bg-danger-500" l={t("heat_legend_bad")} />
      </figcaption>
    </figure>
  );
}
const Legend = ({ c, l }: { c: string; l: string }) => <span className="flex items-center gap-1"><i className={`inline-block h-2 w-2 ${c}`} />{l}</span>;
