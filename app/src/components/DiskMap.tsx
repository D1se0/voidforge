import { useEffect, useRef, useState } from "react";
import { useReducedMotion } from "framer-motion";
import { fmtBytes } from "../lib/format";
import { useI18n } from "../lib/i18n";

export const CELL_COLORS: Record<string, string> = { "0": "#12433a", "1": "#dfe7f2", s: "#e0a63a", d: "#ff5a1f", "?": "#e5283c" };
const PENDING = "#171b22";

/** Canvas map of a whole disk surface. One square per region; the colour is the measured class. Cells that just arrived
 *  flash, and a cyan "read head" marks where the scan is. Hovering shows the exact byte range. */
export function DiskMap({ cells, expected, cellBytes, live, height = 300 }: { cells: string; expected: number; cellBytes: number; live?: boolean; height?: number }) {
  const { t } = useI18n();
  const wrap = useRef<HTMLDivElement>(null);
  const cv = useRef<HTMLCanvasElement>(null);
  const born = useRef<number[]>([]);
  const [tip, setTip] = useState<{ x: number; y: number; i: number } | null>(null);
  const reduced = useReducedMotion();
  const layout = useRef({ px: 8, cols: 1 });

  // remember when each cell appeared (for the flash)
  useEffect(() => { const now = performance.now(); for (let i = born.current.length; i < cells.length; i++) born.current[i] = now; }, [cells]);

  useEffect(() => {
    const c = cv.current!, g = c.getContext("2d")!, w = wrap.current!;
    let raf = 0;
    const paint = () => {
      const W = Math.max(200, w.clientWidth), dpr = Math.min(2, window.devicePixelRatio || 1);
      const px = Math.max(3, Math.min(14, Math.floor(Math.sqrt((W * height) / Math.max(1, expected)))));
      const cols = Math.max(1, Math.floor(W / (px + 1))), rows = Math.ceil(expected / cols);
      layout.current = { px, cols };
      const H = rows * (px + 1);
      if (c.width !== W * dpr || c.height !== H * dpr) { c.width = W * dpr; c.height = H * dpr; c.style.width = `${W}px`; c.style.height = `${H}px`; }
      g.setTransform(dpr, 0, 0, dpr, 0, 0); g.clearRect(0, 0, W, H);
      const now = performance.now(); let animating = false;
      for (let i = 0; i < expected; i++) {
        const x = (i % cols) * (px + 1), y = Math.floor(i / cols) * (px + 1);
        g.fillStyle = i < cells.length ? CELL_COLORS[cells[i]] ?? PENDING : PENDING;
        g.fillRect(x, y, px, px);
        if (i < cells.length && !reduced) {
          const a = 1 - (now - (born.current[i] ?? 0)) / 700;
          if (a > 0) { animating = true; g.fillStyle = `rgba(53,224,208,${a * 0.85})`; g.fillRect(x, y, px, px); }
        }
        if (i < cells.length && cells[i] === "?") { g.strokeStyle = "#fff"; g.beginPath(); g.moveTo(x, y); g.lineTo(x + px, y + px); g.stroke(); }
      }
      if (live && cells.length < expected) { // read head
        const i = cells.length, x = (i % cols) * (px + 1), y = Math.floor(i / cols) * (px + 1);
        g.strokeStyle = "#35e0d0"; g.lineWidth = 2; g.strokeRect(x - 1, y - 1, px + 2, px + 2); g.lineWidth = 1;
        g.fillStyle = "rgba(53,224,208,.18)"; g.fillRect(0, y, W, px + 1);
        animating = true;
      }
      if (animating && !reduced) raf = requestAnimationFrame(paint);
    };
    paint();
    const ro = new ResizeObserver(() => { cancelAnimationFrame(raf); paint(); });
    ro.observe(w);
    return () => { cancelAnimationFrame(raf); ro.disconnect(); };
  }, [cells, expected, live, height, reduced]);

  const onMove = (e: React.PointerEvent) => {
    const r = cv.current!.getBoundingClientRect(); const { px, cols } = layout.current;
    const i = Math.floor((e.clientY - r.top) / (px + 1)) * cols + Math.floor((e.clientX - r.left) / (px + 1));
    setTip(i >= 0 && i < expected ? { x: e.clientX - r.left, y: e.clientY - r.top, i } : null);
  };
  const name: Record<string, string> = { "0": t("lg_zero"), "1": t("lg_ones"), s: t("lg_sparse"), d: t("lg_data"), "?": t("lg_bad") };
  const zero = [...cells].filter((c) => c === "0").length;
  return (
    <div ref={wrap} className="relative w-full" onPointerLeave={() => setTip(null)}>
      <canvas ref={cv} onPointerMove={onMove} role="img" className="block rounded-sm border border-carbon-600"
        aria-label={`${t("v_map")}: ${cells.length}/${expected} · ${zero} ${t("lg_zero")}`} />
      {tip && (
        <div className="pointer-events-none absolute z-20 rounded-sm border border-carbon-500 bg-carbon-950/95 px-2 py-1 font-mono text-[11px] text-steel-200 shadow-forge" style={{ left: Math.min(tip.x + 12, (wrap.current?.clientWidth ?? 300) - 190), top: tip.y + 14 }}>
          #{tip.i} · {fmtBytes(tip.i * cellBytes)} → {fmtBytes((tip.i + 1) * cellBytes)}<br />
          {tip.i < cells.length ? <span style={{ color: CELL_COLORS[cells[tip.i]] }}>■ {name[cells[tip.i]]}</span> : <span className="text-steel-400">…</span>}
        </div>
      )}
    </div>
  );
}

export function MapLegend() {
  const { t } = useI18n();
  return (
    <ul className="flex flex-wrap gap-4 font-mono text-[11px] uppercase tracking-wider text-steel-400" aria-label={t("v_legend")}>
      {([["0", "lg_zero"], ["1", "lg_ones"], ["s", "lg_sparse"], ["d", "lg_data"], ["?", "lg_bad"]] as const).map(([k, l]) => (
        <li key={k} className="flex items-center gap-1"><i className="inline-block h-2.5 w-2.5" style={{ background: CELL_COLORS[k] }} />{t(l)}</li>
      ))}
    </ul>
  );
}
