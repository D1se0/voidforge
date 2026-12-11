import { useEffect, useRef } from "react";
import { useReduced } from "../lib";

/** Fixed full-screen disk platter: tracks, sectors, a rotating "defrag" sweep, a read-head arm that follows the scroll,
 *  and a thermal trail where the pointer passes (it cools down like a hot platter). */
export default function Platter() {
  const ref = useRef<HTMLCanvasElement>(null);
  const reduced = useReduced();
  useEffect(() => {
    const c = ref.current!; const g = c.getContext("2d")!;
    let w = 0, h = 0, dpr = Math.min(2, window.devicePixelRatio || 1), raf = 0;
    const trail: { x: number; y: number; t: number }[] = [];
    let scroll = 0, mx = -1, my = -1;
    const resize = () => { w = innerWidth; h = innerHeight; c.width = w * dpr; c.height = h * dpr; g.setTransform(dpr, 0, 0, dpr, 0, 0); };
    const onScroll = () => { const m = document.documentElement.scrollHeight - innerHeight; scroll = m > 0 ? scrollY / m : 0; };
    const onMove = (e: PointerEvent) => { mx = e.clientX; my = e.clientY; trail.push({ x: mx, y: my, t: performance.now() }); if (trail.length > 70) trail.shift(); };
    resize(); onScroll();
    addEventListener("resize", resize); addEventListener("scroll", onScroll, { passive: true }); addEventListener("pointermove", onMove);
    const draw = (now: number) => {
      g.clearRect(0, 0, w, h);
      const cx = w * 0.72, cy = h * 0.5, R = Math.min(w, h) * 0.78;
      const rot = reduced ? 0.4 : now / 9000 + scroll * 6;
      // tracks
      for (let i = 1; i <= 38; i++) { const r = (R * i) / 38; g.beginPath(); g.arc(cx, cy, r, 0, Math.PI * 2); g.strokeStyle = `rgba(255,255,255,${i % 5 === 0 ? 0.07 : 0.028})`; g.lineWidth = 1; g.stroke(); }
      // sectors
      g.save(); g.translate(cx, cy); g.rotate(rot);
      for (let i = 0; i < 48; i++) { const a = (i / 48) * Math.PI * 2; g.beginPath(); g.moveTo(Math.cos(a) * R * 0.18, Math.sin(a) * R * 0.18); g.lineTo(Math.cos(a) * R, Math.sin(a) * R); g.strokeStyle = "rgba(255,255,255,0.03)"; g.stroke(); }
      // sweep wedge (the "wipe" pass)
      const sweep = reduced ? 1 : (now / 2600) % (Math.PI * 2);
      const grad = g.createConicGradient(sweep, 0, 0);
      grad.addColorStop(0, "rgba(255,106,0,0.0)"); grad.addColorStop(0.08, "rgba(255,106,0,0.16)"); grad.addColorStop(0.1, "rgba(255,106,0,0)"); grad.addColorStop(1, "rgba(255,106,0,0)");
      g.beginPath(); g.arc(0, 0, R, 0, Math.PI * 2); g.arc(0, 0, R * 0.18, 0, Math.PI * 2, true); g.fillStyle = grad; g.fill("evenodd");
      g.restore();
      // hub
      g.beginPath(); g.arc(cx, cy, R * 0.07, 0, Math.PI * 2); g.fillStyle = "#0c0e13"; g.fill(); g.strokeStyle = "rgba(255,106,0,.5)"; g.stroke();
      // read-head arm: angle follows scroll progress
      const ang = Math.PI * (0.62 + scroll * 0.34);
      const hx = cx + Math.cos(ang) * R * (0.95 - scroll * 0.7), hy = cy + Math.sin(ang) * R * (0.95 - scroll * 0.7);
      g.beginPath(); g.moveTo(cx + R * 1.05, cy + R * 0.55); g.lineTo(hx, hy); g.strokeStyle = "rgba(53,224,208,.5)"; g.lineWidth = 2; g.stroke();
      g.beginPath(); g.arc(hx, hy, 5, 0, Math.PI * 2); g.fillStyle = "#35e0d0"; g.shadowColor = "#35e0d0"; g.shadowBlur = 18; g.fill(); g.shadowBlur = 0;
      // thermal trail
      for (const p of trail) { const age = (now - p.t) / 1600; if (age > 1) continue; const a = (1 - age) * 0.5; const gr = g.createRadialGradient(p.x, p.y, 0, p.x, p.y, 46); gr.addColorStop(0, `rgba(255,${120 + 100 * age | 0},40,${a})`); gr.addColorStop(1, "rgba(255,106,0,0)"); g.fillStyle = gr; g.fillRect(p.x - 46, p.y - 46, 92, 92); }
      if (!reduced) raf = requestAnimationFrame(draw);
    };
    raf = requestAnimationFrame(draw);
    return () => { cancelAnimationFrame(raf); removeEventListener("resize", resize); removeEventListener("scroll", onScroll); removeEventListener("pointermove", onMove); };
  }, [reduced]);
  return <canvas ref={ref} className="platter" aria-hidden />;
}
