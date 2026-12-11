import { useEffect, useState } from "react";
import { useReducedMotion } from "framer-motion";

/** Eased count-up to `to` (instant under prefers-reduced-motion). */
export function useCountUp(to: number, ms = 900): number {
  const reduced = useReducedMotion();
  const [v, setV] = useState(reduced ? to : 0);
  useEffect(() => {
    if (reduced) { setV(to); return; }
    let raf = 0; const from = v; const t0 = performance.now();
    const step = (t: number) => { const p = Math.min(1, (t - t0) / ms); setV(from + (to - from) * (1 - Math.pow(1 - p, 3))); if (p < 1) raf = requestAnimationFrame(step); };
    raf = requestAnimationFrame(step);
    return () => cancelAnimationFrame(raf);
  }, [to]); // eslint-disable-line react-hooks/exhaustive-deps
  return v;
}

/** Spanish/English-neutral size of a byte count. */
export const pct = (a: number, b: number) => (b > 0 ? (a * 100) / b : 0);

export function fmtOffset(n: number): string { return "0x" + n.toString(16).toUpperCase().padStart(10, "0"); }

/** Appends the cells of a streamed progress event; ignores replays and gaps so the map is always a prefix of the real one. */
export function appendCells(cur: string, from: number, chunk: string): string {
  if (from > cur.length) return cur;          // gap: wait for the final report
  if (from + chunk.length <= cur.length) return cur; // already have it
  return cur + chunk.slice(cur.length - from);
}
