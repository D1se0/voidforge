import { useEffect, useRef, useState } from "react";
import { useInView, useReducedMotion } from "framer-motion";

export const useReduced = () => !!useReducedMotion();

/** Counts from 0 to `to` once the element is visible. */
export function useCountUp(to: number, ms = 1400, decimals = 0) {
  const ref = useRef<HTMLSpanElement>(null);
  const seen = useInView(ref, { once: true, margin: "-10%" });
  const reduced = useReduced();
  const [v, setV] = useState(reduced ? to : 0);
  useEffect(() => {
    if (!seen || reduced) { if (reduced) setV(to); return; }
    let raf = 0; const t0 = performance.now();
    const tick = (t: number) => { const p = Math.min(1, (t - t0) / ms); setV(to * (1 - Math.pow(1 - p, 3))); if (p < 1) raf = requestAnimationFrame(tick); };
    raf = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(raf);
  }, [seen, to, ms, reduced]);
  return { ref, text: v.toFixed(decimals) };
}

const GLYPHS = "0123456789ABCDEF#%$&@";
/** Scrambles text into place, left to right (the "forging" effect). */
export function scrambleFrame(target: string, progress: number, rnd: () => number = Math.random): string {
  const n = Math.floor(progress * target.length);
  return target.split("").map((c, i) => (i < n || c === " " ? c : GLYPHS[Math.floor(rnd() * GLYPHS.length)])).join("");
}

export function useActiveSection(ids: string[]) {
  const [active, setActive] = useState(ids[0]);
  useEffect(() => {
    const io = new IntersectionObserver((es) => es.forEach((e) => e.isIntersecting && setActive(e.target.id)), { rootMargin: "-45% 0px -50% 0px" });
    ids.forEach((id) => { const el = document.getElementById(id); if (el) io.observe(el); });
    return () => io.disconnect();
  }, [ids]);
  return active;
}

/** Builds a shell command from a command spec and the chosen flags (used by the CLI builder, unit-tested). */
export function buildCommand(cmd: string, picked: Record<string, string | true>): string {
  const parts = ["voidforge", cmd];
  for (const [k, v] of Object.entries(picked)) { if (v === true) parts.push(k); else if (v !== "") parts.push(`${k} ${/\s/.test(v) ? `"${v}"` : v}`); }
  return parts.join(" ");
}

/** Gutmann-style heat colour for pass n of N. */
export function passColor(pass: number, passes: number): string {
  return `hsl(${24 + (pass / Math.max(1, passes)) * 150} 100% 55%)`;
}
